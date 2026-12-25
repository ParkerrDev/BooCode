//! Plain data for the screen. `app` fills it from the store and the parts draw
//! it, so a part can be drawn and tested without a store.
use std::{cell::Cell, time::Instant};

/// Names a pane for as long as it is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PaneKey(pub u32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    Rail,
    #[default]
    Write,
    Stream,
    Aside,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Threads,
    Usage,
    Changes,
}

/// A section of the panel at the right that can fold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Place,
    Tasks,
    Agents,
    Queue,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Working,
    /// It asks the person for something.
    Waiting,
    /// It finished and nobody has looked yet.
    Fresh,
    Failed,
    Draft,
}

/// One thread in the list at the left.
#[derive(Clone, Debug, Default)]
pub struct Card {
    pub id: i64,
    pub title: String,
    /// Empty for a chat without a project.
    pub project: String,
    /// The program that works in it, for its mark: `claude`, `codex`.
    pub agent: String,
    pub branch: Option<String>,
    /// Another computer it runs on.
    pub computer: Option<String>,
    pub state: State,
    /// How long ago, or how long the turn has run: `4m`.
    pub time: String,
    pub tasks: Option<(usize, usize)>,
    pub issue: Option<String>,
    pub pull: Option<String>,
    pub pinned: bool,
    pub settled: bool,
    pub snoozed: bool,
    pub parent: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct Rail {
    /// This computer's name.
    pub computer: String,
    pub cards: Vec<Card>,
    /// The card the keys are on.
    pub at: usize,
    pub top: usize,
    pub meters: Vec<Meter>,
    /// The person's projects, in their order.
    pub projects: Vec<(i64, String)>,
    /// One list by time instead of one for each project.
    pub recent: bool,
    /// Groups that are not as they start: settled and snoozed start folded.
    pub turned: Vec<Group>,
    /// The title that is being changed where it stands, in the list.
    pub rename: Option<Rename>,
    /// The keys are on the name of a group instead of on a card.
    pub on: Option<Group>,
    /// The wheel moved the list, so it does not follow the marked card.
    pub loose: bool,
    /// Lines it had when it was last drawn.
    pub high: Cell<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Every thread, the last one worked on first.
    All,
    /// Chats without a project.
    Loose,
    /// The threads of a project, by its name.
    Project(u64),
    /// Projects without threads.
    Bare,
    Snoozed,
    Settled,
}

impl Group {
    pub fn project(name: &str) -> Self {
        let start = 0xcbf2_9ce4_8422_2325_u64;
        let hash = name.bytes().fold(start, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        Self::Project(hash)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Rename {
    pub thread: i64,
    pub write: Write,
}

#[derive(Clone, Debug, Default)]
pub struct Meter {
    pub account: String,
    /// `5h`, `week`.
    pub window: String,
    /// From 0 to 1.
    pub used: f32,
    pub resets: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Entry {
    Said {
        id: i64,
        body: String,
        files: Vec<String>,
    },
    Reply {
        id: i64,
        body: String,
    },
    /// Tool calls between two messages, folded into one line.
    Steps {
        id: i64,
        steps: Vec<Step>,
        open: bool,
    },
    /// The conversation went to another model.
    Handoff(String),
    Notice {
        words: String,
        bad: bool,
    },
}

#[derive(Clone, Debug, Default)]
pub struct Step {
    pub kind: StepKind,
    /// The command, the file or the question.
    pub title: String,
    pub output: String,
    pub added: usize,
    pub removed: usize,
    pub running: bool,
    pub failed: bool,
    pub open: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StepKind {
    Command,
    Read,
    Change,
    Search,
    Agent,
    #[default]
    Other,
}

#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub what: String,
    pub why: String,
    /// Names the request, so an answer never goes to the one after it.
    pub ticket: String,
    pub need: Need,
}

/// What it takes to say yes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Need {
    #[default]
    Tool,
    /// It runs as root.
    Root,
    /// The same, and the password was never saved.
    Password,
}

#[derive(Clone, Debug, Default)]
pub struct Pane {
    pub key: PaneKey,
    pub thread: i64,
    pub card: Card,
    pub entries: Vec<Entry>,
    /// Older messages can be read.
    pub older: bool,
    /// Lines above the newest one; zero follows the reply.
    pub back: usize,
    pub started: Option<Instant>,
    pub ask: Option<Ask>,
    pub write: Write,
    pub queue: Vec<String>,
    /// For each of `queue`, where it may have arrived already and why nobody
    /// knows. Empty for one that was not sent.
    pub doubts: Vec<String>,
    pub model: String,
    pub effort: Option<String>,
    pub access: String,
    /// Used share of the context window.
    pub context: Option<f32>,
    pub notice: String,
    /// The queue does not go on by itself.
    pub held: bool,
    /// This computer's name, for the choices of a new thread.
    pub here: String,
}

/// What is being written. `at` is a byte offset on a character boundary.
#[derive(Clone, Debug, Default)]
pub struct Write {
    pub text: String,
    pub at: usize,
    pub mark: Option<usize>,
    pub files: Vec<String>,
    /// Undo, and what the last drawing showed. Belongs to `write`.
    pub memory: crate::write::Memory,
}

#[derive(Clone, Debug, Default)]
pub struct Aside {
    pub folder: String,
    pub branch: Option<String>,
    pub changed: Vec<Changed>,
    /// Its number and its title.
    pub pull: Option<(String, String)>,
    pub tasks: Vec<(String, TaskState)>,
    pub agents: Vec<Card>,
    pub closed: Vec<Side>,
    pub top: usize,
    /// `open`, `merged`, `closed` or `draft`, and where it is on the web.
    pub pull_state: String,
    pub pull_link: Option<String>,
    /// The line the keys are on, among those that do something.
    pub at: usize,
    pub loose: bool,
    pub high: Cell<u16>,
    /// Queued messages it showed when it was last drawn.
    pub waits: Cell<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Changed {
    pub path: String,
    pub added: usize,
    pub removed: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TaskState {
    #[default]
    Waiting,
    Running,
    Done,
}

/// Everything on the screen.
#[derive(Clone, Debug, Default)]
pub struct Screen {
    pub page: Page,
    pub focus: Focus,
    pub rail: Rail,
    pub rail_shown: bool,
    pub panes: Vec<Pane>,
    pub active: usize,
    pub zoom: bool,
    pub aside: Aside,
    pub aside_shown: bool,
    /// Moves the spinners. `app` adds one about ten times a second while
    /// something runs, and leaves it alone otherwise.
    pub beat: usize,
}
