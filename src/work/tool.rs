use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolState {
    Running,
    Completed,
    Failed,
    Declined,
    Interrupted,
}

impl ToolState {
    pub(super) fn from_storage(status: &str) -> Self {
        match status {
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "declined" => Self::Declined,
            _ => Self::Interrupted,
        }
    }

    pub(crate) fn stored(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Declined => "declined",
            Self::Running | Self::Interrupted => "interrupted",
        }
    }

    #[must_use]
    pub fn problem(self) -> bool {
        !matches!(self, Self::Completed | Self::Running)
    }
}

#[derive(Clone, Debug)]
pub struct Tool {
    pub number: u32,
    pub name: String,
    pub state: ToolState,
    pub detail: String,
    pub elapsed_ms: Option<u32>,
    pub body: super::Body,
    key: Option<blake3::Hash>,
}

fn label(raw: &str) -> String {
    raw.chars()
        .take(256)
        .map(|c| match c {
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => ' ',
            c if c.is_control() => ' ',
            _ => c,
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

impl Tool {
    #[must_use]
    pub fn new(name: &str, state: ToolState) -> Self {
        Self {
            name: label(name),
            state,
            key: None,
            detail: String::new(),
            number: 0,
            elapsed_ms: None,
            body: super::Body::default(),
        }
    }

    #[must_use]
    pub fn describe(mut self, detail: &str) -> Self {
        self.detail = label(detail);
        self
    }

    pub(crate) fn include_file(&mut self, path: Option<&str>) {
        if matches!(
            self.name.as_str(),
            "read" | "Read" | "edit" | "Edit" | "write" | "Write"
        ) && let Some(leaf) = path.and_then(|p| p.rsplit(['/', '\\']).next())
            && leaf.len() <= 160
            && !leaf.contains(['?', '#'])
        {
            self.detail = label(leaf);
        }
    }

    pub(crate) fn identify(mut self, id: &str) -> Self {
        if !id.is_empty() {
            self.key = Some(blake3::hash(id.as_bytes()));
        }
        self
    }

    pub(crate) fn display(&self) -> String {
        let result = match self.state {
            ToolState::Running => "started",
            ToolState::Completed => "finished",
            ToolState::Failed => "failed",
            ToolState::Declined => "declined",
            ToolState::Interrupted => "interrupted",
        };
        format!("Tool {} {result}\n", self.name)
    }
}

pub(super) struct Entry {
    pub tool: Tool,
    pub started: Instant,
}

// Keep native IDs after rows leave the activity window. A replay or late
// completion still belongs to its original call. Shell v1 has no item ID.
#[derive(Default)]
pub(super) struct Registry {
    native: HashMap<blake3::Hash, Option<u32>>,
    unnamed: HashMap<blake3::Hash, VecDeque<u32>>,
}

impl Registry {
    pub fn number(&mut self, next: &Tool, fresh: u32) -> Option<u32> {
        let starting = next.state == ToolState::Running;
        if let Some(key) = next.key {
            if let Some(running) = self.native.get_mut(&key) {
                if starting {
                    return None;
                }
                return running.take();
            }
            if self.native.len() >= 262_144 {
                return None;
            }
            self.native.insert(key, starting.then_some(fresh));
        } else {
            let key = blake3::hash(next.name.as_bytes());
            if starting {
                if fresh > 262_144 {
                    return None;
                }
                self.unnamed.entry(key).or_default().push_back(fresh);
            } else if let Some(queue) = self.unnamed.get_mut(&key)
                && let Some(number) = queue.pop_front()
            {
                return Some(number);
            }
        }
        Some(fresh)
    }
}

impl Entry {
    pub fn finish(&mut self, next: &Tool) -> Option<&Tool> {
        if self.tool.state != ToolState::Running || next.state == ToolState::Running {
            return None;
        }
        self.tool.state = next.state;
        self.tool.elapsed_ms = next
            .elapsed_ms
            .or_else(|| Some(millis(self.started.elapsed())));
        if !next.detail.is_empty() {
            self.tool.detail.clone_from(&next.detail);
        }
        self.tool.merge(&next.body);
        Some(&self.tool)
    }
}

pub(super) fn millis(t: Duration) -> u32 {
    u32::try_from(t.as_millis()).unwrap_or(u32::MAX)
}
