//! Each agent harness runs either as installed (its own default) or with P3 Code's
//! lean launch, which keeps the user's instructions and the built-in tools but
//! leaves out MCP servers, plugins, apps and skills that inflate the first request.
use crate::{Result, Store, check};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Harnesses whose launch P3 Code knows how to slim.
pub const LEAN_HARNESSES: [&str; 2] = ["codex", "claude"];

/// What the first model request of a reply carried, as the provider reported it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct FirstRequest {
    pub tokens: u64,
    pub lean: bool,
}

#[must_use]
pub fn supports(command: &str) -> bool {
    LEAN_HARNESSES.contains(&command)
}

/// Codex `thread/start` overrides for the lean launch.
#[must_use]
pub fn codex_overrides() -> Value {
    json!({
        "mcp_servers": {},
        "features.plugins": false,
        "features.apps": false,
        "features.browser_use": false,
        "features.in_app_browser": false,
        "features.computer_use": false,
        "features.image_generation": false,
        "features.goals": false,
    })
}

/// Claude Code flags for the lean launch. CLAUDE.md and sign-in stay as they are.
pub const CLAUDE_FLAGS: [&str; 2] = ["--strict-mcp-config", "--disable-slash-commands"];

impl Store {
    /// Whether a harness runs with P3 Code's lean launch. Defaults to the harness's own.
    /// # Errors
    /// Returns storage errors.
    pub fn harness_lean(&self, command: &str) -> Result<bool> {
        Self::lean_in(&self.db()?, command)
    }

    pub(crate) fn lean_in(db: &rusqlite::Connection, command: &str) -> Result<bool> {
        if !supports(command) {
            return Ok(false);
        }
        Ok(db
            .query_row(
                "SELECT lean FROM harness_modes WHERE command=?",
                [command],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(false))
    }

    /// Choose between a harness's own default and P3 Code's lean launch.
    /// # Errors
    /// Rejects harnesses without a lean launch.
    pub fn set_harness_lean(&self, command: &str, lean: bool) -> Result<()> {
        check(supports(command), "This harness has no P3 Code launch")?;
        self.write(|db| {
            db.execute(
                "INSERT INTO harness_modes(command,lean) VALUES(?,?)
                 ON CONFLICT(command) DO UPDATE SET lean=excluded.lean",
                params![command, lean],
            )?;
            Ok(())
        })
    }

    /// Every lean choice, for settings and the reply caption.
    /// # Errors
    /// Returns storage errors.
    pub fn harness_modes(&self) -> Result<BTreeMap<String, bool>> {
        let db = self.db()?;
        let mut modes = BTreeMap::new();
        for command in LEAN_HARNESSES {
            modes.insert(command.to_owned(), Self::lean_in(&db, command)?);
        }
        Ok(modes)
    }

    pub(crate) fn save_first_request(
        db: &rusqlite::Connection,
        message: i64,
        first: FirstRequest,
    ) -> Result<()> {
        let tokens = i64::try_from(first.tokens.min(100_000_000)).unwrap_or(100_000_000);
        db.execute(
            "INSERT OR REPLACE INTO reply_context(message,tokens,lean) VALUES(?,?,?)",
            params![message, tokens, first.lean],
        )?;
        Ok(())
    }

    /// First-request sizes of a thread's replies, keyed by reply message.
    /// # Errors
    /// Returns storage errors.
    pub fn first_requests(&self, thread: i64) -> Result<BTreeMap<i64, FirstRequest>> {
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT c.message,c.tokens,c.lean FROM reply_context c
             JOIN messages m ON m.id=c.message WHERE m.thread=? ORDER BY c.message DESC LIMIT 4096",
        )?;
        let rows = stmt.query_map([thread], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, bool>(2)?,
            ))
        })?;
        let mut found = BTreeMap::new();
        for row in rows {
            let (message, tokens, lean) = row?;
            let tokens = u64::try_from(tokens).unwrap_or_default();
            found.insert(message, FirstRequest { tokens, lean });
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_default_to_the_harness_and_persist_per_harness() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().join("app"))?;
        assert!(!store.harness_lean("codex")?);
        store.set_harness_lean("codex", true)?;
        assert!(store.harness_lean("codex")?);
        assert!(!store.harness_lean("claude")?);
        assert!(store.set_harness_lean("opencode", true).is_err());
        assert_eq!(store.harness_modes()?.get("codex"), Some(&true));
        Ok(())
    }
}
