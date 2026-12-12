//! Shared local state and provider execution for `pBrainCode`.
mod accounts;
pub mod alerts;
mod brain;
mod branches;
pub use branches::{Branch, BranchStart};
mod rpc;
pub use brain::Brain;
mod appearance;
pub use appearance::{Palette, palette, theme_path};
mod analysis;
mod delegation;
pub use delegation::{Child, ChildReply, Delegation};
mod folder;
mod git;
pub mod github;
mod history;
pub mod incidents;
mod lock;
mod model;
pub use history::{Activity, Attachment, ImportReport};
mod provider;
mod run;
mod session;
mod store;
mod turn;
pub mod upstream;
pub use accounts::Profile;
pub use analysis::{Comparison, Variant};
pub use model::ModelLink;
pub use run::Output;
use serde::{Deserialize, Serialize};
pub use session::{Client, Session};
pub use store::{Settings, Store};
pub use turn::{Origin, Permission, Turn};

pub const MAX_PROMPT_BYTES: usize = 128 * 1024;
pub const MAX_REPLY_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Storage(#[from] rusqlite::Error),
    #[error("Invalid JSON: {0}")]
    Data(#[from] serde_json::Error),
    #[error("Stopped")]
    Stopped,
}
pub type Result<T> = std::result::Result<T, Error>;

fn check(ok: bool, reason: &str) -> Result<()> {
    if !ok {
        return Err(Error::Invalid(reason.into()));
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub roots: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Thread {
    pub id: i64,
    pub project: i64,
    pub parent: Option<i64>,
    pub title: String,
    pub provider: String,
    pub status: String,
    pub model: Option<String>,
    #[serde(skip)]
    pub folder: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Message {
    pub id: i64,
    pub role: String,
    pub body: String,
    pub edited: bool,
    #[serde(default)]
    pub can_redo: bool,
    pub version: i64,
}
#[derive(Clone, Debug, Serialize)]
pub struct Revision {
    pub body: String,
    pub depth: u32,
    pub total: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Provider {
    #[serde(skip)]
    pub limits: Vec<ProviderLimit>,
    pub usage_status: String,
    pub valid_until: Option<u64>,
    pub peak: Option<f64>,
    pub name: String,
    pub usage: Option<String>,
    pub reset: Option<String>,
}
#[derive(Clone, Debug)]
pub struct ProviderLimit {
    pub credit: bool,
    pub label: String,
    pub used: Option<f64>,
    pub resets_at: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub projects: Vec<Project>,
    pub threads: Vec<Thread>,
    pub providers: Vec<Provider>,
    pub prompts: Vec<String>,
}
pub use store::validate as validate_body;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Target {
    pub project: i64,
    pub thread: Option<i64>,
    pub parent: Option<i64>,
}

impl Target {
    #[must_use]
    pub fn blank(project: i64) -> Self {
        Self {
            project,
            thread: None,
            parent: None,
        }
    }
}
