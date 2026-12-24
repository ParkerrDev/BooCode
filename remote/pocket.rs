//! What the phone shows besides conversations. Every field has a default, so
//! the app and the computer can be updated apart.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The computer and where its threads stand.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Desk {
    pub computer: String,
    pub addresses: Vec<String>,
    /// The computer's clock, in Unix seconds.
    pub now: i64,
    pub threads: BTreeMap<i64, Fact>,
    /// Provider names and the command behind each.
    pub commands: BTreeMap<String, String>,
    /// The folder of threads without a project.
    pub loose: Option<i64>,
    /// Every project that stands for no project, that folder too.
    pub chats: BTreeSet<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Flag {
    Settled,
    Archived,
    Asleep,
    Unread,
    /// An agent waits for permission.
    Approval,
    Blank,
    /// The last turn failed because the account ran out.
    Limited,
    /// One this side does not know yet.
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fact {
    pub active: Option<i64>,
    pub flags: BTreeSet<Flag>,
    pub issues: u32,
    /// The linked pull request and its last known state.
    pub pull: Option<String>,
    /// Why the last turn failed.
    pub trouble: Option<String>,
    /// The model by the name people know.
    pub model: Option<String>,
    pub done: u32,
    pub tasks: u32,
    pub branch: Option<String>,
}

impl Fact {
    pub fn has(&self, flag: Flag) -> bool {
        self.flags.contains(&flag)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Speed {
    /// Spending faster than the window lasts.
    Ahead,
    #[default]
    Even,
    Under,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Share {
    pub name: String,
    pub left: f64,
    pub resets: Option<String>,
}

/// One quota window, pooled over the accounts that have it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Quota {
    pub label: String,
    pub left: f64,
    /// How much would be left at an even pace.
    pub even: Option<f64>,
    pub speed: Option<Speed>,
    /// The next account to come back, how much of the pool that is, and when.
    pub returns: Option<(f64, String)>,
    pub accounts: Vec<Share>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    pub title: String,
    pub command: String,
    /// What to say when there is no reading.
    pub note: String,
    pub credits: u64,
    pub quotas: Vec<Quota>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spend {
    pub command: String,
    pub threads: u64,
    pub tokens: u64,
    pub cost: Option<f64>,
    /// Tokens and dollars for each period.
    pub series: Vec<(u64, f64)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    pub limits: Vec<Limits>,
    pub periods: Vec<String>,
    pub spend: Vec<Spend>,
    pub threads: u64,
    pub replies: u64,
    pub fresh: u64,
    pub cached: u64,
    pub output: u64,
    /// Replies whose price nobody reported.
    pub unpriced: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pull {
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub author: String,
    /// `open`, `draft`, `merged` or `closed`.
    pub state: String,
    pub labels: Vec<(String, Option<u32>)>,
    pub updated: i64,
    pub added: u64,
    pub removed: u64,
    /// `passing`, `failing` or `pending`.
    pub checks: Option<String>,
    /// `approved`, `changes` or `required`.
    pub verdict: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pulls {
    pub rows: Vec<Pull>,
    pub total: u64,
    pub now: i64,
    /// Why there is no list.
    pub note: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    pub id: i64,
    pub title: String,
    /// `todo`, `doing`, `waiting` or `done`.
    pub state: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskChange {
    Add(String),
    Done(i64, bool),
    Remove(i64),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskEdit {
    pub thread: i64,
    pub change: TaskChange,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Act {
    Settle(bool),
    Archive(bool),
    Unread(bool),
    /// Until a moment, or until woken.
    Snooze(Option<i64>),
    Wake,
    Rename(String),
    Delete,
    Stop,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Organize {
    pub id: i64,
    pub act: Act,
}

/// A model an account offers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Model {
    pub provider: String,
    pub id: String,
    pub name: String,
    /// Effort levels it takes, and the one it starts on.
    pub levels: Vec<String>,
    pub level: String,
    pub favorite: bool,
}

/// Choose what a thread runs on, or start one in a project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Choose {
    pub thread: Option<i64>,
    pub project: i64,
    pub provider: String,
    pub model: Option<String>,
    pub level: Option<String>,
}
