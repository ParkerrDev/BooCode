use anyhow::{Context, Result};
use omarchycode::Store;
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, fmt::Write};
use unicode_width::UnicodeWidthChar;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Location {
    before: Option<i64>,
    newer: VecDeque<i64>,
    anchor: Option<usize>,
    // Sessions written before paging counted lines from the bottom.
    offset: usize,
}

impl Location {
    pub fn valid(&self) -> bool {
        self.newer.len() <= 256 && self.before.is_none_or(|id| id > 0)
    }

    pub fn following(&self) -> bool {
        self.before.is_none() && self.anchor.is_none() && self.offset == 0
    }
}

#[derive(Default)]
struct Rows {
    starts: Vec<usize>,
    used: usize,
    width: u16,
    scanned: usize,
    visible: usize,
}

impl Rows {
    fn layout(&mut self, text: &str, width: u16, count: usize) -> Result<()> {
        if self.width != width || self.starts.is_empty() {
            *self = Self {
                width,
                starts: vec![0],
                ..Self::default()
            };
        }
        self.visible = count;
        let remaining = text
            .get(self.scanned..)
            .context("Invalid transcript boundary")?;
        for (relative, c) in remaining.char_indices() {
            let byte = self.scanned.saturating_add(relative);
            if c == '\n' {
                self.starts.push(byte.saturating_add(1));
                self.used = 0;
            } else if !c.is_control() {
                let size = c.width().unwrap_or_default();
                if self.used.saturating_add(size) > usize::from(width) {
                    self.starts.push(byte);
                    self.used = 0;
                }
                self.used = self.used.saturating_add(size);
            }
        }
        self.scanned = text.len();
        Ok(())
    }

    fn bottom(&self) -> usize {
        self.starts.len().saturating_sub(self.visible)
    }

    fn first(&self, at: &Location) -> usize {
        let bottom = self.bottom();
        at.anchor.map_or_else(
            || bottom.saturating_sub(at.offset),
            |byte| {
                self.starts
                    .partition_point(|n| *n <= byte)
                    .saturating_sub(1)
                    .min(bottom)
            },
        )
    }
}

pub(super) struct Transcript {
    pub last_prompt: Option<i64>,
    pub at: Location,
    older: Option<i64>,
    text: String,
    base: usize,
    rows: Rows,
}

impl Transcript {
    pub fn load(store: &Store, id: i64, at: Location) -> Result<Self> {
        let (messages, older) = store.terminal_page(id, at.before)?;
        let last_prompt = messages
            .iter()
            .rev()
            .find(|m| m.role == "user")
            .filter(|_| at.before.is_none())
            .map(|m| m.id);
        let mut text = String::new();
        for message in messages {
            writeln!(text, "{}   {}", message.role, message.body)?;
            for file in &message.attachments {
                writeln!(
                    text,
                    "      {} ({} bytes)",
                    file.name.escape_default(),
                    file.bytes
                )?;
            }
        }
        Ok(Self {
            last_prompt,
            at,
            older,
            base: text.len(),
            text,
            rows: Rows::default(),
        })
    }

    pub fn reload(&mut self, store: &Store, id: i64) -> Result<()> {
        *self = Self::load(store, id, self.at.clone())?;
        Ok(())
    }

    pub fn latest(&mut self, store: &Store, id: i64) -> Result<()> {
        if self.at.before.is_some() {
            *self = Self::load(store, id, Location::default())?;
        } else {
            self.at = Location::default();
        }
        Ok(())
    }

    pub fn home(&mut self) {
        self.at.anchor = Some(0);
        self.at.offset = 0;
    }

    pub fn label(&self) -> &'static str {
        if self.at.before.is_some() {
            "   History · End for latest"
        } else if self.older.is_some() {
            "   Ctrl+B PgUp older"
        } else {
            ""
        }
    }

    pub fn page(&mut self, store: &Store, id: i64, up: bool) -> Result<()> {
        let mut at = self.at.clone();
        if up {
            let Some(cursor) = self.older else {
                return Ok(());
            };
            if let Some(current) = at.before {
                if at.newer.len() >= 256 {
                    at.newer.pop_front();
                }
                at.newer.push_back(current);
            }
            at.before = Some(cursor);
            at.anchor = None;
        } else if at.before.is_some() {
            at.before = at.newer.pop_back();
            at.anchor = Some(0);
        } else {
            return Ok(());
        }
        at.offset = 0;
        *self = Self::load(store, id, at)?;
        Ok(())
    }

    pub fn scroll(&mut self, store: &Store, id: i64, up: bool) -> Result<()> {
        let current = self.rows.first(&self.at);
        let end = self.rows.bottom();
        if !up && current == end && self.at.before.is_none() {
            return self.latest(store, id);
        }
        if (up && current == 0) || (!up && current == end) {
            return self.page(store, id, up);
        }
        let next = if up {
            current.saturating_sub(4)
        } else {
            current.saturating_add(4)
        };
        self.at.offset = 0;
        self.at.anchor = self.rows.starts.get(next).copied().filter(|_| next < end);
        Ok(())
    }

    pub fn reset_reply(&mut self) {
        self.text.truncate(self.base);
        self.rows = Rows::default();
    }

    pub fn lines(&mut self, reply: &str, width: u16, count: usize) -> Result<Vec<String>> {
        if self.at.before.is_none() {
            let known = self.text.len().saturating_sub(self.base);
            self.text
                .push_str(reply.get(known..).context("Invalid reply boundary")?);
        }
        self.rows.layout(&self.text, width, count)?;
        let first = self.rows.first(&self.at);
        if self.at.offset != 0 {
            self.at.offset = 0;
            self.at.anchor = self.rows.starts.get(first).copied();
        }
        let mut result = Vec::with_capacity(count);
        for (row, &start) in self.rows.starts.iter().enumerate().skip(first).take(count) {
            let end = self
                .rows
                .starts
                .get(row.saturating_add(1))
                .copied()
                .unwrap_or(self.text.len());
            result.push(super::clip(
                self.text.get(start..end).context("Missing row")?,
                width,
            ));
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_down_resumes_live_output_after_the_page_fits() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let id = store.thread(1, "Codex", None)?;
        let mut history = Transcript::load(&store, id, Location::default())?;
        let initial = "first\nsecond\nthird";
        history.lines(initial, 20, 2)?;
        for _ in 0..8 {
            history.scroll(&store, id, true)?;
        }
        assert_eq!(history.lines(initial, 20, 2)?, ["first", "second"]);
        history.lines(initial, 20, 3)?;
        history.scroll(&store, id, false)?;
        let updated = format!("{initial}\nfourth");
        assert_eq!(
            history.lines(&updated, 20, 3)?,
            ["second", "third", "fourth"]
        );
        Ok(())
    }

    #[test]
    fn multibyte_text_reflows_at_the_same_passage_while_output_grows() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let id = store.thread(1, "Codex", None)?;
        let mut history = Transcript::load(&store, id, Location::default())?;
        let mut output = "界🌳".repeat(35_000);
        output.push_str("\nfirst\nsecond\nthird\nfourth\nfifth\nsixth\nseventh");
        let last = history.lines(&output, 12, 3)?;
        assert_eq!(last, ["fifth", "sixth", "seventh"]);
        history.scroll(&store, id, true)?;
        let first = history.lines(&output, 12, 3)?;
        assert_eq!(first, ["first", "second", "third"]);
        output.push_str("\nmore\nmore\nmore");
        assert_eq!(history.lines(&output, 24, 3)?, first);
        assert_eq!(history.lines(&output, 12, 3)?, first);
        history.home();
        assert_eq!(history.lines(&output, 6, 1)?, ["界🌳界"]);
        history.latest(&store, id)?;
        assert_eq!(history.lines(&output, 6, 2)?, ["more", "more"]);
        Ok(())
    }

    #[test]
    fn incremental_layout_keeps_exact_fit_and_drops_terminal_control_codes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let id = store.thread(1, "Codex", None)?;
        let mut history = Transcript::load(&store, id, Location::default())?;
        let mut output = String::new();
        for part in ["abcd", "ef", "界", "\n", "\n", "y\u{1b}[2J\r", "🙂"] {
            output.push_str(part);
            assert_eq!(
                history.lines(&output, 4, 40)?,
                crate::tui::wrap("", &output, 4)
            );
        }
        assert_eq!(
            history.lines(&output, 4, 40)?,
            ["abcd", "ef界", "", "y[2J", "🙂"]
        );
        Ok(())
    }
}
