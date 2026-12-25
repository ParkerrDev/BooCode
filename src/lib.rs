//! Shared local state and provider execution for `P3 Code`.
pub mod abilities;
pub mod access;
mod accounts;
pub mod actionshell;
pub mod agent_workspace;
pub mod alerts;
mod brain;
mod branches;
pub mod browser;
mod handoff;
pub use handoff::{Endpoint, PromptModel, Shared, Transfer, TransferState};
pub mod around;
pub mod choices;
mod citation;
pub mod commands;
mod companion;
pub mod experiments;
pub mod extensions;
pub mod leftovers;
pub mod market;
pub mod refine;
pub mod routines;
pub mod switches;
pub mod typed;
pub use branches::{Branch, BranchStart, RewindPoint};
pub use citation::{Citation, MAX_CITATIONS, MAX_EXCERPT, QuoteSource};
mod rpc;
pub use brain::skills;
pub use brain::{
    ActionEvidence, ActionLog, ActionMatch, ActionRevision, Brain, CountLesson, CountReview,
    FailedCounts, PickHistory, Suggestion, Teach,
};
mod appearance;
pub use appearance::{
    Palette, desktop_corner, desktop_font, over, palette, system_sans, theme_path, vetro,
};
mod icon;
pub use icon::{install_icon, themed_icon};
mod analysis;
pub mod away;
mod delegation;
pub mod drafts;
pub use delegation::{Child, ChildReply, Delegation};
pub mod fallback;
mod files;
pub use files::{DraftFile, MAX_FILES};
pub mod helpers;
pub mod keep;
mod listing;
pub use listing::folder_files;
mod folder;
pub use folder::REPLACED;
pub mod frontier;
pub mod fuzzy;
mod git;
pub use git::clone_address;
pub mod auto;
pub mod github;
pub mod goal;
pub mod habits;
mod history;
pub mod incidents;
pub mod interface;
pub mod lab;
pub mod ladder;
mod lock;
pub mod machine;
pub mod manifest;
pub mod mcp;
pub mod meter;
mod model;
pub mod names;
pub mod notices;
pub mod organize;
pub mod tasks;
pub use history::{
    Activity, Attachment, Follow, Followed, ImportReport, Imported, Parcel, PastWork,
    Place as ParcelPlace, Schedule, Source, T3Preferences, Unsupported,
};
pub mod pools;
mod provider;
pub use provider::auth::{AccountRequest, AccountStatus};
pub use provider::discovery::{
    AvailableModel, Challenge, ListedModel, OpenCodeModel, split_effort,
};
pub mod project_icon;
pub mod quota;
pub mod recovery;
mod run;
mod send_grace;
pub use send_grace::{MAX_PROMPT_BYTES, local_prompt};
mod harness;
mod scratch;
pub mod seat;
mod session;
pub mod setup;
pub use harness::{FirstRequest, LEAN_HARNESSES, Reach};
pub mod statistics;
mod store;
pub mod story;
pub mod suggest;
pub mod sync;
mod tail;
pub use tail::{Tail, Writer as TailWriter};
pub mod thread_link;
pub mod threads;
mod timeline;
pub mod tools;
pub mod twofa;
pub use timeline::TurnPreview;
mod turn;
mod work;
pub use work::{Body, Edits, NOTE, Tool, ToolState, Work};
/// Linux user services: refresh watchers after the CLI is replaced.
#[cfg(target_os = "linux")]
pub mod services;
pub mod upstream;
pub use accounts::{MULTI_ACCOUNT, Profile, UsageAccount, UsageWindow};
pub use analysis::{
    Board, Comparison, Entry as SourceEntry, Listing as SourceListing, Metric as SourceMetric,
    PlanReport, PlanUsage, Ranking, Reading as SourceReading, Source as ModelSource, Standing,
    Task, Variant, line as model_line, model_slug, number as source_number,
    order as measured_order,
};
pub use run::{DeliveryTarget, Output};
use serde::{Deserialize, Serialize};
pub use session::{Client, Session, drafts::DraftSave};
pub use store::{
    PhonePage, Settings, Store, check_import_schema, inspect_import_schema,
    schema_version as checked_workspace_version, workspace_table_sql,
};
pub use turn::{Origin, Permission, Turn};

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
    /// A newer P3 Code wrote this workspace. Retrying cannot help.
    #[error("This workspace needs a compatible version of BooCode.")]
    Incompatible,
}

/// Exit status for a workspace written by a newer version (`EX_CONFIG`).
/// Service units list it in `RestartPreventExitStatus`, so they stop once.
pub const INCOMPATIBLE_EXIT: u8 = 78;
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The provider's faster service tier is on for this thread's turns.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fast: bool,
    #[serde(skip)]
    pub folder: Option<String>,
    /// The most recently linked pull request, which Copy reference copies.
    #[serde(skip)]
    pub pull: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Message {
    pub id: i64,
    pub role: String,
    pub body: String,
    #[serde(skip)]
    pub attachments: Vec<Attachment>,
    #[serde(skip)]
    pub citations: Vec<Citation>,
    #[serde(skip)]
    pub work: Option<Work>,
    #[serde(skip)]
    pub organization: bool,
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
#[derive(Clone, Debug, Serialize)]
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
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
