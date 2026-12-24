//! Extensions: a folder with an `extension.json` and whatever it runs. It can
//! listen to what happens, change a prompt on its way out, add buttons and
//! views, change the look, bring routines, skills and MCP servers, and tell
//! agents something. Nothing of it runs until the person turns it on.
mod run;
#[cfg(test)]
mod tests;
mod view;

pub use run::{fire_and_forget, shell};
pub use view::{Row, Shown as View};

use crate::{Error, Result, Store, check, rpc::invalid};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub const FILE: &str = "extension.json";
const MOST: usize = 100;
const LARGEST: u64 = 262_144;

/// What an extension can listen to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Event {
    AppStarted,
    TurnStarted,
    TurnFinished,
    TurnFailed,
    TurnStopped,
    /// An agent waits for the person.
    NeedsYou,
    /// The last running turn ended.
    AllDone,
}

impl Event {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::AppStarted => "app-started",
            Self::TurnStarted => "turn-started",
            Self::TurnFinished => "turn-finished",
            Self::TurnFailed => "turn-failed",
            Self::TurnStopped => "turn-stopped",
            Self::NeedsYou => "needs-you",
            Self::AllDone => "all-done",
        }
    }

    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::AppStarted => "BooCode opens",
            Self::TurnStarted => "An agent starts",
            Self::TurnFinished => "An agent finishes",
            Self::TurnFailed => "An agent fails",
            Self::TurnStopped => "An agent is stopped",
            Self::NeedsYou => "An agent waits for you",
            Self::AllDone => "All agents are done",
        }
    }
}

/// Where a button or a view goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// The panel on the right.
    #[default]
    Side,
    /// Over or beside the prompt.
    Prompt,
    /// The bar at the top.
    Top,
    /// The foot of the sidebar.
    Sidebar,
    /// A new thread before its first prompt.
    Home,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Button {
    pub title: String,
    pub icon: String,
    pub place: Place,
    /// A command, or words for the prompt.
    pub run: Option<String>,
    pub prompt: Option<String>,
}

/// A place in the window that a command fills with rows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Panel {
    pub title: String,
    pub icon: String,
    pub place: Place,
    pub run: String,
    /// Seconds between two runs while it shows.
    pub every: u64,
}

/// What the window looks like while the extension is on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Look {
    /// `background`, `accent` and the rest, as #rrggbb or #rrggbbaa.
    pub colors: BTreeMap<String, String>,
    /// How round corners are, in pixels.
    pub corners: Option<f32>,
    pub font: Option<String>,
    /// The text in an empty prompt.
    pub placeholder: Option<String>,
    /// Buttons and parts that are not shown.
    pub hide: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub key: String,
    pub title: String,
    /// True or false makes a switch, a list of texts a choice, text a field.
    #[serde(default)]
    pub start: Value,
    #[serde(default)]
    pub choices: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutineSpec {
    pub title: String,
    pub when: String,
    #[serde(flatten)]
    pub job: crate::routines::Job,
}

/// An MCP server that every agent gets while the extension is on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Server {
    pub command: String,
    pub args: Vec<String>,
    /// `$KEY` takes the extension's setting of that name.
    pub env: BTreeMap<String, String>,
    /// Instead of a command.
    pub url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Manifest {
    pub name: String,
    pub about: String,
    pub version: String,
    pub author: String,
    /// Commands it cannot do without.
    pub needs: Vec<String>,
    pub on: BTreeMap<Event, String>,
    /// Gets the prompt on its input and prints the one to send.
    pub before_send: Option<String>,
    /// Added to what agents are told with each prompt.
    pub tell: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub routines: Vec<RoutineSpec>,
    pub buttons: Vec<Button>,
    pub panels: Vec<Panel>,
    pub look: Look,
    pub settings: Vec<Setting>,
    pub servers: BTreeMap<String, Server>,
}

/// One that is installed.
#[derive(Clone, Debug, PartialEq)]
pub struct Extension {
    /// Its folder's name.
    pub id: String,
    pub folder: PathBuf,
    pub manifest: Manifest,
    pub active: bool,
    /// Where it came from. Empty for one made here.
    pub source: String,
    /// What the person set, over what each setting starts with.
    pub settings: Map<String, Value>,
    /// Why it cannot be used.
    pub problem: Option<String>,
}

/// A name that is safe as a folder.
#[must_use]
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 60
        && !id.starts_with(['-', '.'])
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_.".contains(&b))
}

impl Manifest {
    /// Reads and checks the file of a folder.
    /// # Errors
    /// Says what is wrong with it.
    pub fn read(folder: &Path) -> Result<Self> {
        let path = folder.join(FILE);
        let size = std::fs::symlink_metadata(&path)
            .map_err(|_| invalid("It has no extension.json"))?
            .len();
        check(size <= LARGEST, "Its extension.json is over 256 KB")?;
        let found: Self = serde_json::from_slice(&std::fs::read(path)?)
            .map_err(|e| Error::Invalid(format!("extension.json: {e}")))?;
        found.sound()?;
        Ok(found)
    }

    fn sound(&self) -> Result<()> {
        check(
            !self.name.trim().is_empty() && self.name.len() <= 60,
            "extension.json: give it a `name`",
        )?;
        for routine in &self.routines {
            crate::routines::When::read(&routine.when)?;
        }
        for button in &self.buttons {
            check(
                button.run.is_some() != button.prompt.is_some(),
                "extension.json: a button needs either `run` or `prompt`",
            )?;
        }
        for name in self.servers.keys() {
            check(
                valid_id(name) && !name.contains('.') && name != crate::mcp::NAME,
                "extension.json: a server's name takes small letters, numbers, - and _",
            )?;
        }
        for setting in &self.settings {
            check(
                !setting.key.is_empty()
                    && setting
                        .key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_'),
                "extension.json: a setting's `key` takes letters, numbers and _",
            )?;
        }
        for (name, color) in &self.look.colors {
            check(
                view::color(color).is_some(),
                &format!("extension.json: {name} needs a color such as #1e88e5"),
            )?;
        }
        Ok(())
    }

    /// What it may do, one line each, for the person to read first.
    #[must_use]
    pub fn does(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .on
            .iter()
            .map(|(event, run)| (event.title().to_owned(), run.clone()))
            .collect();
        if let Some(run) = &self.before_send {
            out.push(("Before a prompt is sent".into(), run.clone()));
        }
        for routine in &self.routines {
            let what = match &routine.job {
                crate::routines::Job::Run(text) | crate::routines::Job::Prompt(text) => text,
            };
            out.push((routine.when.clone(), what.clone()));
        }
        for button in &self.buttons {
            let what = button.run.as_ref().or(button.prompt.as_ref());
            out.push((
                format!("Button: {}", button.title),
                what.cloned().unwrap_or_default(),
            ));
        }
        for panel in &self.panels {
            out.push((format!("Panel: {}", panel.title), panel.run.clone()));
        }
        for (name, server) in &self.servers {
            let runs = server
                .url
                .clone()
                .unwrap_or_else(|| format!("{} {}", server.command, server.args.join(" ")));
            out.push((format!("MCP server: {name}"), runs));
        }
        if let Some(tell) = &self.tell {
            out.push(("Tells every agent".into(), tell.clone()));
        }
        if self.look != Look::default() {
            out.push(("Changes the look".into(), String::new()));
        }
        out
    }
}

impl Extension {
    fn value(&self, setting: &Setting) -> Value {
        self.settings
            .get(&setting.key)
            .unwrap_or(&setting.start)
            .clone()
    }

    /// Its settings as they are now, in the manifest's order.
    #[must_use]
    pub fn values(&self) -> Vec<(&Setting, Value)> {
        self.manifest
            .settings
            .iter()
            .map(|s| (s, self.value(s)))
            .collect()
    }

    fn worth(&self, key: &str) -> Option<String> {
        let setting = self.manifest.settings.iter().find(|s| s.key == key)?;
        Some(match self.value(setting) {
            Value::String(text) => text,
            Value::Null => String::new(),
            Value::Bool(on) => u8::from(on).to_string(),
            other => other.to_string(),
        })
    }

    /// What its commands find in their environment.
    #[must_use]
    pub fn variables(&self) -> Vec<(String, String)> {
        let mut all = vec![
            ("BOOCODE_EXTENSION".into(), self.id.clone()),
            (
                "BOOCODE_EXTENSION_DATA".into(),
                self.folder.join("data").to_string_lossy().into_owned(),
            ),
        ];
        for setting in &self.manifest.settings {
            let name = format!("SETTING_{}", setting.key.to_uppercase());
            all.push((name, self.worth(&setting.key).unwrap_or_default()));
        }
        all
    }

    /// A server's variables with the settings filled in.
    fn filled(&self, server: &Server) -> BTreeMap<String, String> {
        let fill = |text: &str| {
            text.strip_prefix('$')
                .and_then(|key| self.worth(key))
                .unwrap_or_else(|| text.to_owned())
        };
        server
            .env
            .iter()
            .map(|(k, v)| (k.clone(), fill(v)))
            .filter(|(_, v)| !v.is_empty())
            .collect()
    }
}

/// Puts an extension's skills where agents look, or takes them away again.
/// Only links into its own folder are ever touched.
fn link_skills(home: &Path, folder: &Path, active: bool) -> Result<()> {
    let own = folder.join("skills");
    let Ok(skills) = std::fs::read_dir(&own) else {
        return Ok(());
    };
    for skill in skills.take(MOST).filter_map(std::result::Result::ok) {
        if !skill.path().join("SKILL.md").is_file() {
            continue;
        }
        for place in [".claude/skills", ".codex/skills", ".agents/skills"] {
            let place = home.join(place);
            let link = place.join(skill.file_name());
            let ours = std::fs::read_link(&link).is_ok_and(|to| to.starts_with(&own));
            if ours && !active {
                std::fs::remove_file(&link)?;
            } else if active && place.is_dir() && link.symlink_metadata().is_err() {
                std::os::unix::fs::symlink(skill.path(), link)?;
            }
        }
    }
    Ok(())
}

impl Store {
    #[must_use]
    pub fn extension_home(&self) -> PathBuf {
        self.directory().join("extensions")
    }

    /// Everything that is installed, in the order of its folders' names.
    /// # Errors
    /// Returns storage errors.
    pub fn extensions(&self) -> Result<Vec<Extension>> {
        self.extensions_in(&self.db()?)
    }

    pub(crate) fn extensions_in(&self, db: &Connection) -> Result<Vec<Extension>> {
        let Ok(folders) = std::fs::read_dir(self.extension_home()) else {
            return Ok(Vec::new());
        };
        let mut ids: Vec<String> = folders
            .take(1_000)
            .filter_map(|f| f.ok()?.file_name().into_string().ok())
            .filter(|id| valid_id(id))
            .collect();
        ids.sort();
        ids.truncate(MOST);
        let mut row =
            db.prepare_cached("SELECT active,source,settings FROM extensions WHERE name=?")?;
        ids.into_iter()
            .map(|id| {
                let folder = self.extension_home().join(&id);
                let (active, source, settings): (bool, String, String) = row
                    .query_row([&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .optional()?
                    .unwrap_or_default();
                let (manifest, problem) = match Manifest::read(&folder) {
                    Ok(found) => (found, None),
                    Err(error) => (
                        Manifest {
                            name: id.clone(),
                            ..Manifest::default()
                        },
                        Some(error.to_string()),
                    ),
                };
                Ok(Extension {
                    active: active && problem.is_none(),
                    settings: serde_json::from_str(&settings).unwrap_or_default(),
                    id,
                    folder,
                    manifest,
                    source,
                    problem,
                })
            })
            .collect()
    }

    /// # Errors
    /// Reports one that is not installed.
    pub fn extension(&self, id: &str) -> Result<Extension> {
        self.extensions()?
            .into_iter()
            .find(|e| e.id == id)
            .ok_or_else(|| Error::Invalid(format!("There is no extension called {id}")))
    }

    fn save_extension(&self, found: &Extension) -> Result<()> {
        let settings = serde_json::to_string(&found.settings)?;
        self.change(
            "INSERT INTO extensions VALUES(?,?,?,?) ON CONFLICT(name) DO UPDATE
             SET active=excluded.active,source=excluded.source,settings=excluded.settings",
            params![found.id, found.active, found.source, settings],
        )
        .map(drop)
    }

    /// Turns one on or off.
    /// # Errors
    /// Reports a mistake in it and a command it needs that is not here.
    pub fn set_extension(&self, id: &str, active: bool) -> Result<()> {
        let mut found = self.extension(id)?;
        if active {
            if let Some(problem) = &found.problem {
                return Err(Error::Invalid(problem.clone()));
            }
            if let Some(lost) = found.manifest.needs.iter().find(|n| !run::present(n)) {
                return Err(Error::Invalid(format!(
                    "It needs `{lost}`, which is not here"
                )));
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            link_skills(Path::new(&home), &found.folder, active)?;
        }
        found.active = active;
        self.save_extension(&found)?;
        // Its routines count from now.
        self.change(
            "DELETE FROM routine_runs WHERE name GLOB ?",
            [format!("extension:{id}:*")],
        )
        .map(drop)
    }

    /// # Errors
    /// Rejects a setting it does not have.
    pub fn set_extension_setting(&self, id: &str, key: &str, value: Value) -> Result<()> {
        let mut found = self.extension(id)?;
        check(
            found.manifest.settings.iter().any(|s| s.key == key),
            "It has no such setting",
        )?;
        check(value.to_string().len() <= 4_000, "Too long")?;
        found.settings.insert(key.into(), value);
        self.save_extension(&found)
    }

    /// Where an installed one came from.
    pub(crate) fn note_extension(&self, id: &str, source: &str) -> Result<()> {
        let mut found = self.extension(id)?;
        source.clone_into(&mut found.source);
        self.save_extension(&found)
    }

    /// Turns it off and moves its folder to the trash.
    /// # Errors
    /// Reports files that cannot be moved.
    pub fn remove_extension(&self, id: &str) -> Result<()> {
        let found = self.extension(id)?;
        self.set_extension(id, false)?;
        crate::leftovers::trash(&found.folder)?;
        self.change("DELETE FROM extensions WHERE name=?", [id])
            .map(drop)
    }

    /// A new one to fill in. Its folder is returned.
    /// # Errors
    /// Rejects a name that is taken or cannot be a folder.
    pub fn new_extension(&self, id: &str, name: &str) -> Result<PathBuf> {
        check(
            valid_id(id),
            "Use small letters, numbers and - for the folder's name",
        )?;
        let folder = self.extension_home().join(id);
        check(!folder.exists(), "There is one with that name")?;
        std::fs::create_dir_all(&folder)?;
        let start = serde_json::json!({
            "name": name, "about": "", "version": "0.1.0",
            "on": {"turn-finished": "echo \"$BOOCODE_TITLE is done\""}
        });
        std::fs::write(folder.join(FILE), serde_json::to_string_pretty(&start)?)?;
        Ok(folder)
    }

    /// What extensions that are on tell every agent.
    pub(crate) fn extension_words(&self, db: &Connection) -> Result<Option<String>> {
        let said: Vec<String> = self
            .extensions_in(db)?
            .into_iter()
            .filter(|e| e.active)
            .filter_map(|e| Some((e.manifest.name, e.manifest.tell?)))
            .take(20)
            .map(|(name, text)| {
                let text: String = text.trim().chars().take(4_000).collect();
                format!("<extension name=\"{name}\">\n{text}\n</extension>")
            })
            .collect();
        Ok((!said.is_empty()).then(|| said.join("\n")))
    }

    /// The servers of extensions that are on: the extension, the name and how
    /// it starts. The first of two with one name counts.
    pub(crate) fn extension_servers(
        &self,
        db: &Connection,
    ) -> Result<Vec<(String, String, Server)>> {
        let mut seen = std::collections::BTreeSet::new();
        Ok(self
            .extensions_in(db)?
            .into_iter()
            .filter(|e| e.active)
            .flat_map(|e| {
                let id = e.id;
                e.manifest
                    .servers
                    .into_iter()
                    .map(move |(name, server)| (id.clone(), name, server))
            })
            .filter(|(_, name, _)| seen.insert(name.clone()))
            .take(40)
            .collect())
    }

    /// The command of one, with what the person set in its environment.
    /// # Errors
    /// Reports an extension that is off and a server it does not have.
    pub fn extension_server(&self, id: &str, name: &str) -> Result<std::process::Command> {
        let extension = self.extension(id)?;
        check(extension.active, "The extension is off")?;
        let server = extension
            .manifest
            .servers
            .get(name)
            .ok_or_else(|| invalid("It has no such server"))?;
        let mut cmd = std::process::Command::new(&server.command);
        cmd.args(&server.args)
            .current_dir(&extension.folder)
            .envs(extension.filled(server));
        Ok(cmd)
    }
}
