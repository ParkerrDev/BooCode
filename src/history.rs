mod native;
use crate::{Error, Result, Store, check};
pub(crate) use native::conversations;
pub use native::{Imported, Source};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::Path;

mod archive;
mod copies;
mod follow;
mod pending;
mod preferences;
mod schedules;
mod send;
mod turns;
mod unsupported;
mod work;
pub use archive::{Activity, Attachment};
pub use follow::{Follow, Followed};
pub use preferences::T3Preferences;
pub use schedules::Schedule;
pub use send::{Parcel, Place};
pub use unsupported::Unsupported;
pub use work::PastWork;

const MAX_THREAD_MESSAGES: u32 = 1_000_000;
/// How long a person's import may keep other writers waiting, about.
const BREATH: std::time::Duration = std::time::Duration::from_millis(900);

#[derive(Default, Debug, Serialize)]
pub struct ImportReport {
    pub work: usize,
    pub imported: usize,
    pub configurations: usize,
    pub models: usize,
    pub attachments: usize,
    pub unavailable: usize,
    pub events: usize,
    pub worktrees: usize,
    pub incomplete: usize,
    /// Provider-native sessions added or changed, kept as resumable references.
    pub sessions: usize,
    /// Outstanding T3 work added as paused, or closed because T3 finished it.
    pub outstanding: usize,
    /// Scheduled tasks added or changed. P3 Code never runs them.
    pub schedules: usize,
    /// Settings keys and fields that still need T3, counted once each.
    pub unsupported: usize,
    /// Settings documents that changed in T3 after the first stored snapshot.
    pub stale_settings: usize,
}

impl Store {
    /// Import completed conversations and attachment references, leaving originals intact.
    /// # Errors
    /// Incompatible projections roll back the entire import.
    pub fn import_t3(&self, path: &Path) -> Result<usize> {
        Ok(self.migrate_t3(path, false)?.imported)
    }

    /// With archive enabled, also retain attachment bytes and historical activity locally.
    /// # Errors
    /// Reports unreadable data, ambiguous identifiers and storage limits.
    pub fn migrate_t3(&self, path: &Path, archive: bool) -> Result<ImportReport> {
        self.migrate_with_preferences(path, archive, false)
    }

    /// Explicitly opt in to a local archive of T3 settings and compatible model selections.
    /// # Errors
    /// Any invalid source aborts the import transaction.
    pub fn migrate_with_preferences(
        &self,
        path: &Path,
        archive: bool,
        config: bool,
    ) -> Result<ImportReport> {
        let wanted = Wanted {
            files: archive,
            archive,
            waiting: true,
            ..Wanted::default()
        };
        self.migrate(path, &wanted, config, &|_| ())
    }

    /// Everything a person moving over from T3 Code needs: their own threads
    /// with files, times and each turn folded, and compatible settings. The
    /// threads agents started for themselves stay in the turn that used them,
    /// and so do those of the providers in `without`. `seen` hears how many threads are here so far.
    /// # Errors
    /// Stops at a source that is damaged. The threads before it stay, and
    /// doing it again goes on from there.
    pub fn take_over(
        &self,
        path: &Path,
        without: &[String],
        seen: &dyn Fn(usize),
    ) -> Result<ImportReport> {
        let wanted = Wanted {
            files: true,
            own: Some(Own {
                without: without.to_vec(),
                gone: self.gone()?,
                ..Own::default()
            }),
            // What T3 Code goes on with by itself is not waiting here.
            waiting: !self.following()?.active,
            ..Wanted::default()
        };
        let config = path.with_file_name("settings.json").is_file();
        self.migrate(path, &wanted, config, seen)
    }

    /// Whether all of the person's own threads in this T3 Code database are
    /// here, with everything they wrote.
    pub(crate) fn has_all(&self, source: &Connection) -> Result<bool> {
        let own = Own {
            gone: self.gone()?,
            ..Own::default()
        };
        only_own(source, &own)?;
        turns::complete(source, &self.db()?)
    }

    fn migrate(
        &self,
        path: &Path,
        wanted: &Wanted,
        config: bool,
        seen: &dyn Fn(usize),
    ) -> Result<ImportReport> {
        let path = path.canonicalize()?;
        let config = if config {
            preferences::private_store(self.directory())?;
            Some(preferences::Config::read(&path, self.configured()?)?)
        } else {
            None
        };
        if wanted.own.is_some() {
            warm(&path);
        }
        let mut source = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        source.pragma_update(None, "trusted_schema", false)?;
        let read = source.transaction()?;
        if let Some(own) = &wanted.own {
            only_own(&read, own)?;
        }
        let chosen = wanted.own.as_ref().is_some_and(|o| !o.without.is_empty());
        let from = Origin {
            files: archive::Files::open(&path, wanted.files)?,
            config: config.as_ref(),
            own: wanted.own.is_some(),
            turns: wanted.own.is_some() && turns::known(&read)?,
            open: wanted.waiting,
            seen,
        };
        let report = self.write(|db| {
            let mut report = ImportReport::default();
            if turns::known(&read)? {
                report.imported = copies::gather(&read, db, &from.files)?;
            }
            copies::hide(&read, db)?;
            projects(&read, db, chosen)?;
            if let Some(data) = &config {
                report.configurations = data.store(db)?;
                report.stale_settings = data.stale(db)?;
                data.record_unsupported(db)?;
            }
            threads(&read, db, &from, &mut report)?;
            report.sessions = pending::sessions(&read, db)?;
            if wanted.waiting {
                report.outstanding = pending::outstanding(&read, db)?;
            }
            report.schedules = schedules::import(&read, db)?;
            report.unsupported = unsupported::import(&read, db)?;
            if wanted.archive {
                report.events = archive::activity(&read, db)?;
                report.work = work::import(&read, db)?;
            }
            if wanted.own.is_some()
                && let Some(since) = follow::newest(&read)?
            {
                follow::reached(db, &since)?;
            }
            Ok(report)
        })?;
        self.gather_loose()?;
        Ok(report)
    }
}

/// How much of a T3 Code database to bring over.
#[derive(Default)]
struct Wanted {
    files: bool,
    archive: bool,
    /// Work T3 Code had not finished, as paused.
    waiting: bool,
    /// Only the person's own threads, and which of them.
    own: Option<Own>,
}

/// Which of the person's own threads.
#[derive(Default)]
struct Own {
    /// Providers whose threads are left out.
    without: Vec<String>,
    /// Threads that were deleted here.
    gone: Vec<String>,
    /// Only what changed at this moment or later, as T3 Code writes it.
    since: Option<String>,
    /// Threads both sides go on with, whatever their provider.
    shared: Vec<String>,
}

/// Where threads come from, and how.
struct Origin<'a> {
    files: archive::Files,
    config: Option<&'a preferences::Config>,
    own: bool,
    turns: bool,
    /// Turns that are still going there come too.
    open: bool,
    seen: &'a dyn Fn(usize),
}

/// Read the file once from start to end, so the many small reads that follow
/// come from memory. Skipped when it would crowd out other programs.
fn warm(path: &Path) {
    const PIECE: usize = 8 << 20;
    let Ok(mut file) = std::fs::File::open(path) else {
        return;
    };
    let size = file.metadata().map_or(u64::MAX, |m| m.len());
    let gigabytes = u32::try_from(size >> 30).map_or(f64::MAX, f64::from);
    let free = crate::machine::strain().map_or(1., |now| now.free_gb);
    if gigabytes * 2. > free {
        return;
    }
    let mut piece = vec![0; PIECE];
    for _ in 0..=size / (1 << 16) {
        if !std::io::Read::read(&mut file, &mut piece).is_ok_and(|n| n > 0) {
            break;
        }
    }
}

/// Hide the threads agents started for themselves, and those that are not
/// wanted, from every query that follows. The table stands in for T3's own on
/// this connection only.
fn only_own(src: &Connection, own: &Own) -> Result<()> {
    src.execute_batch(
        "CREATE TEMP TABLE orchestration_v2_projection_threads AS
         SELECT * FROM main.orchestration_v2_projection_threads WHERE 0",
    )?;
    let since = if own.since.is_some() {
        "updated_at>=?3"
    } else {
        "?3 IS NULL"
    };
    src.execute(
        &format!(
            "INSERT INTO temp.orchestration_v2_projection_threads
             SELECT * FROM main.orchestration_v2_projection_threads WHERE {since}
             AND (default_provider NOT IN (SELECT value FROM json_each(?1))
              OR thread_id IN (SELECT value FROM json_each(?4)))
             AND thread_id NOT IN (SELECT value FROM json_each(?2))
             AND CASE WHEN json_valid(payload_json)
              THEN json_extract(payload_json,'$.lineage.relationshipToParent') END IS NOT 'subagent'"
        ),
        params![
            serde_json::to_string(&own.without)?,
            serde_json::to_string(&own.gone)?,
            own.since,
            serde_json::to_string(&own.shared)?
        ],
    )?;
    Ok(())
}

/// Every project, or only those a chosen thread is in.
fn projects(src: &Connection, db: &Connection, chosen: bool) -> Result<()> {
    let mut stmt = src.prepare(
        "SELECT project_id,title,workspace_root FROM projection_projects
         WHERE deleted_at IS NULL AND (NOT ? OR project_id IN
          (SELECT project_id FROM orchestration_v2_projection_threads WHERE deleted_at IS NULL))
         LIMIT 2049",
    )?;
    let mut rows = stmt.query([chosen])?;
    for count in 0..2049 {
        let Some(row) = rows.next()? else { break };
        check(count < 2048, "Too many projects")?;
        let key: String = row.get(0)?;
        let name: String = row.get(1)?;
        let root: String = row.get(2)?;
        project(db, &key, &name, &root)?;
    }
    Ok(())
}

fn project(db: &Connection, key: &str, name: &str, root: &str) -> Result<i64> {
    check(
        Path::new(root).is_absolute(),
        "Invalid T3 project directory",
    )?;
    let roots = serde_json::to_string(&[root])?;
    // One made here with this very folder is the same project.
    db.execute(
        "UPDATE projects SET source=?1 WHERE id=(SELECT min(id) FROM projects
          WHERE source IS NULL AND roots=?2)
          AND NOT EXISTS(SELECT 1 FROM projects WHERE source=?1)",
        params![key, roots],
    )?;
    db.execute(
        "INSERT INTO projects(source,name,roots) VALUES(?,?,?)
         ON CONFLICT(source) DO NOTHING",
        params![key, name, roots],
    )?;
    let id = db.query_row("SELECT id FROM projects WHERE source=?", [key], |r| {
        r.get(0)
    })?;
    let original: String = db.query_row(
        "SELECT coalesce(i.path,json_extract(p.roots,'$[0]')) FROM projects p
         LEFT JOIN import_roots i ON i.project=p.id WHERE p.id=?",
        [id],
        |r| r.get(0),
    )?;
    check(
        original == root,
        "Imported project identifier now points to a different directory",
    )?;
    Ok(id)
}

fn threads(
    src: &Connection,
    db: &Connection,
    from: &Origin<'_>,
    report: &mut ImportReport,
) -> Result<()> {
    let config = from.config;
    let has_payload: bool = src.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('orchestration_v2_projection_threads')
         WHERE name='payload_json')",
        [],
        |r| r.get(0),
    )?;
    let path = if has_payload {
        "json_extract(t.payload_json,'$.worktreePath')"
    } else {
        "NULL"
    };
    let selection = if has_payload && config.is_some() {
        "json_extract(t.payload_json,'$.modelSelection')"
    } else {
        "NULL"
    };
    let mut stmt = src.prepare(&format!(
        "SELECT t.thread_id,t.project_id,t.title,t.default_provider,p.title,p.workspace_root,{path},{selection}
         FROM orchestration_v2_projection_threads t JOIN projection_projects p USING(project_id)
         WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL ORDER BY t.created_at,t.thread_id LIMIT 4097"
    ))?;
    let mut rows = stmt.query([])?;
    let mut since = std::time::Instant::now();
    for count in 0..4097_usize {
        let Some(row) = rows.next()? else { break };
        check(count < 4096, "Too many threads")?;
        if from.own && since.elapsed() >= BREATH {
            crate::store::breathe(db)?;
            since = std::time::Instant::now();
        }
        let key: String = row.get(0)?;
        let title: String = row.get(2)?;
        let adapter: String = row.get(3)?;
        let profile = config.map_or_else(
            || preferences::provider(&adapter),
            |config| config.profile_name(&adapter),
        );
        let (thread, checkout) = import_thread(db, row, (&key, &title, profile), from.own)?;
        if from.own {
            follow::entitle(db, (&key, thread), &title)?;
        }
        if let Some(config) = config
            && let Some(json) = row.get::<_, Option<String>>(7)?
        {
            report.models = report
                .models
                .saturating_add(usize::from(config.set_model(db, thread, &adapter, &json)?));
        }
        report.worktrees = report.worktrees.saturating_add(usize::from(checkout));
        if from.turns {
            turns::thread(src, db, (&key, thread, from.open), &from.files, report)?;
        } else {
            messages(src, db, (&key, thread), &from.files, report)?;
        }
        (from.seen)(count.saturating_add(1));
    }
    Ok(())
}

fn import_thread(
    db: &Connection,
    row: &rusqlite::Row<'_>,
    (key, title, profile): (&str, &str, &str),
    together: bool,
) -> Result<(i64, bool)> {
    let source: String = row.get(1)?;
    let name: String = row.get(4)?;
    let root: String = row.get(5)?;
    let parent: i64 = db.query_row("SELECT id FROM projects WHERE source=?", [&source], |r| {
        r.get(0)
    })?;
    let path: Option<String> = row.get(6)?;
    let kept = crate::scratch::kept(db, path.as_deref().unwrap_or(&root), key)?;
    let checkout = path.clone().filter(|v| together && *v != root);
    let target = if let Some(kept) = kept {
        kept
    } else if checkout.is_some() {
        parent
    } else if let Some(path) = path.filter(|v| *v != root) {
        let label = Path::new(&path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("checkout");
        let id = serde_json::to_string(&("t3-worktree", source, &path))?;
        project(db, &id, &format!("{name} / {label}"), &path)?
    } else {
        parent
    };
    db.execute(
        concat!(
            "INSERT INTO threads(id,source,project,title,provider) VALUES(",
            crate::threads::next_thread!(),
            ",?,?,?,?) ON CONFLICT(source) DO NOTHING"
        ),
        params![key, target, title, profile],
    )?;
    let (id, current, status): (i64, i64, String) = db.query_row(
        "SELECT id,project,status FROM threads WHERE source=?",
        [key],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    check(
        status != "running",
        "Stop the local conversation before importing it",
    )?;
    if current != target {
        check(
            current == parent && !locally_bound(db, id)?,
            "T3 thread changed checkout. Review the source before merging",
        )?;
        db.execute(
            "UPDATE threads SET project=? WHERE id=?",
            params![target, id],
        )?;
    }
    if let Some(path) = &checkout {
        crate::scratch::bring(db, (id, target), path)?;
    }
    Ok((id, target != parent || checkout.is_some()))
}

fn locally_bound(db: &Connection, thread: i64) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM threads WHERE parent=?1)
             OR EXISTS(SELECT 1 FROM conversation_branches WHERE root=?1)
             OR EXISTS(SELECT 1 FROM thread_folders WHERE thread=?1)
             OR EXISTS(SELECT 1 FROM ci_owners WHERE thread=?1)
             OR EXISTS(SELECT 1 FROM messages m WHERE m.thread=?1 AND
                 (m.source IS NULL OR EXISTS(SELECT 1 FROM revisions WHERE message=m.id)))",
        [thread],
        |row| row.get(0),
    )?)
}

#[derive(Deserialize)]
struct Content {
    text: Option<String>,
    attachments: Option<Vec<archive::Reference>>,
}

impl Content {
    fn empty(&self) -> bool {
        self.text.as_ref().is_none_or(String::is_empty)
            && self.attachments.as_ref().is_none_or(Vec::is_empty)
    }
}

fn messages(
    src: &Connection,
    db: &Connection,
    owner: (&str, i64),
    files: &archive::Files,
    report: &mut ImportReport,
) -> Result<()> {
    let mut stmt = src.prepare_cached(
        "SELECT message_id,role,payload_json,streaming FROM orchestration_v2_projection_messages
         WHERE thread_id=? AND role IN ('user','assistant') ORDER BY created_at,rowid LIMIT ?",
    )?;
    let mut rows = stmt.query(params![owner.0, MAX_THREAD_MESSAGES.saturating_add(1)])?;
    for seen in 0..=MAX_THREAD_MESSAGES {
        let Some(row) = rows.next()? else { break };
        check(
            seen < MAX_THREAD_MESSAGES,
            "Too many messages in an import thread",
        )?;
        if row.get::<_, bool>(3)? {
            report.incomplete = report.incomplete.saturating_add(1);
            continue;
        }
        let raw = row
            .get_ref(2)?
            .as_str()
            .map_err(|e| Error::Invalid(e.to_string()))?;
        check(raw.len() <= 4_194_304, "Message payload exceeds 4 MiB")?;
        let content: Content = serde_json::from_str(raw)?;
        if content.empty() {
            report.incomplete = report.incomplete.saturating_add(1);
            continue;
        }
        let body = content.text.unwrap_or_default();
        let attachments = content.attachments.unwrap_or_default();
        let id: String = row.get(0)?;
        let role: String = row.get(1)?;
        let (message, inserted) = message(db, owner.1, &id, &role, &body)?;
        report.imported = report.imported.saturating_add(usize::from(inserted));
        files.store(db, message, &attachments, report)?;
    }
    Ok(())
}

fn message(db: &Connection, thread: i64, key: &str, role: &str, body: &str) -> Result<(i64, bool)> {
    check(
        body.len() <= crate::MAX_REPLY_BYTES,
        "Message exceeds 2 MiB",
    )?;
    let mut save = db.prepare_cached(
        "INSERT INTO messages(source,thread,role,body) VALUES(?,?,?,?)
         ON CONFLICT(source) DO NOTHING RETURNING id",
    )?;
    if let Some(id) = save
        .query_row(params![key, thread, role, body], |r| r.get(0))
        .optional()?
    {
        return Ok((id, true));
    }
    let id = db
        .prepare_cached("SELECT id FROM messages WHERE source=? AND thread=? AND role=?")?
        .query_row(params![key, thread, role], |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::Invalid("Conflicting T3 message identity".into()))?;
    Ok((id, false))
}
