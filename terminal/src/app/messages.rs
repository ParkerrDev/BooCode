//! The boxes with every message of a thread and with everything the person
//! wrote. The store searches them, so the oldest words are found as well.
use super::App;
use crate::{
    act::{Act, Over},
    over::{Row, Sheet},
};
use anyhow::{Result, ensure};

/// Messages one box holds at most.
const MOST: usize = 20_000;
/// Words of a message that its row shows.
const WORDS: usize = 40;

/// What the open box was filled for, and where the next page starts.
#[derive(Default)]
pub struct Reading {
    find: String,
    before: Option<i64>,
}

impl App {
    /// The newest messages with these words, and whether there are older ones.
    fn some_messages(&self, find: &str, before: Option<i64>) -> Result<(Vec<Row>, Option<i64>)> {
        let id = self.active_id()?;
        let (messages, older) = self.store.search_message_page(id, find.trim(), before)?;
        let row = |m: &omarchycode::Message| {
            let words: Vec<&str> = m.body.split_whitespace().take(WORDS).collect();
            Row::new(words.join(" "), Act::Revise(m.id))
                .detail(if m.role == "user" { "You" } else { "Agent" })
                .hint(if m.edited { "edited" } else { "" })
        };
        Ok((messages.iter().rev().map(row).collect(), older))
    }

    pub fn list_messages(&mut self) -> Result<Sheet> {
        let (rows, before) = self.some_messages("", None)?;
        ensure!(!rows.is_empty(), "This thread has no messages yet");
        let mut sheet = Sheet::new(Over::Messages, Vec::new());
        sheet.sorted = true;
        sheet.more = before.is_some();
        sheet.fill(rows);
        self.reading = Reading {
            before,
            ..Reading::default()
        };
        Ok(sheet)
    }

    /// What the person wrote before, in any thread.
    fn some_prompts(&self, find: &str) -> Result<Vec<Row>> {
        let all = self.store.prompts(find.trim())?.into_iter();
        let row = |body: String| {
            let words: Vec<&str> = body.split_whitespace().take(WORDS).collect();
            let words = words.join(" ");
            Row::new(words, Act::Put(body))
        };
        Ok(all.map(row).collect())
    }

    pub fn list_prompts(&mut self) -> Result<Sheet> {
        let rows = self.some_prompts("")?;
        ensure!(!rows.is_empty(), "No saved prompts yet");
        let mut sheet = Sheet::new(Over::Prompts, Vec::new());
        sheet.sorted = true;
        sheet.fill(rows);
        self.reading = Reading::default();
        Ok(sheet)
    }

    /// After every key: other words are looked for.
    pub fn search_store(&mut self) -> Result<()> {
        let open = self.view.sheet.as_ref();
        let other = open.filter(|s| s.kind == Over::Prompts && s.find != self.reading.find);
        let Some(find) = other.map(|s| s.find.clone()) else {
            return self.find_messages();
        };
        let rows = self.some_prompts(&find)?;
        if let Some(sheet) = &mut self.view.sheet {
            sheet.fill(rows);
            sheet.at = 0;
        }
        self.reading.find = find;
        Ok(())
    }

    /// The last row brings the page after it.
    fn find_messages(&mut self) -> Result<()> {
        let open = self.view.sheet.as_ref();
        let Some(sheet) = open.filter(|s| s.kind == Over::Messages) else {
            return Ok(());
        };
        let other = sheet.find != self.reading.find;
        let last = sheet.at.saturating_add(1) >= sheet.rows.len();
        let next = last && self.reading.before.is_some() && sheet.rows.len() < MOST;
        if !other && !next {
            return Ok(());
        }
        let find = sheet.find.clone();
        let from = self.reading.before.filter(|_| !other);
        let (new, before) = self.some_messages(&find, from)?;
        if let Some(sheet) = &mut self.view.sheet {
            let mut rows = std::mem::take(&mut sheet.rows);
            if other {
                rows.clear();
                sheet.at = 0;
            }
            rows.extend(new);
            sheet.more = before.is_some();
            let at = sheet.at;
            sheet.fill(rows);
            sheet.at = at;
        }
        self.reading = Reading { find, before };
        Ok(())
    }
}
