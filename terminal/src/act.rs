//! What a person can ask for. The parts return these, `app` carries them out.
use crate::model::{Focus, Group, Page, PaneKey, Side};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Quit,
    Redraw,
    Focus(Focus),
    Page(Page),
    ToggleRail,
    ToggleAside,
    /// Open a thread in the pane in use, or in a new pane beside it.
    Open {
        thread: i64,
        beside: bool,
    },
    New {
        project: Option<i64>,
    },
    ClosePane(PaneKey),
    NextPane,
    Zoom,
    Step {
        back: bool,
    },
    /// The box over the screen.
    Over(Over),
    CloseOver,
    /// Send what is written, now or after the turn that runs.
    Send {
        queue: bool,
    },
    /// Stop the agent and send what is written, or the first that waits.
    Now,
    Stop,
    Permission {
        allow: bool,
    },
    Model {
        provider: String,
        model: Option<String>,
    },
    Effort(Option<String>),
    Access(String),
    Computer(Option<String>),
    Rename {
        thread: i64,
        title: String,
    },
    Settle(i64),
    Snooze {
        thread: i64,
        until: String,
    },
    Unread(i64),
    Pin(i64),
    Archive(i64),
    Fork {
        thread: i64,
        message: i64,
    },
    /// Puts a sent message in the composer again.
    Reuse {
        message: i64,
    },
    Quote(String),
    Copy(String),
    Link(String),
    Attach(String),
    Detach(usize),
    Fold {
        message: i64,
        step: Option<usize>,
    },
    FoldAll,
    /// All of a long message or output, or only its beginning again. The
    /// pane's `stream::Cache::more` carries it out.
    More {
        message: i64,
        step: Option<usize>,
    },
    Scroll(i32),
    Latest,
    Older,
    Section(Side),
    /// Fold or unfold a group of threads: `rail::turn`.
    Group(Group),
    /// The list by time, or by project.
    Recent(bool),
    /// The changes page, at this file of `Aside::changed`.
    File(usize),
    /// Reads the usage page again for the last 1, 7, 30 or 90 days.
    Days(u32),
    /// Mark this period of the usage, or no longer.
    Period(usize),
    /// The same as pressing this key, for what a page shows as a button.
    Press(crossterm::event::KeyCode),
    /// Show this thread in the desktop app again.
    ToDesktop(i64),
    Theme(String),
    Say(String),
    /// Allow this command and every later one that runs as root in its thread.
    Trust,
    /// Writes this at the cursor, in place of the `@`, `$` or `/` word there.
    Put(String),
    /// One message that waits for the agent, counted from the first.
    Queued {
        at: usize,
        what: Waiting,
    },
    /// The pane the keys go to.
    Pane(PaneKey),
    /// Percent the first column and row gain; both zero puts them back.
    Resize {
        columns: i16,
        rows: i16,
    },
    /// A new thread for this agent, or one that helps the open thread.
    Start {
        provider: String,
        delegate: bool,
    },
    /// A new thread on another computer.
    Begin {
        device: String,
        project: i64,
        provider: String,
    },
    /// Puts a message of the conversation in the box to change it.
    Revise(i64),
    Undo(i64),
    Redo(i64),
    /// Takes the last turn back, in a new thread.
    Rewind,
    /// The folder the agent works in, or all of them.
    Folder(Option<String>),
    /// Holds the messages that wait, or lets them go.
    Hold,
    Reload,
    /// A saved version of a file.
    Version(i64),
    /// Turns saving versions of changed files on or off.
    Capture,
    /// Copies a link to the thread, or what it is best known by.
    Reference {
        thread: i64,
        link: bool,
    },
}

/// What to do with a message that waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waiting {
    /// Back in the box, and out of the queue.
    Edit,
    Drop,
    /// Stops the agent and sends it.
    Now,
    Earlier,
    Later,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Over {
    Palette,
    Models,
    Efforts,
    Access,
    Computers,
    Projects,
    Files,
    Skills,
    Keys,
    Menu {
        thread: i64,
        message: Option<i64>,
    },
    Snooze {
        thread: i64,
    },
    Rename {
        thread: i64,
    },
    Settings,
    /// What can be typed after `/`.
    Commands,
    /// The messages that wait for the agent.
    Queue,
    /// The messages of this thread, to find or change one.
    Messages,
    Prompts,
    Branches {
        after: i64,
    },
    Folders,
    /// Saved versions of files.
    Versions,
    /// Which agent to start.
    Agents {
        delegate: bool,
    },
    /// The path of a file to attach.
    Attach,
}
