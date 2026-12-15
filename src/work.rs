mod tool;
use crate::{Result, Store, check};
use rusqlite::{Connection, OptionalExtension, params};
use tool::{Entry, Registry, millis};
pub use tool::{Tool, ToolState};

#[derive(Clone, Debug)]
pub struct Work {
    pub turn: String,
    pub elapsed_ms: u32,
    pub tools: u32,
    pub issues: u32,
}

pub fn start(db: &Connection, thread: i64, prompt: i64) -> Result<String> {
    let turn = db.query_row(
        "INSERT OR REPLACE INTO live_turns(thread) VALUES(?) RETURNING turn",
        [thread],
        |r| r.get(0),
    )?;
    db.execute(
        "INSERT INTO reply_turns(turn,thread,prompt) VALUES(?,?,?)",
        params![turn, thread, prompt],
    )?;
    Ok(turn)
}

pub struct Log {
    started: std::time::Instant,
    tools: std::collections::VecDeque<Entry>,
    total: u32,
    ids: Registry,
    failures: u32,
    running: u32,
}

impl Log {
    pub fn new() -> Self {
        Self {
            started: std::time::Instant::now(),
            tools: std::collections::VecDeque::new(),
            total: 0,
            ids: Registry::default(),
            failures: 0,
            running: 0,
        }
    }

    pub fn failed(&self) -> bool {
        self.failures > 0
    }

    pub fn record(&mut self, next: &Tool) -> Option<&Tool> {
        let fresh = self.total.checked_add(1)?;
        let number = self.ids.number(next, fresh)?;
        if next.state.problem() {
            self.failures = self.failures.saturating_add(1);
        }
        if number != fresh {
            self.running = self.running.saturating_sub(1);
            let offset = number.checked_sub(self.tools.front()?.tool.number)?;
            return self
                .tools
                .get_mut(usize::try_from(offset).ok()?)?
                .finish(next);
        }
        if next.state == ToolState::Running {
            self.running = self.running.saturating_add(1);
        }
        self.total = number;
        if self.tools.len() >= 1024 {
            self.tools.pop_front();
        }
        let mut tool = next.clone();
        tool.number = number;
        self.tools.push_back(Entry {
            tool,
            started: std::time::Instant::now(),
        });
        Some(&self.tools.back()?.tool)
    }

    fn save_tools(&self, db: &Connection, thread: i64, turn: &str) -> Result<()> {
        let mut insert = db.prepare_cached(
            "INSERT INTO activity(thread,source,kind,status,title,updated)
             VALUES(?,?,'tool_call',?,?,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
        )?;
        let mut details = db.prepare_cached(
            "INSERT INTO tool_details(activity,detail,elapsed_ms,number) VALUES(?,?,?,?)",
        )?;
        for entry in self.tools.iter().take(1024) {
            let tool = &entry.tool;
            let index = tool.number.saturating_sub(1);
            insert.execute(params![
                thread,
                format!("local:{turn}:{index}"),
                tool.state.stored(),
                tool.name
            ])?;
            let elapsed = if tool.state == ToolState::Running {
                Some(millis(entry.started.elapsed()))
            } else {
                tool.elapsed_ms
            };
            details.execute(params![
                db.last_insert_rowid(),
                tool.detail,
                elapsed,
                tool.number
            ])?;
        }
        Ok(())
    }

    pub fn save(&self, db: &Connection, thread: i64, turn: &str, message: i64) -> Result<()> {
        let elapsed = millis(self.started.elapsed());
        let changed = db.execute(
            "UPDATE reply_turns SET reply=?,elapsed_ms=?,tools=?
             WHERE turn=? AND thread=? AND reply IS NULL",
            params![message, elapsed, self.total, turn, thread],
        )?;
        check(
            changed == 1,
            "The running turn changed before saving its reply",
        )?;
        let issues = self.failures.saturating_add(self.running);
        if issues > 0 {
            db.execute(
                "INSERT INTO turn_issues(turn,problems) VALUES(?,?)",
                params![turn, issues],
            )?;
        }
        self.save_tools(db, thread, turn)
    }
}

impl Store {
    /// Resolve only the successful answer from the original turn, including after an edit.
    /// # Errors
    /// Returns database errors.
    pub fn reply_for_turn(&self, thread: i64, turn: &str) -> Result<Option<i64>> {
        Ok(self
            .db()?
            .query_row(
                "SELECT m.id FROM reply_turns r JOIN messages m ON r.reply=m.id
             WHERE r.turn=? AND r.thread=? AND m.thread=r.thread AND m.role='assistant'",
                params![turn, thread],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Read bounded activity for a reply without raw commands, arguments or output.
    /// # Errors
    /// Returns database errors or an invalid turn reference.
    pub fn reply_tools(&self, thread: i64, turn: &str) -> Result<Vec<Tool>> {
        check(valid_turn(turn), "Invalid activity reference")?;
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT substr(a.title,1,256),a.status,d.detail,d.elapsed_ms,coalesce(d.number,0)
             FROM activity a LEFT JOIN tool_details d ON d.activity=a.id
             WHERE a.thread=? AND a.source GLOB ? AND a.kind='tool_call' ORDER BY a.id DESC LIMIT 64",
        )?;
        let mut rows = stmt
            .query_map(params![thread, format!("local:{turn}:*")], |r| {
                let state = ToolState::from_storage(&r.get::<_, String>(1)?);
                let mut tool = Tool::new(&r.get::<_, String>(0)?, state);
                tool = tool.describe(
                    r.get::<_, Option<String>>(2)?
                        .as_deref()
                        .unwrap_or_default(),
                );
                tool.elapsed_ms = r.get(3)?;
                tool.number = r.get(4)?;
                Ok(tool)
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.reverse();
        Ok(rows)
    }
}

pub fn valid_turn(turn: &str) -> bool {
    turn.len() == 32 && turn.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_the_newest_calls_and_the_total_when_a_turn_exceeds_the_limit() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let thread = store.thread(1, "Codex", None)?;
        let mut log = Log::new();
        for n in 0..=1024 {
            let state = if n == 1024 {
                ToolState::Failed
            } else {
                ToolState::Completed
            };
            log.record(&Tool::new(&format!("step-{n}"), state));
        }
        let turn = "0123456789abcdef0123456789abcdef";
        let reply = store.write(|db| {
            db.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?,'user','go')",
                [thread],
            )?;
            db.execute(
                "INSERT INTO reply_turns(turn,thread,prompt) VALUES(?,?,?)",
                params![turn, thread, db.last_insert_rowid()],
            )?;
            db.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?,'assistant','done')",
                [thread],
            )?;
            let id = db.last_insert_rowid();
            log.save(db, thread, turn, id)?;
            Ok(id)
        })?;
        assert!(log.failed());
        let (history, _) = store.desktop_page(thread, None)?;
        assert_eq!(
            history
                .last()
                .and_then(|m| m.work.as_ref())
                .map(|w| (w.tools, w.issues)),
            Some((1025, 1))
        );
        let tools = store.reply_tools(thread, turn)?;
        assert_eq!(tools.len(), 64);
        assert!(tools.first().is_some_and(|t| t.name == "step-961"));
        assert!(
            tools
                .last()
                .is_some_and(|t| t.state == ToolState::Failed && t.name == "step-1024")
        );
        assert!(store.reply_tools(thread, "*").is_err());
        assert!(store.reply_tools(2, turn)?.is_empty());
        assert_eq!(store.reply_for_turn(thread, turn)?, Some(reply));
        assert_eq!(store.reply_for_turn(2, turn)?, None);
        Ok(())
    }

    #[test]
    fn match_late_native_completions_and_pair_unnumbered_calls_in_start_order() {
        let mut log = Log::new();
        let active = Tool::new("Shell", ToolState::Running).identify("first");
        assert_eq!(log.record(&active).map(|t| t.number), Some(1));
        for _ in 0..1024 {
            log.record(&Tool::new("read", ToolState::Completed));
        }
        let late = Tool::new("Shell", ToolState::Failed).identify("first");
        log.record(&late);
        log.record(&late);
        assert_eq!((log.total, log.failures, log.running), (1025, 1, 0));
        let running = Tool::new("read", ToolState::Running);
        log.record(&running);
        log.record(&running);
        let done = Tool::new("read", ToolState::Completed);
        assert_eq!(log.record(&done).map(|t| t.number), Some(1026));
        assert_eq!(log.record(&done).map(|t| t.number), Some(1027));
        assert_eq!((log.total, log.running), (1027, 0));
    }

    #[test]
    fn preexisting_tools_open_without_fabricated_timing() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let thread = store.thread(1, "Codex", None)?;
        let turn = "ff".repeat(16);
        store
            .writer()?
            .execute_batch("DROP TABLE tool_details; DROP TABLE turn_issues;")?;
        store.writer()?.execute(
            "INSERT INTO activity(thread,source,kind,status,title,updated)
            VALUES(?,?,'tool_call','failed','read','')",
            params![thread, format!("local:{turn}:0")],
        )?;
        let upgraded = Store::at(dir.path())?;
        let calls = upgraded.reply_tools(thread, &turn)?;
        assert!(
            matches!(calls.as_slice(),[t] if t.state==ToolState::Failed && t.detail.is_empty() && t.elapsed_ms.is_none())
        );
        Ok(())
    }
}
