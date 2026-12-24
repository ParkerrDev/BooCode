//! The same skills, MCP servers and rules for every agent on every machine,
//! and MCP servers that start only once they are used. The work is done by the
//! sync that comes with the app. This asks it how it went and what to change.
use crate::{Error, Result, companion, rpc::invalid};
use serde::Deserialize;
use std::{path::PathBuf, process::Command};

/// How the last sync went, and what is chosen for the next.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct State {
    pub last: Option<Last>,
    /// Servers start when an agent first uses them, not with the agent.
    pub lazy: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Last {
    /// Local time, as `2026-12-23 19:21:47`.
    pub at: String,
    /// The computers it is in step with.
    pub reached: Vec<String>,
    pub problems: Vec<String>,
}

/// The sync, on a computer that takes part in one. The copy beside this app
/// comes first.
fn program() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    if !home.join(".config/agent-sync/config.json").is_file() {
        return None;
    }
    if std::env::var_os("OMARCHYCODE_SYNC").is_some() {
        return companion::find("agent-sync", "OMARCHYCODE_SYNC");
    }
    let app = std::env::current_exe().ok()?.canonicalize().ok()?;
    let own = app
        .parent()?
        .join("../share/omarchycode/integrations/sync/agent-sync");
    own.is_file()
        .then_some(own)
        .or_else(|| companion::find("agent-sync", ""))
}

fn ask(words: &[&str]) -> Result<String> {
    let program = program().ok_or_else(|| invalid("Sync is not set up on this computer"))?;
    let done = Command::new("python3")
        .arg("-B")
        .arg(program)
        .args(words)
        .output()?;
    if done.status.success() {
        return Ok(String::from_utf8_lossy(&done.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&done.stderr);
    let last = said.lines().rfind(|line| !line.trim().is_empty());
    Err(Error::Invalid(
        last.unwrap_or("The sync stopped without a word").to_owned(),
    ))
}

/// How things stand. None on a computer that takes part in no sync.
/// # Errors
/// Reports a sync that cannot be asked.
pub fn state() -> Result<Option<State>> {
    if program().is_none() {
        return Ok(None);
    }
    // An older copy answers in plain words, which say nothing here.
    Ok(serde_json::from_str(&ask(&["status", "--json"])?).ok())
}

/// Bring this computer and the others into step. This can take a minute.
/// # Errors
/// Reports why it could not start. What it could not do is in the state.
pub fn now() -> Result<State> {
    ask(&["sync"])?;
    state()?.ok_or_else(|| invalid("Sync is not set up on this computer"))
}

/// Choose whether servers start only when they are used, and write that into
/// every agent's settings.
/// # Errors
/// The same as [`now`].
pub fn set_lazy(on: bool) -> Result<State> {
    ask(&["lazy", if on { "on" } else { "off" }])?;
    now()
}
