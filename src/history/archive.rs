use super::ImportReport;
use crate::{Error, Result, Store, check};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_ATTACHMENT: u64 = 64 * 1024 * 1024;
const MAX_FILES: u16 = 128;

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(super) struct Reference {
    id: String,
    name: String,
    mime_type: String,
    size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Attachment {
    pub id: i64,
    pub message: i64,
    pub name: String,
    pub mime: String,
    pub bytes: i64,
    pub available: bool,
}

pub(super) struct Files(HashMap<String, PathBuf>);

impl Files {
    pub(super) fn open(db: &Path, enabled: bool) -> Result<Self> {
        let mut paths = HashMap::new();
        let root = db.with_file_name("attachments");
        if enabled && root.try_exists()? {
            check(
                root.symlink_metadata()?.is_dir(),
                "Expected a local attachments directory",
            )?;
            for (n, item) in fs::read_dir(root)?.take(65_537).enumerate() {
                check(n < 65_536, "Too many files in attachments")?;
                let item = item?;
                if !item.file_type()?.is_file() {
                    continue;
                }
                let path = item.path();
                if let Some(id) = path.file_stem().and_then(|v| v.to_str()) {
                    check(
                        paths.insert(id.to_owned(), path).is_none(),
                        "Ambiguous attachment id",
                    )?;
                }
            }
        }
        Ok(Self(paths))
    }

    fn content(&self, item: &Reference) -> Result<Option<Vec<u8>>> {
        let Some(path) = self.0.get(&item.id) else {
            return Ok(None);
        };
        check(
            item.size_bytes <= MAX_ATTACHMENT,
            "Attachment exceeds 64 MiB",
        )?;
        check(
            path.symlink_metadata()?.is_file(),
            "Invalid attachment path",
        )?;
        let file = File::open(path)?;
        let mut content = Vec::new();
        let n = file.take(MAX_ATTACHMENT + 1).read_to_end(&mut content)?;
        check(
            u64::try_from(n).ok() == Some(item.size_bytes),
            "Attachment size changed",
        )?;
        Ok(Some(content))
    }

    pub(super) fn store(
        &self,
        db: &Connection,
        message: i64,
        items: &[Reference],
        report: &mut ImportReport,
    ) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let overflow = "Too many attachments in one message";
        check(items.len() <= usize::from(MAX_FILES), overflow)?;
        let mut incoming = HashMap::new();
        for file in items {
            if let Some(previous) = incoming.insert(file.id.as_str(), file) {
                check(previous == file, "T3 attachment metadata conflict")?;
            }
        }
        let mut total = incoming.len();
        let mut existing =
            db.prepare_cached("SELECT source FROM attachments WHERE message=? LIMIT ?")?;
        let ids = existing.query_map(params![message, MAX_FILES.saturating_add(1)], |r| {
            r.get::<_, String>(0)
        })?;
        for id in ids {
            if !incoming.contains_key(id?.as_str()) {
                total = total.saturating_add(1);
                check(total <= usize::from(MAX_FILES), overflow)?;
            }
        }
        for item in items {
            if incoming.remove(item.id.as_str()).is_some() {
                self.store_file(db, message, item, report)?;
            }
        }
        Ok(())
    }

    fn store_file(
        &self,
        db: &Connection,
        message: i64,
        item: &Reference,
        report: &mut ImportReport,
    ) -> Result<()> {
        check(
            !item.id.is_empty()
                && item.id.len() <= 256
                && item
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                && item.name.len() <= 4096
                && item.mime_type.len() <= 255,
            "Invalid T3 attachment reference",
        )?;
        let size = i64::try_from(item.size_bytes)
            .map_err(|_| Error::Invalid("Invalid file size".into()))?;
        db.execute(
            "INSERT INTO attachments(message,source,name,mime,bytes) VALUES(?,?,?,?,?)
             ON CONFLICT(message,source) DO NOTHING",
            params![message, item.id, item.name, item.mime_type, size],
        )?;
        let (id, matches, available): (i64, bool, bool) = db.query_row(
            "SELECT id,(bytes=?3 AND name=?4 AND mime=?5),content IS NOT NULL FROM attachments WHERE message=?1 AND source=?2",
            params![message, item.id,size,item.name,item.mime_type],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        check(matches, "T3 attachment metadata conflict")?;
        if !available {
            if let Some(data) = self.content(item)? {
                db.execute(
                    "UPDATE attachments SET content=? WHERE id=?",
                    params![data, id],
                )?;
            } else {
                report.unavailable = report.unavailable.saturating_add(1);
            }
        }
        report.attachments = report.attachments.saturating_add(1);
        Ok(())
    }
}

#[derive(Debug, Serialize)]
pub struct Activity {
    pub id: i64,
    pub kind: String,
    pub status: String,
    pub title: Option<String>,
    pub updated: String,
}

pub(super) fn activity(src: &Connection, db: &Connection) -> Result<usize> {
    if !src.table_exists(None, "orchestration_v2_projection_turn_items")? {
        return Ok(0);
    }
    let mut query = src.prepare(
        "SELECT i.thread_id,i.turn_item_id,i.type,i.status,
                substr(json_extract(i.payload_json,'$.title'),1,512),i.updated_at
         FROM orchestration_v2_projection_turn_items i
         JOIN orchestration_v2_projection_threads t USING(thread_id)
         JOIN projection_projects p USING(project_id)
         WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL
           AND i.type NOT IN ('reasoning','secret_request','user_message','assistant_message')
         ORDER BY i.rowid LIMIT 1000001",
    )?;
    let mut rows = query.query([])?;
    let mut save = db.prepare(
        "INSERT INTO activity(thread,source,kind,status,title,updated)
         VALUES((SELECT id FROM threads WHERE source=?),?,?,?,?,?)
         ON CONFLICT(thread,source) DO UPDATE SET status=excluded.status,
         title=excluded.title,updated=excluded.updated WHERE excluded.updated>activity.updated",
    )?;
    let mut count = 0usize;
    for n in 0..=1_000_000 {
        let Some(row) = rows.next()? else { break };
        check(n < 1_000_000, "Activity exceeds one million entries")?;
        count = count.saturating_add(save.execute(params![
            row.get::<_, rusqlite::types::Value>(0)?,
            row.get::<_, rusqlite::types::Value>(1)?,
            row.get::<_, rusqlite::types::Value>(2)?,
            row.get::<_, rusqlite::types::Value>(3)?,
            row.get::<_, rusqlite::types::Value>(4)?,
            row.get::<_, rusqlite::types::Value>(5)?
        ])?);
    }
    Ok(count)
}

impl Store {
    /// List files on one message without reading file contents.
    /// # Errors
    /// Reports storage failures.
    pub fn attachments(&self, message: i64) -> Result<Vec<Attachment>> {
        Self::stored_files(&self.db()?, message)
    }

    pub(crate) fn stored_files(db: &Connection, message: i64) -> Result<Vec<Attachment>> {
        let mut stmt = db.prepare_cached(
            "SELECT id,name,mime,bytes,content IS NOT NULL FROM attachments WHERE message=? ORDER BY id LIMIT ?",
        )?;
        Ok(stmt
            .query_map(params![message, MAX_FILES], |r| {
                Ok(Attachment {
                    id: r.get(0)?,
                    message,
                    name: r.get(1)?,
                    mime: r.get(2)?,
                    bytes: r.get(3)?,
                    available: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Export one stored attachment without overwriting any existing file.
    /// # Errors
    /// Requires archived bytes and a writable new destination.
    pub fn export_attachment(&self, id: i64, path: &Path) -> Result<()> {
        let data: Option<Vec<u8>> =
            self.db()?
                .query_row("SELECT content FROM attachments WHERE id=?", [id], |row| {
                    row.get(0)
                })?;
        let data = data.ok_or_else(|| {
            Error::Invalid("File unavailable. Import with --archive to include files".into())
        })?;
        let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        file.write_all(&data)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(path).map_err(|e| e.error)?;
        Ok(())
    }

    /// Historical activity in reverse insertion order. Pass the last ID for the next page.
    /// # Errors
    /// Reports storage failures and invalid cursors.
    pub fn activity(&self, thread: i64, before: Option<i64>) -> Result<Vec<Activity>> {
        check(before.is_none_or(|v| v > 0), "Invalid activity cursor")?;
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT id,kind,status,title,updated FROM activity
             WHERE thread=? AND id<? ORDER BY id DESC LIMIT 100",
        )?;
        Ok(stmt
            .query_map(params![thread, before.unwrap_or(i64::MAX)], |r| {
                Ok(Activity {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    status: r.get(2)?,
                    title: r.get(3)?,
                    updated: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
}
