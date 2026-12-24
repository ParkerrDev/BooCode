//! What a person keeps telling their agents: the prompts, sentences, words
//! and phrases they say most, and how long their prompts are.
//!
//! It is counted from `BooCode`'s own messages and from the transcripts
//! Claude Code and Codex keep, which hold what T3 Code sent too. Nothing is
//! written down: the counts live in memory.
mod count;
mod read;
#[cfg(test)]
mod tests;

pub use count::count;
pub use read::Reader;

/// Where a prompt was sent from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum App {
    BooCode,
    Claude,
    Codex,
}

impl App {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::BooCode => "BooCode",
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    /// Seconds since 1970, when the transcript tells.
    pub at: Option<i64>,
    pub app: App,
    pub body: String,
}

/// Something said more than once, and how often.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Often {
    pub words: String,
    pub times: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Habits {
    pub prompts: usize,
    pub words: u64,
    /// Tokens in a prompt: the mean, the middle one and the longest.
    pub average: u64,
    pub middle: u64,
    pub longest: u64,
    /// Days with at least one prompt.
    pub days: usize,
    /// The hour with the most prompts, on this computer's clock.
    pub hour: Option<u8>,
    pub repeated: Vec<Often>,
    pub sentences: Vec<Often>,
    pub common: Vec<Often>,
    pub phrases: Vec<Often>,
    pub apps: Vec<(App, usize)>,
}
