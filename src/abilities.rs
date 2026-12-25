//! What an agent can do in a folder beyond its own tools: the skills and
//! commands a person can call by name, and the MCP servers it starts.
//!
//! Claude and Codex are asked for their lists, as T3 Code does. The other
//! agents keep skills in folders, which are read here.
mod disk;
mod probe;
mod servers;
mod speak;
#[cfg(test)]
mod tests;

pub(crate) use speak::speak;

use crate::Profile;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Mutex,
};

/// The most of one kind that is kept.
const MAX: usize = 512;

/// Where a skill comes from, in the order T3 Code names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Personal,
    Project,
    App,
    System,
    Provider,
}

impl Origin {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Personal => "Personal Skill",
            Self::Project => "Project Skill",
            Self::App => "App Skill",
            Self::System => "System Skill",
            Self::Provider => "Provider Skill",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skill {
    /// What a person types after `$`.
    pub name: String,
    pub detail: String,
    pub origin: Origin,
    pub path: Option<PathBuf>,
}

/// A command the agent answers to when a prompt starts with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub name: String,
    pub detail: String,
}

/// An MCP server an agent starts. `runs` is a program's name or a web
/// address without its path, so no key in a setting is ever shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    pub runs: String,
    pub on: bool,
    pub project: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Abilities {
    pub skills: Vec<Skill>,
    pub commands: Vec<Command>,
    pub servers: Vec<Server>,
    /// Why the agent's own list is missing, when it could not be read.
    pub note: Option<String>,
}

/// The skills each agent last listed. Plugins put theirs where a folder scan
/// does not look, and a prompt can name one right after it was offered.
static LISTED: Mutex<BTreeMap<String, Vec<Skill>>> = Mutex::new(BTreeMap::new());

fn listed(profile: &Profile) -> Vec<Skill> {
    LISTED
        .lock()
        .ok()
        .and_then(|all| all.get(&profile.command).cloned())
        .unwrap_or_default()
}

impl Profile {
    /// The names of the servers in the agent's own settings, on or off.
    pub(crate) fn own_servers(&self, folder: &Path) -> Vec<String> {
        let all = servers::read(self, folder);
        all.into_iter().map(|s| s.name).collect()
    }

    /// What this account's agent offers in `folder`. It starts the agent's
    /// own list request where there is one, so call it on a worker thread.
    #[must_use]
    pub fn abilities(&self, folder: &Path) -> Abilities {
        let mut found = Abilities {
            servers: servers::read(self, folder),
            ..Abilities::default()
        };
        let asked = match self.command.as_str() {
            "claude" => Some(probe::claude(self, folder)),
            "codex" => Some(probe::codex(self, folder).map(|skills| (skills, Vec::new()))),
            _ => None,
        };
        match asked {
            Some(Ok((skills, commands))) => {
                found.skills = skills;
                found.commands = commands;
            }
            other => {
                found.skills = disk::skills(self, folder);
                found.note = other.and_then(Result::err).map(|e| e.to_string());
            }
        }
        found.skills.truncate(MAX);
        found.commands.truncate(MAX);
        if let Ok(mut all) = LISTED.lock() {
            all.insert(self.command.clone(), found.skills.clone());
        }
        found
    }
}
