use crate::{Result, Store, check};
use rusqlite::{Connection, OpenFlags, params};
use std::path::Path;

impl Store {
    /// Import completed text from T3 v2 using a read-only snapshot.
    /// # Errors
    /// Missing or incompatible projections roll back the entire import.
    pub fn import_t3(&self, path: &Path) -> Result<usize> {
        let mut source = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        source.pragma_update(None, "trusted_schema", false)?;
        let read = source.transaction()?;
        self.write(|db| {
            projects(&read, db)?;
            threads(&read, db)
        })
    }
}

fn projects(src: &Connection, db: &Connection) -> Result<()> {
    let mut stmt = src.prepare(
        "SELECT project_id,title,workspace_root FROM projection_projects
         WHERE deleted_at IS NULL LIMIT 2049",
    )?;
    let mut rows = stmt.query([])?;
    for count in 0..2049 {
        let Some(row) = rows.next()? else { break };
        check(count < 2047, "Too many projects")?;
        let key: String = row.get(0)?;
        let name: String = row.get(1)?;
        let root: String = row.get(2)?;
        db.execute(
            "INSERT INTO projects(source,name,roots) VALUES(?,?,?)
             ON CONFLICT(source) DO NOTHING",
            params![key, name, serde_json::to_string(&[root])?],
        )?;
    }
    Ok(())
}

fn threads(src: &Connection, db: &Connection) -> Result<usize> {
    let mut stmt = src.prepare(
        "SELECT thread_id,project_id,title,default_provider
         FROM orchestration_v2_projection_threads
         WHERE deleted_at IS NULL ORDER BY created_at LIMIT 4097",
    )?;
    let mut rows = stmt.query([])?;
    let mut total = 0usize;
    for count in 0..4097 {
        let Some(row) = rows.next()? else { break };
        check(count < 4096, "Too many threads")?;
        let key: String = row.get(0)?;
        let project: String = row.get(1)?;
        let title: String = row.get(2)?;
        let adapter: String = row.get(3)?;
        let profile = match adapter.as_str() {
            "claudeAgent" => "Claude",
            "codex" => "Codex",
            "opencode" => "OpenCode",
            other => other,
        };
        db.execute(
            "INSERT INTO threads(source,project,title,provider)
             SELECT ?1,id,?2,?3 FROM projects WHERE source=?4
             ON CONFLICT(source) DO NOTHING",
            params![key, title, profile, project],
        )?;
        total = total.saturating_add(messages(src, db, &key)?);
    }
    Ok(total)
}

fn messages(src: &Connection, db: &Connection, key: &str) -> Result<usize> {
    let mut stmt = src.prepare_cached(
        "SELECT message_id,role,json_extract(payload_json,'$.text')
         FROM orchestration_v2_projection_messages
         WHERE thread_id=? AND streaming=0 AND role IN ('user','assistant')
         ORDER BY created_at,rowid LIMIT 4097",
    )?;
    let mut save = db.prepare_cached(
        "INSERT INTO messages(source,thread,role,body)
         SELECT ?1,id,?2,?3 FROM threads WHERE source=?4
         ON CONFLICT(source) DO NOTHING",
    )?;
    let mut rows = stmt.query([key])?;
    let mut count = 0usize;
    for seen in 0..4097 {
        let Some(row) = rows.next()? else { break };
        check(seen < 4096, "Too many messages in an import thread")?;
        let (id, role, body): (String, String, Option<String>) =
            (row.get(0)?, row.get(1)?, row.get(2)?);
        let Some(body) = body.filter(|s| !s.is_empty()) else {
            continue;
        };
        check(body.len() <= 2_097_152, "Message exceeds 2 MiB")?;
        count = count.saturating_add(save.execute(params![id, role, body, key])?);
    }
    Ok(count)
}
