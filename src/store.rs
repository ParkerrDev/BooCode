use crate::{Error, Message, Project, Result, Snapshot, Thread, check};
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, TransactionBehavior, params};
use std::{
    env, fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct Store(PathBuf);

#[derive(Clone, Copy)]
enum History<'a> {
    Full,
    Desktop,
    Terminal,
    Mobile,
    Search(&'a str),
}

/// Validate input before dispatch.
/// # Errors
/// Rejects empty, oversized and NUL-containing text.
pub fn validate(body: &str) -> Result<()> {
    check(
        !body.trim().is_empty() && body.len() <= crate::MAX_PROMPT_BYTES && !body.contains('\0'),
        "Enter between 1 and 131072 bytes of text without NUL characters",
    )
}

fn root(path: &str) -> Result<String> {
    let p = Path::new(path).canonicalize()?;
    check(p.is_dir(), "Choose a directory")?;
    p.into_os_string()
        .into_string()
        .map_err(|_| Error::Invalid("Folder name needs UTF-8".into()))
}

impl Store {
    /// Open the user's workspace.
    /// # Errors
    /// Returns filesystem, configuration or database errors.
    pub fn open() -> Result<Self> {
        let path = env::var_os("PBRAINCODE_HOME")
            .or_else(|| env::var_os("OMARCHYCODE_HOME"))
            .map(PathBuf::from)
            .or_else(|| {
                env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/omarchycode"))
            })
            .ok_or_else(|| Error::Invalid("Set HOME or OMARCHYCODE_HOME".into()))?;
        Self::at(path)
    }
    /// Open a workspace directory and initialize it on first use.
    /// # Errors
    /// Returns an error for inaccessible directories or incompatible databases.
    pub fn at(path: impl AsRef<Path>) -> Result<Self> {
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(path.as_ref())?;
        let s = Self(path.as_ref().canonicalize()?);
        let mut db = s.db()?;
        db.execute_batch(include_str!("schema.sql"))?;
        if db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))? < 2 {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute_batch(include_str!("catalog.sql"))?;
            tx.commit()?;
        }
        if !db.query_row("SELECT EXISTS(SELECT 1 FROM projects)", [], |r| {
            r.get::<_, bool>(0)
        })? {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            s.initialize_project(&tx)?;
            tx.commit()?;
        }
        s.recover(&db)?;
        crate::incidents::recover(&s);
        Ok(s)
    }
    fn initialize_project(&self, db: &Connection) -> Result<()> {
        let mut cwd = env::current_dir()?;
        if cwd.parent().is_none() || env::var_os("HOME").as_deref() == Some(cwd.as_os_str()) {
            cwd = self.directory().join("Projects");
            fs::create_dir_all(&cwd)?;
            cwd = cwd.canonicalize()?;
        }
        let name = cwd
            .file_name()
            .and_then(|v| v.to_str())
            .unwrap_or("Workspace");
        let path = cwd
            .to_str()
            .ok_or_else(|| Error::Invalid("Folder name needs UTF-8".into()))?;
        let inserted = db.execute(
            "INSERT INTO projects(id,name,roots) SELECT 1,?1,?2
             WHERE NOT EXISTS(SELECT 1 FROM projects)",
            params![name, serde_json::to_string(&[path])?],
        )?;
        if inserted == 1 {
            crate::folder::verify_root(db, 1, path)?;
        }
        Ok(())
    }
    #[must_use]
    pub fn directory(&self) -> &Path {
        &self.0
    }
    pub(crate) fn db(&self) -> Result<Connection> {
        let db = Connection::open(self.0.join("state.db"))?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.create_scalar_function(
            "reusable",
            1,
            FunctionFlags::SQLITE_UTF8
                | FunctionFlags::SQLITE_DETERMINISTIC
                | FunctionFlags::SQLITE_INNOCUOUS,
            |ctx| Ok(ctx.get_raw(0).as_str().is_ok_and(|s| validate(s).is_ok())),
        )?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(db)
    }
    pub(crate) fn write<T>(&self, op: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let out = op(&tx)?;
        tx.commit()?;
        Ok(out)
    }
    /// Add a project using existing local directories.
    /// # Errors
    /// Rejects empty, duplicate or inaccessible roots.
    pub fn project(&self, name: &str, roots: &[String]) -> Result<i64> {
        check(
            !name.trim().is_empty() && name.len() <= 128 && (1..=32).contains(&roots.len()),
            "Choose a name and 1 to 32 folders",
        )?;
        let mut paths = vec![];
        for path in roots {
            let path = root(path)?;
            check(
                !paths.contains(&path),
                "Folder is already part of this project",
            )?;
            paths.push(path);
        }
        self.write(|db| {
            db.execute(
                "INSERT INTO projects(name,roots) VALUES(?,?)",
                params![name.trim(), serde_json::to_string(&paths)?],
            )?;
            let project = db.last_insert_rowid();
            for path in &paths {
                crate::folder::verify_root(db, project, path)?;
            }
            Ok(project)
        })
    }
    pub(crate) fn roots(db: &Connection, id: i64) -> Result<Vec<String>> {
        let raw: String = db.query_row("SELECT roots FROM projects WHERE id=?", [id], |row| {
            row.get(0)
        })?;
        Ok(serde_json::from_str(&raw)?)
    }
    /// Attach a directory to a project.
    /// # Errors
    /// Rejects missing, duplicate or excessive roots.
    pub fn add_root(&self, project: i64, path: &str) -> Result<()> {
        let path = root(path)?;
        self.write(|db| {
            let mut paths = Self::roots(db, project)?;
            check(
                paths.len() < 32 && !paths.contains(&path),
                "Duplicate folder or project already has 32 folders",
            )?;
            crate::folder::verify_root(db, project, &path)?;
            paths.push(path);
            db.execute(
                "UPDATE projects SET roots=? WHERE id=?",
                params![serde_json::to_string(&paths)?, project],
            )?;
            Ok(())
        })
    }
    /// Start a conversation, optionally delegating within an existing project.
    /// # Errors
    /// Requires a configured profile and matching project.
    pub fn thread(&self, project: i64, provider: &str, parent: Option<i64>) -> Result<i64> {
        self.thread_with_model(project, provider, parent, None)
    }
    /// Start a conversation with an optional provider-specific model.
    /// # Errors
    /// Invalid IDs or provider arguments leave no empty thread behind.
    pub fn thread_with_model(
        &self,
        project: i64,
        provider: &str,
        parent: Option<i64>,
        model: Option<&str>,
    ) -> Result<i64> {
        let mut profile = self.profile(provider)?;
        if let Some(value) = model {
            profile.apply_model(value)?;
        }
        self.write(|db| {
            let id = Self::create_thread(db, project, provider, parent)?;
            if model.is_some() {
                crate::model::write_model(db, id, model)?;
            }
            Ok(id)
        })
    }
    pub(crate) fn create_thread(
        db: &Connection,
        project: i64,
        provider: &str,
        parent: Option<i64>,
    ) -> Result<i64> {
        let count=db.execute("INSERT INTO threads(project,provider,parent)
                SELECT ?1,?2,?3 WHERE ?3 IS NULL OR EXISTS(SELECT 1 FROM threads WHERE id=?3 AND project=?1)",params![project,provider,parent])?;
        check(count == 1, "Parent must belong to this project")?;
        let id = db.last_insert_rowid();
        Ok(id)
    }
    /// Look up one conversation independently of sidebar pagination.
    /// # Errors
    /// Reports an unknown thread or a storage error.
    pub fn thread_by_id(&self, id: i64) -> Result<Thread> {
        Ok(self.db()?.query_row(
            "SELECT id,project,parent,title,provider,status,
               (SELECT model FROM thread_models WHERE thread=threads.id),
               (SELECT path FROM thread_folders WHERE thread=threads.id) FROM threads WHERE id=?",
            [id],
            thread_row,
        )?)
    }
    /// Read the project and thread index and most recent reusable prompts.
    /// # Errors
    /// Returns storage and profile configuration errors.
    pub fn snapshot(&self) -> Result<Snapshot> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let mut projects = vec![];
        let mut stmt = tx.prepare("SELECT id,name,roots FROM projects ORDER BY id LIMIT 2048")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            projects.push(Project {
                id: row.get(0)?,
                name: row.get(1)?,
                roots: serde_json::from_str(&row.get::<_, String>(2)?)?,
            });
        }
        let threads = tx
            .prepare(
                "SELECT id,project,parent,title,provider,status,
               (SELECT model FROM thread_models WHERE thread=threads.id),
               (SELECT path FROM thread_folders WHERE thread=threads.id) FROM threads
             WHERE id IN (SELECT id FROM threads ORDER BY id DESC LIMIT 4096)
             OR id IN (SELECT thread FROM panes) ORDER BY id DESC",
            )?
            .query_map([], thread_row)?
            .collect::<rusqlite::Result<_>>()?;
        let prompts = search(&tx, "", 100)?;
        Ok(Snapshot {
            projects,
            threads,
            providers: self.providers()?,
            prompts,
        })
    }
    /// Search recent threads across titles, providers, projects and saved messages.
    /// # Errors
    /// Returns storage errors or an invalid query length.
    pub fn find_threads(&self, query: &str) -> Result<Vec<i64>> {
        check(query.len() <= 512, "Shorten the search to 512 bytes")?;
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT t.id FROM (SELECT * FROM threads ORDER BY id DESC LIMIT 4096) AS t
            JOIN projects AS p ON t.project=p.id
            WHERE instr(lower(p.name),lower(?1)) OR instr(lower(t.title),lower(?1))
               OR instr(lower(t.provider),lower(?1)) OR EXISTS(
                   SELECT 1 FROM messages AS m WHERE m.thread=t.id
                   AND m.role != 'error' AND instr(lower(m.body),lower(?1)))
            ORDER BY t.id DESC LIMIT 500",
        )?;
        Ok(stmt
            .query_map([query], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }
    /// Find catalog entries by substring, newest first.
    /// # Errors
    /// Returns database errors.
    pub fn prompts(&self, query: &str) -> Result<Vec<String>> {
        search(&self.db()?, query, 500)
    }
    /// Search all submissions and return a bounded page for a phone.
    /// # Errors
    /// Reports storage errors.
    pub fn recent_prompts(&self, query: &str) -> Result<Vec<String>> {
        search(&self.db()?, query, 100)
    }
    /// Return a page of catalog changes in ascending cursor order.
    /// # Errors
    /// Rejects invalid cursors, page sizes and storage failures.
    pub fn prompts_after(&self, after: i64, limit: usize) -> Result<Vec<(i64, String)>> {
        check(
            after >= 0 && (1..=500).contains(&limit),
            "Invalid catalog page",
        )?;
        let db = self.db()?;
        let limit = i64::try_from(limit).map_err(|_| Error::Invalid("Invalid page size".into()))?;
        let mut stmt = db.prepare(
            "SELECT id,body FROM prompts WHERE id>? AND reusable(body) ORDER BY id LIMIT ?",
        )?;
        Ok(stmt
            .query_map(params![after, limit], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }
    /// Read a conversation in order.
    /// # Errors
    /// Returns database errors.
    pub fn messages(&self, thread: i64) -> Result<Vec<Message>> {
        self.messages_before(thread, None)
    }
    /// Read a page of up to 4096 messages and 32 MiB ending before a message.
    /// Pass the oldest returned ID to read the preceding page.
    /// # Errors
    /// Reports storage errors or an oversized individual record.
    pub fn messages_before(&self, thread: i64, before: Option<i64>) -> Result<Vec<Message>> {
        Self::transcript(&self.db()?, thread, before, History::Full).map(|(rows, _)| rows)
    }
    /// Return a consistent view of the turn and the conversation it belongs to.
    /// # Errors
    /// Rejects missing threads and inaccessible history.
    pub fn conversation(&self, thread: i64) -> Result<(crate::Turn, Vec<Message>)> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let turn = Self::inspect_in(&tx, thread)?;
        let (messages, _) = Self::transcript(&tx, thread, None, History::Full)?;
        tx.commit()?;
        Ok((turn, messages))
    }
    /// Read a mobile page with its current turn and exclusive cursor for older messages.
    /// # Errors
    /// Rejects a cursor from another thread or an oversized individual record.
    pub fn conversation_page(
        &self,
        thread: i64,
        before: Option<i64>,
    ) -> Result<(crate::Turn, Vec<Message>, Option<i64>)> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let turn = Self::inspect_in(&tx, thread)?;
        if let Some(id) = before {
            let found = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM messages WHERE thread=? AND id=?)",
                params![thread, id],
                |row| row.get(0),
            )?;
            check(found, "Invalid conversation cursor")?;
        }
        let (messages, older) = Self::transcript(&tx, thread, before, History::Mobile)?;
        tx.commit()?;
        Ok((turn, messages, older))
    }

    /// Read one desktop window and its exclusive cursor for the preceding window.
    /// # Errors
    /// Returns storage errors or an oversized individual record.
    pub fn desktop_page(
        &self,
        thread: i64,
        before: Option<i64>,
    ) -> Result<(Vec<Message>, Option<i64>)> {
        Self::transcript(&self.db()?, thread, before, History::Desktop)
    }

    /// Read a terminal page bounded by the size of one maximum provider reply.
    /// # Errors
    /// Reports storage errors and oversized individual records.
    pub fn terminal_page(
        &self,
        thread: i64,
        before: Option<i64>,
    ) -> Result<(Vec<Message>, Option<i64>)> {
        Self::transcript(&self.db()?, thread, before, History::Terminal)
    }

    /// Return matching messages and a cursor only when another match exists.
    /// # Errors
    /// Reports storage errors or an oversized individual record.
    pub fn search_message_page(
        &self,
        thread: i64,
        query: &str,
        before: Option<i64>,
    ) -> Result<(Vec<Message>, Option<i64>)> {
        Self::transcript(&self.db()?, thread, before, History::Search(query))
    }
    fn transcript(
        db: &Connection,
        thread: i64,
        before: Option<i64>,
        history: History<'_>,
    ) -> Result<(Vec<Message>, Option<i64>)> {
        let (query, limit, max_bytes) = match history {
            History::Full => (None, 4096u16, 32 * 1024 * 1024),
            History::Terminal => (None, 128, crate::MAX_REPLY_BYTES),
            History::Desktop => (None, 128, 32 * 1024 * 1024),
            History::Search(value) => (Some(value), 250, 32 * 1024 * 1024),
            // Even six-byte JSON escapes must fit inside the phone's 16 MiB response cap.
            History::Mobile => (None, 40, 2560 * 1024),
        };
        let mut stmt = db.prepare(
            "SELECT m.id,m.role,m.body,EXISTS(SELECT 1 FROM revisions WHERE message=m.id),
                    coalesce((SELECT version FROM message_versions WHERE message=m.id),0)
             FROM messages m JOIN threads t ON t.id=m.thread
             WHERE m.thread=?1 AND m.id<?2 AND (?3 IS NULL OR
                (m.role!='error' AND (length(?3)=0 OR instr(lower(m.body),lower(?3))>0
                 OR instr(lower(CASE m.role WHEN 'user' THEN 'You' ELSE t.provider END),lower(?3))>0)))
             ORDER BY m.id DESC LIMIT (?4 + 1)"
        )?;
        let mut messages = vec![];
        let mut size = 0usize;
        let mut rows = stmt.query(params![thread, before.unwrap_or(i64::MAX), query, limit])?;
        let mut more = false;
        while let Some(r) = rows.next()? {
            if messages.len() == usize::from(limit) {
                more = true;
                break;
            }
            let body: String = r.get(2)?;
            size = size.saturating_add(body.len());
            if size > max_bytes {
                check(
                    !messages.is_empty(),
                    "Single message exceeds the page limit",
                )?;
                more = true;
                break;
            }
            messages.push(Message {
                id: r.get(0)?,
                role: r.get(1)?,
                body,
                edited: r.get(3)?,
                version: r.get(4)?,
            });
        }
        let older = messages.last().filter(|_| more).map(|m| m.id);
        messages.reverse();
        Ok((messages, older))
    }
    /// Replace text while retaining the prior revision for undo.
    /// # Errors
    /// Refuses invalid text and edits during execution.
    pub fn edit(&self, message: i64, body: &str) -> Result<()> {
        self.revise(message, Some(body), None)
    }
    /// Restore one earlier revision.
    /// # Errors
    /// Refuses a missing revision or a busy thread.
    pub fn undo(&self, message: i64) -> Result<()> {
        self.revise(message, None, None)
    }
    /// Edit or undo only if the message version still matches the editor.
    /// # Errors
    /// A later edit on a different client or a running agent prevents changes.
    pub fn revise_if_unchanged(
        &self,
        message: i64,
        version: i64,
        body: Option<&str>,
    ) -> Result<()> {
        self.revise(message, body, Some(version))
    }
    /// Read earlier revisions from newest to oldest.
    /// # Errors
    /// Reports storage errors.
    pub fn revisions(&self, message: i64) -> Result<Vec<String>> {
        let db = self.db()?;
        let mut stmt =
            db.prepare("SELECT body FROM revisions WHERE message=? ORDER BY id DESC LIMIT 100")?;
        Ok(stmt
            .query_map([message], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }
    /// Inspect one prior text, starting at depth one for the next undo.
    /// # Errors
    /// Fails if the visible version changed or the requested text is absent.
    pub fn revision(&self, message: i64, version: i64, depth: u32) -> Result<crate::Revision> {
        use rusqlite::OptionalExtension;
        let offset = depth
            .checked_sub(1)
            .ok_or_else(|| Error::Invalid("No earlier revision".into()))?;
        self.db()?
            .query_row(
                "SELECT r.body,(SELECT count(*) FROM revisions WHERE message=?1)
             FROM revisions r JOIN message_versions v ON v.message=r.message
             WHERE r.message=?1 AND v.version=?2 ORDER BY r.id DESC LIMIT 1 OFFSET ?3",
                params![message, version, offset],
                |row| {
                    Ok(crate::Revision {
                        body: row.get(0)?,
                        depth,
                        total: row.get(1)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| Error::Invalid("Revision unavailable. Reopen the message".into()))
    }
    fn revise(&self, id: i64, new: Option<&str>, expected: Option<i64>) -> Result<()> {
        self.write(|db| {
            let (thread, role, old, status, version): (i64, String, String, String,i64) = db.query_row(
                "SELECT thread,role,body,status,
                 coalesce((SELECT version FROM message_versions WHERE message=messages.id),0) FROM messages
                 JOIN threads ON threads.id=thread WHERE messages.id=?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?,r.get(4)?)),
            )?;
            check(
                status != "running",
                "Stop the agent before editing this conversation",
            )?;
            check(
                expected.is_none_or(|v| v == version),
                "Message changed on another client. Reopen it before saving",
            )?;
            let body =
                if let Some(text) = new {
                    if role == "assistant" {
                        check(
                            !text.trim().is_empty() && text.len() <= crate::MAX_REPLY_BYTES && !text.contains('\0'),
                            "Enter a reply up to 2 MiB without NUL characters",
                        )?;
                    } else {
                        validate(text)?;
                    }
                    check(text != old, "Message is unchanged")?;
                    db.execute(
                        "INSERT INTO revisions(message,body) VALUES(?,?)",
                        params![id, old],
                    )?;
                    text.to_owned()
                } else {
                    db.query_row(
                    "DELETE FROM revisions WHERE id=(SELECT max(id) FROM revisions WHERE message=?)
                     RETURNING body", [id], |r|r.get(0)
                )?
                };
            db.execute("UPDATE messages SET body=? WHERE id=?", params![body, id])?;
            if role == "user" {
                Self::title(db, thread, id, &body)?;
            }
            Ok(())
        })
    }
    pub(crate) fn title(db: &Connection, thread: i64, id: i64, text: &str) -> Result<()> {
        let title: String = text
            .trim()
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(72)
            .collect();
        db.execute("UPDATE threads SET title=?1 WHERE id=?2 AND ?3=(SELECT min(id) FROM messages WHERE thread=?2 AND role='user')",params![title,thread,id])?;
        Ok(())
    }
}
fn thread_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Thread> {
    Ok(Thread {
        id: r.get(0)?,
        project: r.get(1)?,
        parent: r.get(2)?,
        title: r.get(3)?,
        provider: r.get(4)?,
        status: r.get(5)?,
        model: r.get(6)?,
        folder: r.get(7)?,
    })
}

fn search(db: &Connection, query: &str, limit: i64) -> Result<Vec<String>> {
    let mut stmt = db.prepare(
        "SELECT body FROM prompts WHERE instr(lower(body),lower(?))>0 AND reusable(body) ORDER BY id DESC LIMIT ?",
    )?;
    Ok(stmt
        .query_map(params![query, limit], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub provider: Option<String>,
    pub theme: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            provider: None,
            theme: "system".into(),
        }
    }
}
impl Store {
    /// Read presentation preferences without exposing local execution settings.
    /// # Errors
    /// Returns storage and serialization errors.
    pub fn settings(&self) -> Result<Settings> {
        Self::read_settings(&self.db()?)
    }
    fn read_settings(db: &Connection) -> Result<Settings> {
        use rusqlite::OptionalExtension;
        let raw: Option<String> = db
            .query_row("SELECT body FROM settings WHERE id=1", [], |r| r.get(0))
            .optional()?;
        Ok(raw
            .map(|v| serde_json::from_str(&v))
            .transpose()?
            .unwrap_or_default())
    }
    /// Change theme and preferred provider.
    /// # Errors
    /// Rejects unsupported themes and providers.
    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        self.write(|db| self.write_settings(db, settings))
    }
    /// Only apply a merge if the local preferences still match its inputs.
    /// # Errors
    /// Rejects invalid settings and reports storage or configuration failures.
    pub fn compare_exchange_settings(&self, expected: &Settings, next: &Settings) -> Result<bool> {
        self.write(|db| {
            if Self::read_settings(db)? != *expected {
                return Ok(false);
            }
            self.write_settings(db, next)?;
            Ok(true)
        })
    }
    fn write_settings(&self, db: &Connection, settings: &Settings) -> Result<()> {
        check(
            matches!(
                settings.theme.as_str(),
                "system" | "black" | "dark" | "light"
            ),
            "Unknown theme",
        )?;
        if let Some(name) = &settings.provider {
            self.profile(name)?;
        }
        db.execute(
            "INSERT OR REPLACE INTO settings VALUES(1,?)",
            [serde_json::to_string(settings)?],
        )?;
        Ok(())
    }
    /// Add catalog text in newest-first order without reordering existing prompts.
    /// # Errors
    /// Rejects invalid batches atomically.
    pub fn import_prompts(&self, prompts: &[String]) -> Result<usize> {
        check(prompts.len() <= 500, "Import up to 500 prompts at once")?;
        self.write(|db| {
            let mut count = 0usize;
            for body in prompts.iter().rev() {
                validate(body)?;
                count = count.saturating_add(
                    db.execute("INSERT OR IGNORE INTO prompts(body) VALUES(?)", [body])?,
                );
            }
            Ok(count)
        })
    }
}

impl Store {
    /// Read the last visible pane order for this local workspace.
    /// # Errors
    /// Returns storage errors.
    pub fn layout(&self) -> Result<Vec<i64>> {
        let db = self.db()?;
        let mut stmt = db.prepare("SELECT thread FROM panes ORDER BY position")?;
        Ok(stmt
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Replace the pane order as one operation.
    /// # Errors
    /// Unknown, repeated or excessive thread IDs leave the old layout intact.
    pub fn save_layout(&self, ids: &[i64]) -> Result<()> {
        check(ids.len() <= 4, "Choose at most four panes")?;
        self.write(|db| {
            db.execute("DELETE FROM panes", [])?;
            for (index, id) in (0i64..4).zip(ids) {
                db.execute(
                    "INSERT INTO panes(position,thread) VALUES(?,?)",
                    params![index, id],
                )?;
            }
            Ok(())
        })
    }
}
