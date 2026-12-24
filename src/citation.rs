use crate::{MAX_PROMPT_BYTES, Result, check};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::ops::Range;

pub const MAX_CITATIONS: usize = 16;
pub const MAX_EXCERPT: usize = 8_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum QuoteSource {
    Message { message: i64, version: i64 },
    Stream { turn: String },
}

/// A saved excerpt is independent of subsequent edits to its source.
/// The byte range refers to the original Markdown, not the display text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Citation {
    pub thread: i64,
    #[serde(flatten)]
    pub source: QuoteSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_hash: Option<String>,
    pub span: Range<usize>,
    pub text: String,
    pub comment: String,
}

impl Citation {
    #[must_use]
    pub fn stream_prefix(body: &str, end: usize) -> Option<String> {
        Some(
            blake3::hash(body.get(..end)?.as_bytes())
                .to_hex()
                .to_string(),
        )
    }

    #[must_use]
    pub fn unchanged(&self, message: &crate::Message) -> bool {
        if message.body.get(self.span.clone()).is_none() {
            return false;
        }
        match &self.source {
            QuoteSource::Message {
                message: id,
                version,
            } => *id == message.id && *version == message.version,
            QuoteSource::Stream { turn } => {
                message.work.as_ref().is_some_and(|w| &w.turn == turn)
                    && self.prefix_hash.is_some()
                    && self.prefix_hash == Self::stream_prefix(&message.body, self.span.end)
            }
        }
    }

    /// # Errors
    /// Rejects invalid positions, oversized excerpts and malformed comments.
    pub fn validate(&self) -> Result<()> {
        check(
            self.thread > 0
                && match &self.source {
                    QuoteSource::Message { message, version } => *message > 0 && *version >= 0,
                    QuoteSource::Stream { turn } => crate::work::valid_turn(turn),
                }
                && self
                    .prefix_hash
                    .as_ref()
                    .is_none_or(|d| blake3::Hash::from_hex(d).is_ok())
                && !self.span.is_empty()
                && self.span.end <= 32 * 1024 * 1024,
            "Invalid quote location",
        )?;
        check(
            !self.text.trim().is_empty()
                && !self.text.contains('\0')
                && !self.comment.contains('\0')
                && self.text.encode_utf16().take(MAX_EXCERPT + 1).count() <= MAX_EXCERPT
                && self.comment.encode_utf16().take(MAX_EXCERPT + 1).count() <= MAX_EXCERPT,
            "Keep each quote and comment within 8,000 characters",
        )
    }

    /// Only the quoted text and comments become part of the provider's prompt.
    /// # Errors
    /// Rejects prompts that exceed the submission budget.
    pub fn prefix(quotes: &[Self]) -> Result<String> {
        check(
            quotes.len() <= MAX_CITATIONS,
            "Keep up to 16 quotes in a draft",
        )?;
        let mut body = String::new();
        for q in quotes.iter().take(MAX_CITATIONS) {
            q.validate()?;
            body.push_str("> ");
            body.push_str(&q.text.replace('\n', "\n> "));
            body.push('\n');
            if !q.comment.trim().is_empty() {
                body.push_str(q.comment.trim());
                body.push('\n');
            }
            body.push('\n');
            check(
                body.len() <= MAX_PROMPT_BYTES,
                "Shorten the quoted text or comments",
            )?;
        }
        Ok(body)
    }

    pub(crate) fn save(
        db: &Connection,
        message: i64,
        project: i64,
        prompt: &str,
        quotes: &[Self],
    ) -> Result<()> {
        if quotes.is_empty() {
            return Ok(());
        }
        check(
            prompt.starts_with(&Self::prefix(quotes)?),
            "The quoted draft changed",
        )?;
        let mut source = db.prepare(
            "SELECT EXISTS(SELECT 1 FROM messages m JOIN threads t ON t.id=m.thread
             WHERE m.thread=? AND m.id=? AND m.role='assistant' AND t.project=?)",
        )?;
        let mut stream = db.prepare(
            "SELECT EXISTS(SELECT 1 FROM reply_turns r JOIN threads t ON r.thread=t.id
            WHERE r.thread=? AND r.turn=? AND t.project=?)",
        )?;
        for q in quotes.iter().take(MAX_CITATIONS) {
            let valid = match &q.source {
                QuoteSource::Message { message, .. } => {
                    source.query_row(params![q.thread, message, project], |row| row.get(0))?
                }
                QuoteSource::Stream { turn } => {
                    stream.query_row(params![q.thread, turn, project], |row| row.get(0))?
                }
            };
            check(
                valid,
                "The source is no longer in this project. Remove its quote before sending.",
            )?;
        }
        db.execute(
            "INSERT INTO message_citations(message,quotes) VALUES(?,?)",
            params![message, serde_json::to_string(quotes)?],
        )?;
        Ok(())
    }

    pub(crate) fn read(db: &Connection, message: i64, body: &str) -> Result<Vec<Self>> {
        let json: String = db.query_row(
            "SELECT quotes FROM message_citations WHERE message=?",
            [message],
            |r| r.get(0),
        )?;
        let quotes = serde_json::from_str::<Vec<Self>>(&json)?;
        if body.starts_with(&Self::prefix(&quotes)?) {
            Ok(quotes)
        } else {
            Ok(Vec::new())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use anyhow::Context;

    #[test]
    fn old_links_still_open_and_neither_link_can_cross_projects() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let thread = store.thread(1, "Codex", None)?;
        let db = store.writer()?;
        db.execute(
            "INSERT INTO messages(thread,role,body) VALUES(?,'user','go')",
            [thread],
        )?;
        let message = db.last_insert_rowid();
        let turn = crate::work::start(&db, thread, message)?;
        db.execute(
            "INSERT INTO messages(thread,role,body) VALUES(?,'assistant','hello')",
            [thread],
        )?;
        let reply = db.last_insert_rowid();
        crate::work::Log::new().save(&db, thread, &turn, reply)?;
        let saved = serde_json::json!({
            "thread":thread, "message":reply, "version":0, "span":{"start":0, "end":5},
            "text":"hello", "comment":""
        });
        let old: Citation = serde_json::from_value(saved.clone())?;
        assert_eq!(serde_json::to_value(&old)?, saved);
        let (page, _) = store.desktop_page(thread, None)?;
        assert!(old.unchanged(page.last().context("Missing assistant")?));
        let live = Citation {
            source: QuoteSource::Stream { turn },
            prefix_hash: Citation::stream_prefix("hello", 5),
            ..old.clone()
        };
        let other = store.project("Other", &[dir.path().display().to_string()])?;
        for link in [old, live] {
            let quotes = [link];
            let prompt = Citation::prefix(&quotes)?;
            assert_eq!(prompt, "> hello\n\n");
            assert!(Citation::save(&db, message, other, &prompt, &quotes).is_err());
            Citation::save(&db, message, 1, &prompt, &quotes)?;
            assert_eq!(Citation::read(&db, message, &prompt)?, quotes);
            db.execute("DELETE FROM message_citations WHERE message=?", [message])?;
        }
        Ok(())
    }
}
