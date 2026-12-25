use crate::{Error, Profile, Result, Store, check};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::os::unix::fs::MetadataExt;
use std::{collections::BTreeMap, fs, io::Read, path::Path};

const LIMIT: u64 = 4 * 1024 * 1024;
type Key = (String, String);

pub(super) fn private_store(directory: &Path) -> Result<()> {
    let home = directory.symlink_metadata()?;
    let database = directory.join("state.db").symlink_metadata()?;
    check(
        home.is_dir()
            && home.mode() & 0o777 == 0o700
            && database.is_file()
            && database.nlink() == 1
            && database.uid() == home.uid(),
        "Use a private BooCode directory and a database without links for settings",
    )
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct T3Preferences {
    pub favorites: Vec<Key>,
    pub custom: Vec<Key>,
    pub hidden: Vec<Key>,
    pub order: Vec<Key>,
    pub theme: Option<String>,
    pub command_send: Option<bool>,
    pub wide: Option<bool>,
    pub large: Option<bool>,
}

pub(super) struct Config {
    preferences: T3Preferences,
    documents: BTreeMap<String, Value>,
    profiles: Vec<Profile>,
    linked: BTreeMap<String, String>,
}

pub(super) fn provider(id: &str) -> &str {
    match id {
        "claudeAgent" => "Claude",
        "codex" => "Codex",
        "opencode" => "OpenCode",
        "grok" => "Grok",
        "antigravity" => "Antigravity",
        "cursor" => "Cursor",
        other => other,
    }
}

/// How T3 Code calls the agent behind a command, and the model it starts with
/// when none was chosen. One it does not know becomes Claude there.
fn adapter(command: &str) -> Option<(&'static str, &'static str)> {
    Some(match command {
        "claude" => ("claudeAgent", "claude-opus-5-6"),
        "codex" => ("codex", "gpt-6.3-astra"),
        "opencode" => ("opencode", "openai/gpt-5"),
        "grok" => ("grok", "grok-4.5"),
        "agy" | "antigravity" => ("antigravity", "antigravity-default"),
        "cursor-agent" | "cursor" => ("cursor", "auto"),
        _ => return None,
    })
}

fn document(path: &Path) -> Result<Option<Value>> {
    let info = match path.symlink_metadata() {
        Ok(info) => info,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    check(
        info.is_file() && info.len() <= LIMIT,
        "Expected a regular settings file under 4 MiB",
    )?;
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(LIMIT.saturating_add(1))
        .read_to_end(&mut data)?;
    check(
        u64::try_from(data.len()) == Ok(info.len()),
        "Settings file changed during import",
    )?;
    Ok(Some(serde_json::from_slice(&data)?))
}

fn key(name: &str, model: &Value) -> Option<Key> {
    let id = model.as_str().or_else(|| model.get("slug")?.as_str())?;
    if name.is_empty()
        || name.len() > 48
        || id.is_empty()
        || id.len() > 192
        || id.contains(char::is_control)
        || name.contains(char::is_control)
    {
        return None;
    }
    Some((provider(name).to_owned(), id.to_owned()))
}

fn models(value: Option<&Value>, property: &str) -> Vec<Key> {
    let mut result = Vec::new();
    for (name, prefs) in value
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .take(64)
    {
        let Some(list) = prefs.pointer(property).and_then(Value::as_array) else {
            continue;
        };
        for model in list.iter().take(256) {
            if let Some(pair) = key(name, model) {
                result.push(pair);
            }
            if result.len() == 256 {
                return result;
            }
        }
    }
    result
}

impl T3Preferences {
    fn parse(server: &Value, client: &Value) -> Self {
        let favorites = server
            .get("favorites")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(256)
            .filter_map(|m| key(m.get("provider")?.as_str()?, m.get("model")?))
            .collect();
        let prefs = server.get("providerModelPreferences");
        Self {
            favorites,
            custom: models(server.get("providerInstances"), "/config/customModels"),
            hidden: models(prefs, "/hiddenModels"),
            order: models(prefs, "/modelOrder"),
            theme: match server.get("defaultTheme").and_then(Value::as_str) {
                Some("omarchy" | "system") => Some("system".into()),
                Some(t @ ("light" | "dark" | "black")) => Some(t.to_owned()),
                _ => None,
            },
            command_send: match client.get("sendShortcut").and_then(Value::as_str) {
                Some("enter") => Some(false),
                Some("mod-enter" | "mod-enter-multiline") => Some(true),
                _ => None,
            },
            wide: match client.get("chatWidth").and_then(Value::as_str) {
                Some("full") => Some(true),
                Some("comfortable") => Some(false),
                _ => None,
            },
            large: client
                .get("fontSizePrompt")
                .and_then(Value::as_u64)
                .map(|n| n >= 17),
        }
    }
}

// Resolve only already-linked local accounts. An archive never supplies a command,
// creates a new profile or chooses a profile merely because its name matches.
fn codex_links(server: &Value, profiles: &[Profile]) -> BTreeMap<String, String> {
    let mut linked = BTreeMap::new();
    let Some(instances) = server.get("providerInstances").and_then(Value::as_object) else {
        return linked;
    };
    for (id, instance) in instances.iter().take(256) {
        if instance.get("driver").and_then(Value::as_str) != Some("codex")
            || instance.get("enabled").and_then(Value::as_bool) != Some(true)
            || id.len() > 128
            || id.is_empty()
        {
            continue;
        }
        let Some(config) = instance.get("config") else {
            continue;
        };
        if config
            .get("setupMode")
            .and_then(Value::as_str)
            .is_some_and(|v| v != "existing")
        {
            continue;
        }
        let Some(dir) = ["shadowHomePath", "homePath"].iter().find_map(|key| {
            config
                .get(key)?
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        }) else {
            continue;
        };
        let path = if let Some(tail) = dir.strip_prefix("~/") {
            let Some(home) = std::env::var_os("HOME") else {
                continue;
            };
            Path::new(&home).join(tail)
        } else {
            Path::new(dir).to_owned()
        };
        let mut matches = profiles
            .iter()
            .filter(|p| p.command == "codex" && p.home.as_ref() == Some(&path));
        if let Some(first) = matches.next()
            && matches.next().is_none()
        {
            linked.insert(id.clone(), first.name.clone());
        }
    }
    linked
}

impl Config {
    pub(super) fn read(path: &Path, profiles: Vec<Profile>) -> Result<Self> {
        let mut documents = BTreeMap::new();
        for file in [
            "settings.json",
            "client-settings.json",
            "desktop-settings.json",
            "keybindings.json",
        ] {
            if let Some(value) = document(&path.with_file_name(file))? {
                documents.insert(file.to_owned(), value);
            }
        }
        check(
            !documents.is_empty(),
            "No T3 configuration files beside the database",
        )?;
        let get = |name: &str| documents.get(name).unwrap_or(&Value::Null);
        let linked = codex_links(get("settings.json"), &profiles);
        let mut preferences =
            T3Preferences::parse(get("settings.json"), get("client-settings.json"));
        for items in [
            &mut preferences.favorites,
            &mut preferences.order,
            &mut preferences.hidden,
            &mut preferences.custom,
        ] {
            for (name, _) in items.iter_mut().take(256) {
                if let Some(profile) = linked.get(name) {
                    name.clone_from(profile);
                }
            }
        }
        Ok(Self {
            preferences,
            documents,
            profiles,
            linked,
        })
    }

    pub(super) fn profile_name<'a>(&'a self, adapter: &'a str) -> &'a str {
        self.linked
            .get(adapter)
            .map_or_else(|| provider(adapter), String::as_str)
    }

    /// What a thread here runs on, in T3 Code's words.
    pub(super) fn selection(&self, profile: &str, model: Option<&str>) -> Value {
        let known = self.profiles.iter().find(|p| p.name == profile);
        let command = known.map_or_else(|| profile.to_lowercase(), |p| p.command.clone());
        let (instance, model) = match adapter(&command) {
            Some((instance, first)) => {
                let own = self.linked.iter().find(|(_, name)| *name == profile);
                let instance = own.map_or(instance, |(id, _)| id);
                (instance, model.unwrap_or(first))
            }
            None => ("claudeAgent", "claude-opus-5-6"),
        };
        serde_json::json!({"instanceId": instance, "model": model})
    }

    pub(super) fn store(&self, db: &Connection) -> Result<usize> {
        let count = db.execute(
            "INSERT OR IGNORE INTO t3_configuration VALUES(1,?,?)",
            params![
                serde_json::to_string(&self.preferences)?,
                serde_json::to_string(&self.documents)?
            ],
        )?;
        if count == 0 {
            return Ok(0);
        }
        crate::interface::on_import(db, self.preferences.clone())?;
        if let Some(theme) = &self.preferences.theme {
            let settings = crate::Settings {
                theme: theme.clone(),
                provider: None,
            };
            db.execute(
                "INSERT OR IGNORE INTO settings VALUES(1,?)",
                [serde_json::to_string(&settings)?],
            )?;
        }
        Ok(self.documents.len())
    }

    /// Count documents that changed in T3 since the stored first snapshot.
    /// The snapshot and any local settings stay as they are.
    pub(super) fn stale(&self, db: &Connection) -> Result<usize> {
        let raw: Option<String> = db
            .query_row(
                "SELECT documents FROM t3_configuration WHERE id=1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let Some(raw) = raw else { return Ok(0) };
        let stored: BTreeMap<String, Value> = serde_json::from_str(&raw)?;
        Ok(self
            .documents
            .iter()
            .filter(|(name, value)| stored.get(*name) != Some(*value))
            .count())
    }

    /// Record which top-level settings keys have no P3 Code equivalent.
    pub(super) fn record_unsupported(&self, db: &Connection) -> Result<()> {
        const SUPPORTED: [(&str, &[&str]); 2] = [
            (
                "settings.json",
                &["favorites", "providerModelPreferences", "defaultTheme"],
            ),
            (
                "client-settings.json",
                &["sendShortcut", "chatWidth", "fontSizePrompt"],
            ),
        ];
        for (name, document) in &self.documents {
            let supported: &[&str] = SUPPORTED
                .iter()
                .find(|(file, _)| file == name)
                .map_or(&[], |(_, keys)| keys);
            let mut counts = super::unsupported::Tally::new();
            match document {
                Value::Object(map) => {
                    for key in map.keys().take(1024) {
                        if !supported.contains(&key.as_str()) {
                            counts.insert(key.clone(), 1);
                        }
                    }
                }
                Value::Array(items) => {
                    counts.insert("entries".into(), items.len());
                }
                _ => {
                    counts.insert("value".into(), 1);
                }
            }
            super::unsupported::record(db, name, &counts)?;
        }
        Ok(())
    }

    pub(super) fn set_model(
        &self,
        db: &Connection,
        thread: i64,
        adapter: &str,
        raw: &str,
    ) -> Result<bool> {
        check(raw.len() <= 65536, "T3 model settings too large")?;
        let selection: Value = serde_json::from_str(raw)?;
        let fresh = db.execute(
            "INSERT OR IGNORE INTO t3_selections VALUES(?,?)",
            params![thread, raw],
        )?;
        if fresh == 0
            || selection
                .get("instanceId")
                .and_then(Value::as_str)
                .is_some_and(|s| s != adapter)
        {
            return Ok(false);
        }
        let Some(model) = selection.get("model").and_then(Value::as_str) else {
            return Ok(false);
        };
        let Some(profile) = self
            .profiles
            .iter()
            .find(|p| p.name == self.profile_name(adapter))
        else {
            return Ok(false);
        };
        if !profile.accepts_model(model) {
            return Ok(false);
        }
        let applied = db.execute(
            "INSERT OR IGNORE INTO thread_models(thread,model)
            SELECT id,? FROM threads WHERE id=? AND provider=? AND NOT EXISTS
             (SELECT 1 FROM messages WHERE thread=? AND source IS NULL)",
            params![model, thread, profile.name, thread],
        )?;
        if applied == 0 {
            return Ok(false);
        }
        let options = selection.get("options").and_then(Value::as_array);
        let level = options
            .into_iter()
            .flatten()
            .take(64)
            .find(|o| match o.get("id").and_then(Value::as_str) {
                Some("reasoningEffort" | "effort") => true,
                Some("thought_level") => profile.command == "agy",
                _ => false,
            })
            .and_then(|o| o.get("value")?.as_str());
        if let Some(value) = level
            && profile.clone().apply_effort(value).is_ok()
        {
            db.execute(
                "INSERT INTO thread_effort VALUES(?,?)",
                params![thread, value],
            )?;
        }
        Ok(true)
    }
}

impl Store {
    /// Load only supported preferences. Raw source documents stay in the local database.
    /// # Errors
    /// Reports an unreadable or invalid configuration.
    pub fn t3_preferences(&self) -> Result<Option<T3Preferences>> {
        Self::read_t3_preferences(&self.db()?)
    }

    pub(crate) fn read_t3_preferences(db: &Connection) -> Result<Option<T3Preferences>> {
        let raw: Option<String> = db
            .query_row(
                "SELECT preferences FROM t3_configuration WHERE id=1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        raw.map(|s| serde_json::from_str(&s).map_err(Error::from))
            .transpose()
    }
}
