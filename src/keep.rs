//! The person's own password manager, [keep](https://github.com/ParkerrDev/keep),
//! when it is installed. `BooCode` is the window onto it, and every message to and
//! from a model passes its check for saved passwords. No answer from keep holds a
//! value, so nothing here can leak one.
mod files;
mod gate;
mod hooks;
use crate::{
    Result, check,
    companion::{self, SOON},
};
pub use files::{Found, Imported, Incoming, Job, Options, Skipped, Standing, Taken};
pub(crate) use gate::Gate;
pub use gate::Told;
pub(crate) use hooks::{claude as claude_hooks, codex as codex_hooks, codex_trust};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
pub use zeroize::Zeroizing;

/// The version of keep's app requests this build speaks.
const PROTOCOL: u64 = 1;

/// A saved password or key, without its value.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Item {
    pub name: String,
    pub label: String,
    pub username: String,
    pub note: String,
    pub domains: Vec<String>,
    #[serde(alias = "confirm")]
    pub asks_each_use: bool,
    /// Seconds since 1970 when keep drops it.
    pub expires: Option<u64>,
}

impl Item {
    /// What the person calls it.
    #[must_use]
    pub fn title(&self) -> &str {
        if self.label.is_empty() {
            &self.name
        } else {
            &self.label
        }
    }
}

/// A saved password that turned up where it should not be.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Exposure {
    pub at: String,
    pub name: String,
    pub label: String,
    /// Where it was: "a message", "Bash output".
    pub place: String,
    /// A model has read it. Otherwise it was taken out on the way.
    pub reached: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Asks {
    /// To have a value typed in and saved.
    #[default]
    Value,
    /// To use a saved one, once.
    Use,
}

/// Something an agent waits on the person for.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Waiting {
    pub id: String,
    pub item: Item,
    pub reason: String,
    #[serde(default)]
    pub kind: Asks,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub items: Vec<Item>,
    pub exposures: Vec<Exposure>,
}

/// What the person entered about a password. An empty name is made from the label.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub name: String,
    pub label: String,
    pub username: String,
    pub note: String,
    pub domains: String,
    /// Agents use it without asking each time.
    pub trusted: bool,
    /// Hours until it goes away. Zero keeps it for good.
    pub hours: u32,
}

/// Texts with every saved password replaced by its name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Cleaned {
    pub names: Vec<String>,
    /// As many as were given, or none when nothing was found.
    pub texts: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keep {
    program: PathBuf,
    files: bool,
}

/// The names keep takes: lowercase letters, digits, dots, dashes, underscores.
fn plain(label: &str) -> String {
    let mut name = String::new();
    for c in label.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            name.push(c);
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
        if name.len() >= 64 {
            break;
        }
    }
    name.trim_end_matches('-').to_owned()
}

fn number(said: &Value, key: &str) -> u64 {
    said.get(key).and_then(Value::as_u64).unwrap_or_default()
}

impl Keep {
    /// The installed keep, when it is new enough to answer an app.
    #[must_use]
    pub fn find() -> Option<Self> {
        Self::at(companion::find("keep", "OMARCHYCODE_KEEP")?)
    }

    fn at(program: PathBuf) -> Option<Self> {
        let said = companion::hello("keep", &program)?;
        let said = said.get("ok")?;
        let can = |what: &str| {
            let all = said.get("features").and_then(Value::as_array);
            all.is_some_and(|all| all.iter().any(|f| f == what))
        };
        let files = ["import", "export", "settings"].into_iter().all(can);
        (number(said, "protocol") >= PROTOCOL).then_some(Self { program, files })
    }

    #[cfg(test)]
    pub(crate) fn stand_in(program: PathBuf) -> Self {
        Self {
            program,
            files: false,
        }
    }

    /// Whether it brings in and writes files, and has settings.
    #[must_use]
    pub fn has_files(&self) -> bool {
        self.files
    }

    #[must_use]
    pub(crate) fn program(&self) -> &Path {
        &self.program
    }

    fn ask(&self, request: Zeroizing<String>, limit: Duration) -> Result<Value> {
        let mut said = companion::exchange("keep", &self.program, request, limit)?;
        Ok(said.get_mut("ok").map_or_default(Value::take))
    }

    fn call(&self, request: &Value) -> Result<Value> {
        self.ask(Zeroizing::new(request.to_string()), SOON)
    }

    /// Send a value along. The request is wiped once keep has it.
    fn give(&self, request: &Value, value: &Zeroizing<String>) -> Result<Value> {
        self.ask(companion::sealed(request, "value", value)?, SOON)
    }

    /// Every saved password without its value, and what got out.
    /// # Errors
    /// Reports a locked keyring, in keep's words.
    pub fn saved(&self) -> Result<Saved> {
        Ok(serde_json::from_value(self.call(&json!({"op": "list"}))?)?)
    }

    /// What agents wait on the person for, oldest first.
    /// # Errors
    /// Reports an unanswered request.
    pub fn waiting(&self) -> Result<Vec<Waiting>> {
        let mut said = self.call(&json!({"op": "requests"}))?;
        let list = said.get_mut("requests").map(Value::take);
        Ok(serde_json::from_value(list.unwrap_or_default())?)
    }

    /// Say that the person is typing the value here, so nothing else asks.
    /// # Errors
    /// Reports a request that is over.
    pub fn begin(&self, id: &str) -> Result<()> {
        self.call(&json!({"op": "begin", "id": id})).map(drop)
    }

    /// # Errors
    /// Reports a request that is over.
    pub fn decide(&self, id: &str, allow: bool) -> Result<()> {
        let op = if allow { "allow" } else { "deny" };
        self.call(&json!({"op": op, "id": id})).map(drop)
    }

    /// Turn down a request for a value.
    /// # Errors
    /// Reports a request that is over.
    pub fn cancel(&self, id: &str) -> Result<()> {
        self.call(&json!({"op": "cancel", "id": id})).map(drop)
    }

    /// Give the value an agent asked for. keep saves it and tells the agent its name.
    /// # Errors
    /// Reports a request that is over and a value keep does not take.
    pub fn answer(
        &self,
        id: &str,
        value: &Zeroizing<String>,
        (trusted, hours): (bool, u32),
    ) -> Result<()> {
        let request = json!({"op": "answer", "id": id, "trusted": trusted, "hours": hours});
        self.give(&request, value).map(drop)
    }

    /// Save a password, or a random one when no value is given.
    /// # Errors
    /// Reports a taken or invalid name and a value keep does not take.
    pub fn save(&self, entry: &Entry, value: Option<&Zeroizing<String>>) -> Result<String> {
        let mut entry = entry.clone();
        if entry.name.trim().is_empty() {
            entry.name = plain(&entry.label);
        }
        check(!entry.name.is_empty(), "Give it a name")?;
        let mut request = serde_json::to_value(&entry)?;
        let op = if value.is_some() { "save" } else { "generate" };
        if let Some(map) = request.as_object_mut() {
            map.insert("op".into(), op.into());
        }
        match value {
            Some(value) => self.give(&request, value)?,
            None => self.call(&request)?,
        };
        Ok(entry.name)
    }

    /// Give a saved password a new value, or a random one, and keep the rest.
    /// # Errors
    /// Reports a missing name and a value keep does not take.
    pub fn replace(&self, name: &str, value: Option<&Zeroizing<String>>) -> Result<()> {
        let op = if value.is_some() { "save" } else { "generate" };
        let request = json!({"op": op, "name": name, "replace": true});
        match value {
            Some(value) => self.give(&request, value).map(drop),
            None => self.call(&request).map(drop),
        }
    }

    /// Change what is known about a password. `hours` of none leaves its end as it is.
    /// # Errors
    /// Reports a missing name and details keep does not take.
    pub fn change(&self, entry: &Entry, hours: Option<u32>) -> Result<()> {
        let mut request = serde_json::to_value(entry)?;
        if let Some(map) = request.as_object_mut() {
            map.insert("op".into(), "change".into());
            map.remove("hours");
            if let Some(hours) = hours {
                map.insert("hours".into(), hours.into());
            }
        }
        self.call(&request).map(drop)
    }

    /// # Errors
    /// Reports a missing name.
    pub fn forget(&self, name: &str) -> Result<()> {
        self.call(&json!({"op": "forget", "name": name})).map(drop)
    }

    /// Put a password on the clipboard. Returns the seconds until keep takes it off.
    /// # Errors
    /// Reports a missing name or clipboard.
    pub fn copy(&self, name: &str) -> Result<u64> {
        let said = self.call(&json!({"op": "copy", "name": name}))?;
        Ok(number(&said, "seconds"))
    }

    /// The person knows about an exposure and leaves the password as it is.
    /// # Errors
    /// Reports a record that cannot be written.
    pub fn settle(&self, name: &str) -> Result<()> {
        self.call(&json!({"op": "settle", "name": name})).map(drop)
    }

    /// Take saved passwords out of `texts`. A place puts what was found on record.
    fn clean(&self, texts: &[&str], (place, reached): (&str, bool)) -> Result<Cleaned> {
        if texts.iter().all(|t| t.trim().is_empty()) {
            return Ok(Cleaned::default());
        }
        let said =
            self.call(&json!({"op": "scrub", "texts": texts, "place": place, "reached": reached}))?;
        let strings = |key: &str, of: fn(&Value) -> Option<&str>| -> Vec<String> {
            let list = said.get(key).and_then(Value::as_array);
            let list = list.map_or_default(Vec::as_slice);
            list.iter().filter_map(of).map(str::to_owned).collect()
        };
        let names = strings("found", |v| {
            let label = v.get("label")?.as_str().filter(|l| !l.is_empty());
            label.or_else(|| v.get("name")?.as_str())
        });
        let cleaned = strings("texts", Value::as_str);
        check(
            names.is_empty() || cleaned.len() == texts.len(),
            "keep gave an answer that does not fit",
        )?;
        Ok(Cleaned {
            names,
            texts: cleaned,
        })
    }
}

fn base(variable: &str, other: &str) -> Option<PathBuf> {
    if let Some(set) = std::env::var_os(variable).filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(set).join("keep"));
    }
    let home = std::env::var_os("HOME").filter(|_| !other.is_empty())?;
    Some(PathBuf::from(home).join(other).join("keep"))
}

/// Changes whenever keep has a new request or a new exposure. Cheap enough to
/// look at every second, so keep itself only runs when there is something.
#[must_use]
pub fn activity() -> u64 {
    let time = |path: &Path| {
        let changed = path.metadata().ok()?.modified().ok()?;
        changed.duration_since(SystemTime::UNIX_EPOCH).ok()
    };
    let mut seen = blake3::Hasher::new();
    if let Some(record) = base("XDG_STATE_HOME", ".local/state") {
        seen.update(format!("{:?}", time(&record.join("exposures.jsonl"))).as_bytes());
    }
    let asked = base("XDG_RUNTIME_DIR", "").map(|dir| dir.join("requests"));
    if let Some(Ok(entries)) = asked.map(std::fs::read_dir) {
        let mut files: Vec<_> = entries
            .flatten()
            .take(256)
            .map(|e| (e.file_name(), time(&e.path())))
            .collect();
        files.sort();
        seen.update(format!("{files:?}").as_bytes());
    }
    let mut first = [0u8; 8];
    seen.finalize_xof().fill(&mut first);
    u64::from_le_bytes(first)
}

#[cfg(test)]
pub(crate) mod tests;
