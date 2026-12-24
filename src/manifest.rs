//! Which models are current, which are kept only for old threads, and what each
//! is called. The list is the one T3 Code publishes (MIT, Copyright T3 Tools
//! Inc.): a copy ships with the app and a newer one is fetched when it can be.
use crate::{Error, Result, check};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
    time::{Duration, SystemTime},
};

const SOURCE: &str = "https://raw.githubusercontent.com/pingdotgg/t3code/main/apps/server/src/provider/model-manifest.json";
const BUNDLED: &str = include_str!("manifest/t3-models.json");
const LIMIT: u64 = 1_048_576;
const EVERY: Duration = Duration::from_hours(1);
const MAX_MODELS: usize = 256;

/// The efforts a provider's command line takes, in the order they are shown.
const EFFORTS: [&str; 6] = ["low", "medium", "high", "xhigh", "max", "ultra"];

#[derive(Deserialize)]
struct Raw {
    version: u32,
    #[serde(default, rename = "updatedAt")]
    updated: String,
    providers: BTreeMap<String, RawProvider>,
}

#[derive(Deserialize)]
struct RawProvider {
    #[serde(default)]
    defaults: RawDefaults,
    #[serde(default)]
    profiles: BTreeMap<String, RawProfile>,
    models: Vec<RawModel>,
}

#[derive(Default, Deserialize)]
struct RawDefaults {
    chat: Option<String>,
}

#[derive(Deserialize)]
struct RawProfile {
    #[serde(default)]
    capabilities: RawCapabilities,
}

#[derive(Default, Deserialize)]
struct RawCapabilities {
    #[serde(default, rename = "optionDescriptors")]
    options: Vec<RawOption>,
}

#[derive(Deserialize)]
struct RawOption {
    id: String,
    #[serde(default)]
    options: Vec<RawLevel>,
}

#[derive(Deserialize)]
struct RawLevel {
    id: String,
    #[serde(default, rename = "isDefault")]
    default: bool,
}

#[derive(Deserialize)]
struct RawModel {
    slug: String,
    name: String,
    #[serde(default)]
    aliases: Vec<String>,
    status: String,
    profile: Option<String>,
}

/// One model as the published list has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub name: String,
    pub aliases: Vec<String>,
    /// Superseded: still runs, but is no longer offered up front.
    pub legacy: bool,
    pub levels: Vec<String>,
    /// The effort it starts on, or nothing when the list does not say.
    pub level: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Lineup {
    start: Option<String>,
    models: Vec<Listed>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    updated: String,
    lineups: BTreeMap<String, Lineup>,
}

/// The list's own name for a provider command.
fn provider(command: &str) -> &str {
    match command {
        "claude" => "claudeAgent",
        "agy" => "antigravity",
        other => other,
    }
}

fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(96).collect()
}

fn lineup(raw: RawProvider) -> Result<Lineup> {
    check(raw.models.len() <= MAX_MODELS, "Too many models are listed")?;
    let mut seen = BTreeSet::new();
    let mut models = Vec::new();
    for m in raw.models {
        check(
            crate::model::valid_model_id(&m.slug) && seen.insert(m.slug.clone()),
            "The model list repeats a model",
        )?;
        let offered = m
            .profile
            .as_ref()
            .and_then(|name| raw.profiles.get(name))
            .and_then(|p| p.capabilities.options.iter().find(|o| o.id == "effort"))
            .map_or(&[] as &[RawLevel], |o| o.options.as_slice());
        let level = |l: &&RawLevel| EFFORTS.contains(&l.id.as_str());
        models.push(Listed {
            name: clean(&m.name),
            aliases: m.aliases.into_iter().take(16).collect(),
            legacy: m.status == "legacy",
            levels: offered.iter().filter(level).map(|l| l.id.clone()).collect(),
            level: offered
                .iter()
                .filter(level)
                .find(|l| l.default)
                .map_or_default(|l| l.id.clone()),
            id: m.slug,
        });
    }
    Ok(Lineup {
        start: raw.defaults.chat.filter(|id| seen.contains(id)),
        models,
    })
}

impl Manifest {
    fn parse(text: &str) -> Result<Self> {
        let raw: Raw = serde_json::from_str(text)?;
        check(raw.version == 1, "The model list has an unknown version")?;
        let lineups = raw
            .providers
            .into_iter()
            .take(32)
            .map(|(name, list)| Ok((name, lineup(list)?)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        check(!lineups.is_empty(), "The model list is empty")?;
        Ok(Self {
            updated: raw.updated,
            lineups,
        })
    }

    /// Every model listed for a provider's command, in the order they are shown.
    #[must_use]
    pub fn models(&self, command: &str) -> &[Listed] {
        self.lineups
            .get(provider(command))
            .map_or(&[], |l| l.models.as_slice())
    }

    /// The model a new conversation starts on.
    #[must_use]
    pub fn start(&self, command: &str) -> Option<&str> {
        self.lineups.get(provider(command))?.start.as_deref()
    }

    /// A model by its ID or one of its short names.
    #[must_use]
    pub fn find(&self, command: &str, id: &str) -> Option<&Listed> {
        let models = self.models(command);
        models
            .iter()
            .find(|m| m.id == id)
            .or_else(|| models.iter().find(|m| m.aliases.iter().any(|a| a == id)))
    }

    /// The model any provider lists under this ID or short name.
    #[must_use]
    pub fn lookup(&self, id: &str) -> Option<&Listed> {
        self.lineups.keys().find_map(|name| self.find(name, id))
    }

    /// Whether a model was superseded by a newer one.
    #[must_use]
    pub fn legacy(&self, command: &str, id: &str) -> bool {
        self.find(command, id).is_some_and(|m| m.legacy)
    }
}

static CURRENT: RwLock<Option<Arc<Manifest>>> = RwLock::new(None);

fn set(manifest: Manifest) {
    if let Ok(mut slot) = CURRENT.write() {
        *slot = Some(Arc::new(manifest));
    }
}

/// The list in use: the newest one read so far, or the copy in the app.
#[must_use]
pub fn current() -> Arc<Manifest> {
    if let Ok(slot) = CURRENT.read()
        && let Some(list) = slot.as_ref()
    {
        return Arc::clone(list);
    }
    let list = Arc::new(Manifest::parse(BUNDLED).unwrap_or_default());
    if let Ok(mut slot) = CURRENT.write() {
        return Arc::clone(slot.get_or_insert(list));
    }
    list
}

fn read(path: &Path) -> Option<Manifest> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > LIMIT {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(LIMIT)
        .read_to_string(&mut text)
        .ok()?;
    if let Ok(list) = Manifest::parse(&text) {
        return Some(list);
    }
    // T3 Code keeps its own copy inside a small envelope.
    let kept: serde_json::Value = serde_json::from_str(&text).ok()?;
    Manifest::parse(&kept.get("manifest")?.to_string()).ok()
}

fn kept(dir: &Path) -> PathBuf {
    dir.join("model-manifest.json")
}

/// Use the newest list on this computer: the app's own, the last one fetched
/// into `dir`, or the one T3 Code keeps.
pub fn load(dir: &Path) {
    let shared = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".t3/userdata/model-manifest.json"));
    let newest = std::iter::once(kept(dir))
        .chain(shared)
        .filter_map(|path| read(&path))
        .max_by(|a, b| a.updated.cmp(&b.updated));
    if let Some(list) = newest.filter(|list| list.updated > current().updated) {
        set(list);
    }
}

fn due(path: &Path) -> bool {
    path.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| SystemTime::now().duration_since(at).ok())
        .is_none_or(|age| age >= EVERY)
}

/// Fetch the published list when the last copy is over an hour old. Returns
/// whether the list in use changed.
/// # Errors
/// Reports a failed download, an unusable list or a folder that cannot be written.
pub fn refresh(dir: &Path) -> Result<bool> {
    let path = kept(dir);
    if !due(&path) {
        return Ok(false);
    }
    let text = crate::analysis::sources::download(SOURCE, LIMIT, 10)?;
    let list = Manifest::parse(&text)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    std::io::Write::write_all(&mut file, text.as_bytes())?;
    file.persist(&path).map_err(|e| Error::Io(e.error))?;
    let newer = list.updated > current().updated;
    if newer {
        set(list);
    }
    Ok(newer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_list_names_current_models_and_folds_old_ones() -> anyhow::Result<()> {
        let list = Manifest::parse(BUNDLED)?;
        let opus = list
            .find("claude", "opus")
            .ok_or_else(|| anyhow::anyhow!("no opus"))?;
        assert_eq!(
            (&*opus.id, &*opus.name),
            ("claude-opus-5-6", "Claude Opus 5.6")
        );
        assert_eq!(opus.levels, ["low", "medium", "high", "xhigh", "max"]);
        assert_eq!(opus.level, "medium");
        assert!(!opus.legacy && list.legacy("claude", "claude-opus-4-5"));
        assert_eq!(list.start("claude"), Some("claude-opus-5-6"));
        assert!(list.legacy("codex", "gpt-6-astra"));
        assert!(!list.legacy("codex", "gpt-6.3-astra"));
        assert!(!list.legacy("codex", "someone/unknown"));
        Ok(())
    }

    #[test]
    fn a_damaged_or_repeated_list_is_refused() {
        assert!(Manifest::parse("{}").is_err());
        let twice = r#"{"version":1,"providers":{"codex":{"models":[
            {"slug":"a","name":"A","status":"current"},{"slug":"a","name":"A","status":"current"}]}}}"#;
        assert!(Manifest::parse(twice).is_err());
    }

    #[test]
    fn an_envelope_from_t3_code_is_read() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("list.json");
        std::fs::write(
            &path,
            format!(r#"{{"fetchedAtMs":1,"manifest":{BUNDLED}}}"#),
        )?;
        assert_eq!(read(&path), Some(Manifest::parse(BUNDLED)?));
        Ok(())
    }
}
