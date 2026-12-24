use crate::{Error, Message, Project, Result, Snapshot, Thread, check};
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use std::{
    env, fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

mod declarations;
pub(crate) use declarations::current as check_writable_schema;
pub use declarations::{check_import_schema, inspect_import_schema, workspace_table_sql};

const SCHEMA_VERSION: i64 = 4;

/// Check a workspace on the supplied connection without migrating or writing to it.
///
/// # Errors
/// Returns [`Error::Incompatible`] for unsupported versions, or the SQLite error
/// if the workspace version cannot be read.
pub fn schema_version(db: &Connection) -> Result<i64> {
    let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if (0..=SCHEMA_VERSION).contains(&version) {
        Ok(version)
    } else {
        Err(Error::Incompatible)
    }
}

fn ready(db: &mut Connection) -> Result<bool> {
    // A healthy WAL workspace needs no writer slot. Even if another writer
    // is active we can report an incompatible committed schema immediately.
    let tx = db.transaction()?;
    let version = schema_version(&tx)?;
    let complete = declarations::inspect(&tx, version)?;
    if version != SCHEMA_VERSION || !complete {
        return Ok(false);
    }
    let wal = tx.pragma_query_value(None, "journal_mode", |row| {
        Ok(row.get_ref(0)?.as_str().is_ok_and(|mode| mode == "wal"))
    })?;
    Ok(wal
        && tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM projects)
            AND NOT EXISTS(SELECT 1 FROM draft_undo WHERE expires<=unixepoch())
            AND NOT EXISTS(SELECT 1 FROM threads WHERE status='running')",
            [],
            |r| r.get::<_, bool>(0),
        )?)
}

fn initialize_schema(tx: &Connection) -> Result<()> {
    // Inspect under the same writer lock as migration and startup recovery.
    let current = schema_version(tx)?;
    let complete = declarations::inspect(tx, current)?;
    if current == SCHEMA_VERSION && complete {
        return Ok(());
    }
    let schema = include_str!("schema.sql");
    // SQLite cannot extend an existing CHECK constraint in place.
    let previous = current < 4 && tx.table_exists(None, "name_formats")?;
    if previous {
        tx.execute_batch(
            "ALTER TABLE name_formats RENAME TO name_formats_v3;
             DROP INDEX IF EXISTS formats_by_folder;",
        )?;
    }
    tx.execute_batch(schema)?;
    if previous {
        tx.execute_batch(
            "INSERT INTO name_formats(revision,project,root,identity,action,parent,model,source,created)
             SELECT revision,project,root,identity,action,parent,model,source,created FROM name_formats_v3;
             DROP TABLE name_formats_v3;",
        )?;
    }
    if current < 3 || !complete {
        tx.execute_batch(include_str!("catalog.sql"))?;
    }
    if !complete {
        crate::threads::adopt_t3(tx)?;
    }
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    declarations::current(tx)
}

pub(crate) fn checked_write<T>(
    db: &Connection,
    op: impl FnOnce(&Connection) -> Result<T>,
) -> Result<T> {
    // A turn watcher reuses one connection. A nested transaction fails before
    // the callback runs. No write can occur between validation and commit.
    let tx = rusqlite::Transaction::new_unchecked(db, TransactionBehavior::Immediate)?;
    check_writable_schema(&tx)?;
    let out = op(&tx)?;
    tx.commit()?;
    Ok(out)
}

/// Long work in one write keeps everyone else out, so it stops for a moment
/// now and then: what is done so far is saved and others get their turn.
pub(crate) fn breathe(db: &Connection) -> Result<()> {
    // Longer than a waiting writer sleeps between two tries.
    const TURN: std::time::Duration = std::time::Duration::from_millis(120);
    db.execute_batch("COMMIT")?;
    std::thread::sleep(TURN);
    db.execute_batch("BEGIN IMMEDIATE")?;
    check_writable_schema(db)
}

#[derive(Clone, Debug)]
pub struct Store {
    path: PathBuf,
    pub(crate) decisions: std::sync::Arc<tokio::sync::Notify>,
}

pub struct PhonePage {
    pub rewind: Option<crate::RewindPoint>,
    pub turn: crate::Turn,
    pub messages: Vec<Message>,
    pub older: Option<i64>,
    pub delivery: Option<crate::DeliveryTarget>,
}

#[derive(Clone, Copy)]
enum History<'a> {
    Full,
    Desktop,
    Find,
    Terminal,
    Mobile,
    Search(&'a str),
}

impl<'a> History<'a> {
    fn limits(self) -> (Option<&'a str>, u16, usize) {
        match self {
            History::Full => (None, 4096u16, 32 * 1024 * 1024),
            History::Terminal => (None, 128, crate::MAX_REPLY_BYTES),
            History::Desktop | History::Find => (None, 128, 32 * 1024 * 1024),
            History::Search(value) => (Some(value), 250, 32 * 1024 * 1024),
            // Even six-byte JSON escapes must fit inside the phone's 16 MiB response cap.
            History::Mobile => (None, 40, 2560 * 1024),
        }
    }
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
    pub(crate) fn home() -> Option<PathBuf> {
        env::var_os("TASTO_HOME")
            .or_else(|| env::var_os("PBRAINCODE_HOME"))
            .or_else(|| env::var_os("OMARCHYCODE_HOME"))
            .map(PathBuf::from)
            .or_else(|| {
                env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/omarchycode"))
            })
    }

    /// Open the user's workspace.
    /// # Errors
    /// Returns filesystem, configuration or database errors.
    pub fn open() -> Result<Self> {
        let path = Self::home().ok_or_else(|| Error::Invalid("Set HOME or TASTO_HOME".into()))?;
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
        crate::setup::finish(path.as_ref())?;
        let s = Self {
            path: path.as_ref().canonicalize()?,
            decisions: std::sync::Arc::default(),
        };
        let mut db =
            s.connection(OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE)?;
        if !ready(&mut db)? {
            s.startup(&mut db)?;
        }
        crate::incidents::recover(&s);
        Ok(s)
    }
    fn startup(&self, db: &mut Connection) -> Result<()> {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        initialize_schema(&tx)?;
        if !tx.query_row("SELECT EXISTS(SELECT 1 FROM projects)", [], |r| {
            r.get::<_, bool>(0)
        })? {
            self.initialize_project(&tx)?;
        }
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM draft_undo WHERE expires<=unixepoch())",
            [],
            |r| r.get::<_, bool>(0),
        )? {
            tx.execute("DELETE FROM draft_undo WHERE expires<=unixepoch()", [])?;
        }
        self.recover(&tx)?;
        tx.commit()?;
        db.execute_batch("PRAGMA journal_mode=WAL;")?;
        Ok(())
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
        &self.path
    }
    pub(crate) fn db(&self) -> Result<Connection> {
        self.connection(OpenFlags::SQLITE_OPEN_READ_ONLY)
    }
    pub(crate) fn writer(&self) -> Result<Connection> {
        self.connection(OpenFlags::SQLITE_OPEN_READ_WRITE)
    }
    fn connection(&self, mode: OpenFlags) -> Result<Connection> {
        let db = Connection::open_with_flags(
            self.path.join("state.db"),
            mode | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.create_scalar_function(
            "reusable",
            1,
            FunctionFlags::SQLITE_UTF8
                | FunctionFlags::SQLITE_DETERMINISTIC
                | FunctionFlags::SQLITE_INNOCUOUS,
            |ctx| Ok(ctx.get_raw(0).as_str().is_ok_and(|s| validate(s).is_ok())),
        )?;
        db.create_scalar_function(
            "has_words",
            2,
            FunctionFlags::SQLITE_UTF8
                | FunctionFlags::SQLITE_DETERMINISTIC
                | FunctionFlags::SQLITE_INNOCUOUS,
            |ctx| Ok(has_words(ctx)),
        )?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(db)
    }
    pub(crate) fn write<T>(&self, op: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        checked_write(&self.writer()?, op)
    }
    pub(crate) fn change(&self, sql: &str, params: impl rusqlite::Params) -> Result<usize> {
        self.write(|db| Ok(db.execute(sql, params)?))
    }

    pub(crate) fn check_workspace(&self) -> Result<()> {
        let mut db = self.db()?;
        let snapshot = db.transaction()?;
        declarations::current(&snapshot)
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
        let count=db.execute(concat!("INSERT INTO threads(id,project,provider,parent)
                SELECT ",crate::threads::next_thread!(),",?1,?2,?3 WHERE ?3 IS NULL OR EXISTS(SELECT 1 FROM threads WHERE id=?3 AND project=?1)"),params![project,provider,parent])?;
        check(count == 1, "Parent must belong to this project")?;
        let id = db.last_insert_rowid();
        Ok(id)
    }
    /// Look up one conversation independently of sidebar pagination.
    /// # Errors
    /// Reports an unknown thread or a storage error.
    pub fn thread_by_id(&self, id: i64) -> Result<Thread> {
        Self::stored_thread(&self.db()?, id)
    }

    pub(crate) fn stored_thread(db: &Connection, id: i64) -> Result<Thread> {
        Ok(db.prepare_cached(
            "SELECT id,project,parent,title,provider,status,
               (SELECT model FROM thread_models WHERE thread=threads.id),
               (SELECT path FROM thread_folders WHERE thread=threads.id), (SELECT level FROM thread_effort WHERE thread=threads.id),
               EXISTS(SELECT 1 FROM thread_speed WHERE thread=threads.id),
               (SELECT url FROM github_links WHERE thread=threads.id AND url LIKE 'https://github.com/%/pull/%' ORDER BY rowid DESC LIMIT 1) FROM threads WHERE id=?",
        )?.query_row([id], thread_row)?)
    }
    /// Read the project and thread index and most recent reusable prompts.
    /// # Errors
    /// Returns storage and profile configuration errors.
    pub fn snapshot(&self) -> Result<Snapshot> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let mut projects = vec![];
        let mut stmt = tx.prepare(
            "SELECT id,name,roots FROM projects WHERE coalesce(source,'') NOT GLOB 'away:*'
             ORDER BY id LIMIT 2048",
        )?;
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
               (SELECT path FROM thread_folders WHERE thread=threads.id), (SELECT level FROM thread_effort WHERE thread=threads.id),
               EXISTS(SELECT 1 FROM thread_speed WHERE thread=threads.id),
               (SELECT url FROM github_links WHERE thread=threads.id AND url LIKE 'https://github.com/%/pull/%' ORDER BY rowid DESC LIMIT 1) FROM threads
             WHERE (id IN (SELECT id FROM threads ORDER BY id DESC LIMIT 4096)
             OR id IN (SELECT thread FROM panes)) AND coalesce(source,'') NOT GLOB 'away:*'
             ORDER BY id DESC",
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
        let words = crate::fuzzy::words(query);
        let db = self.db()?;
        let mut told = db.prepare(
            "SELECT EXISTS(SELECT 1 FROM messages WHERE thread=?1 AND role!='error'
             AND has_words(body,?2))",
        )?;
        let mut stmt = db.prepare(
            "SELECT t.id, p.name || ' ' || t.title || ' ' || t.provider
             FROM (SELECT * FROM threads WHERE coalesce(source,'') NOT GLOB 'away:*'
              ORDER BY id DESC LIMIT 4096) AS t JOIN projects AS p ON t.project=p.id ORDER BY t.id DESC",
        )?;
        let mut rows = stmt.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let (id, about): (i64, String) = (row.get(0)?, row.get(1)?);
            if let Some(far) = crate::fuzzy::distance(&words, &about.to_lowercase()) {
                found.push((far, id));
            } else if told.query_row(params![id, query], |r| r.get(0))? {
                found.push((SAID, id));
            }
        }
        let mut ids = crate::fuzzy::rank(found);
        ids.truncate(500);
        Ok(ids)
    }
    /// Find catalog entries by their words: the closest first, then the newest.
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
        let page = self.phone_page(thread, before, false)?;
        Ok((page.turn, page.messages, page.older))
    }

    /// Capture the current conversation and optional follow-up destination together.
    /// # Errors
    /// Rejects a cursor from another thread or an oversized individual record.
    pub fn phone_page(&self, thread: i64, before: Option<i64>, control: bool) -> Result<PhonePage> {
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
        // Reading history must work even when the provider has been removed.
        let delivery = if control && before.is_none() {
            self.delivery_in(&tx, thread, None).ok()
        } else {
            None
        };
        let rewind = if control && before.is_none() && !turn.stopping {
            Self::rewind_in(&tx, thread)?.map(|(target, _)| target)
        } else {
            None
        };
        tx.commit()?;
        Ok(PhonePage {
            rewind,
            turn,
            messages,
            older,
            delivery,
        })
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

    /// Walk desktop message pages in a single snapshot, without loading attachments.
    /// Returns true when the visitor or the page budget left older history unread.
    /// # Errors
    /// Reports storage errors and oversized records.
    pub fn visit_desktop_pages(
        &self,
        thread: i64,
        mut visit: impl FnMut(Option<i64>, &[Message]) -> bool,
    ) -> Result<bool> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let mut before = None;
        for _ in 0..512 {
            let (page, older) = Self::transcript(&tx, thread, before, History::Find)?;
            let more = visit(before, &page);
            before = older;
            if !more || before.is_none() {
                break;
            }
        }
        tx.commit()?;
        Ok(before.is_some())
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
        let (query, limit, max_bytes) = history.limits();
        let mut stmt = db.prepare(
            "SELECT m.id,m.role,m.body,EXISTS(SELECT 1 FROM revisions WHERE message=m.id),
                    coalesce((SELECT version FROM message_versions WHERE message=m.id),0),
                    EXISTS(SELECT 1 FROM redo_edits WHERE message=m.id),
                    EXISTS(SELECT 1 FROM attachments WHERE message=m.id),
                    EXISTS(SELECT 1 FROM message_citations WHERE message=m.id),
                    EXISTS(SELECT 1 FROM organization_plans WHERE message=m.id),w.turn,w.elapsed_ms,w.tools,coalesce(i.problems,0)
             FROM messages m JOIN threads t ON t.id=m.thread LEFT JOIN reply_turns w ON w.reply=m.id
             LEFT JOIN turn_issues i ON i.turn=w.turn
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
            messages.push(Self::transcript_row(db, r, body, history)?);
        }
        let older = messages.last().filter(|_| more).map(|m| m.id);
        messages.reverse();
        Ok((messages, older))
    }
    fn transcript_row(
        db: &Connection,
        r: &rusqlite::Row<'_>,
        body: String,
        history: History<'_>,
    ) -> Result<Message> {
        let attachments = if matches!(
            history,
            History::Desktop | History::Terminal | History::Mobile
        ) && r.get(6)?
        {
            Self::stored_files(db, r.get(0)?)?
        } else {
            Vec::new()
        };
        let work = if matches!(history, History::Desktop)
            && let Some(turn) = r.get(9)?
        {
            Some(crate::Work {
                turn,
                elapsed_ms: r.get(10)?,
                tools: r.get(11)?,
                issues: r.get(12)?,
            })
        } else {
            None
        };
        Ok(Message {
            organization: r.get(8)?,
            work,
            citations: if matches!(history, History::Desktop) && r.get(7)? {
                crate::Citation::read(db, r.get(0)?, &body)?
            } else {
                Vec::new()
            },
            attachments,
            id: r.get(0)?,
            role: r.get(1)?,
            body,
            edited: r.get(3)?,
            can_redo: r.get(5)?,
            version: r.get(4)?,
        })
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
        let change = new.map_or(crate::branches::Edit::Undo, crate::branches::Edit::Set);
        self.write(|db| crate::branches::revise(db, id, expected, change))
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
        effort: r.get(8)?,
        fast: r.get(9)?,
        pull: r.get(10)?,
    })
}

/// Where a thread ranks when only its messages hold the words.
const SAID: u32 = 64;
/// How many of the newest prompts a search reads.
const READ: i64 = 20_000;

fn search(db: &Connection, query: &str, limit: usize) -> Result<Vec<String>> {
    check(query.len() <= 512, "Shorten the search to 512 bytes")?;
    let words = crate::fuzzy::words(query);
    let most = if words.is_empty() {
        i64::try_from(limit).unwrap_or(READ)
    } else {
        READ
    };
    let mut stmt =
        db.prepare("SELECT body FROM prompts WHERE reusable(body) ORDER BY id DESC LIMIT ?")?;
    let mut rows = stmt.query([most])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let body: String = row.get(0)?;
        if let Some(far) = crate::fuzzy::distance(&words, &body.to_lowercase()) {
            found.push((far, body));
        }
    }
    let mut bodies = crate::fuzzy::rank(found);
    bodies.truncate(limit);
    Ok(bodies)
}

/// Whether a text holds every word of a query, in any order.
fn has_words(ctx: &rusqlite::functions::Context) -> bool {
    let (Ok(text), Ok(query)) = (ctx.get_raw(0).as_str(), ctx.get_raw(1).as_str()) else {
        return false;
    };
    let text = text.to_lowercase();
    crate::fuzzy::words(query)
        .iter()
        .all(|word| text.contains(word))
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
            theme: "black".into(),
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
    pub(crate) fn read_settings(db: &Connection) -> Result<Settings> {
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
        self.write(|db| self.write_settings(db, settings, None))
    }
    /// Only apply a merge if the local preferences still match its inputs.
    /// # Errors
    /// Rejects invalid settings and reports storage or configuration failures.
    pub fn compare_exchange_settings(&self, expected: &Settings, next: &Settings) -> Result<bool> {
        self.apply_preferences(expected, next, None)
    }
    pub(crate) fn write_settings(
        &self,
        db: &Connection,
        settings: &Settings,
        previous: Option<&Settings>,
    ) -> Result<()> {
        check(
            matches!(
                settings.theme.as_str(),
                "system" | "vetro" | "black" | "dark" | "light"
            ),
            "Unknown theme",
        )?;
        // A theme-only sync may preserve a disabled profile. Selecting a
        // different profile still requires an enabled local definition.
        if let Some(name) = &settings.provider
            && previous.is_none_or(|old| old.provider != settings.provider)
        {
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

impl Store {
    /// Rename a project or switch its primary checkout without touching Git.
    /// # Errors
    /// A changed project, missing checkout, live agent or explicitly pinned
    /// thread prevents moving the primary root.
    pub fn edit_project(&self, project: &Project, name: &str, checkout: &str) -> Result<()> {
        let name = name.trim();
        check(
            !name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control),
            "Choose a short project name",
        )?;
        let mut roots = project.roots.clone();
        let old = roots
            .first()
            .ok_or_else(|| Error::Invalid("Missing project folder".into()))?
            .clone();
        let moved = checkout != old;
        if moved {
            let next = root(checkout)?;
            check(!roots.contains(&next), "Choose a different checkout")?;
            if let Some(path) = roots.first_mut() {
                *path = next;
            }
        }
        self.write(|db|{
            if moved{
                let busy:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM threads t LEFT JOIN thread_folders f ON f.thread=t.id
                    WHERE t.project=? AND (t.status='running' OR f.path=?))",params![project.id,old],|r|r.get(0))?;
                check(!busy,"Stop active agents and unpin this folder before moving the project")?;
                if let Some(path)=roots.first(){crate::folder::verify_root(db,project.id,path)?;}
                db.execute("INSERT OR IGNORE INTO import_roots(project,path)
                    SELECT id,? FROM projects WHERE id=? AND source IS NOT NULL",params![old,project.id])?;
                db.execute("DELETE FROM bs_sessions WHERE thread IN
                    (SELECT id FROM threads WHERE project=?)", [project.id])?;
            }
            let changed=db.execute("UPDATE projects SET name=?,roots=? WHERE id=? AND name=? AND roots=?",
                params![name,serde_json::to_string(&roots)?,project.id,project.name,serde_json::to_string(&project.roots)?])?;
            check(changed==1,"Project changed. Reopen it before saving")
        })
    }
}
