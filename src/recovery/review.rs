use super::{Image, MAX_FILE, disk, idle, scan};
use crate::{Error, Result, Store, check};
use rusqlite::{Connection, Row, params};
use serde::Serialize;
use std::fs::File;

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub id: i64,
    pub prompt: i64,
    pub thread: i64,
    pub created: i64,
    pub root: String,
    pub path: String,
    pub change: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Page {
    pub roots: Vec<String>,
    pub folders: Vec<String>,
    pub entries: Vec<Entry>,
    pub warnings: Vec<(i64, String)>,
    pub next: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Before,
    After,
}

#[derive(Debug, Serialize)]
pub struct Version {
    pub mode: u32,
    pub bytes: usize,
    pub digest: String,
    pub text: Option<String>,
}

impl From<Image> for Version {
    fn from(image: Image) -> Self {
        let digest = blake3::hash(&image.body).to_hex().to_string();
        let bytes = image.body.len();
        let text = String::from_utf8(image.body)
            .ok()
            .filter(|s| !s.contains('\0'));
        Self {
            mode: image.mode,
            bytes,
            digest,
            text,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Preview {
    pub entry: Entry,
    pub before: Option<Version>,
    pub after: Option<Version>,
    pub current: Option<Side>,
    pub blocked: Option<String>,
}

const QUERY:&str="SELECT f.id,f.prompt,m.thread,t.created,f.root,f.path,
 CASE WHEN f.old_mode IS NULL THEN 'Created' WHEN f.new_mode IS NULL THEN 'Deleted' ELSE 'Modified' END,
 t.project,f.identity FROM recovery_files f JOIN recovery_turns t ON t.prompt=f.prompt
 JOIN messages m ON m.id=f.prompt";

fn entry(r: &Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: r.get(0)?,
        prompt: r.get(1)?,
        thread: r.get(2)?,
        created: r.get(3)?,
        root: r.get(4)?,
        path: r.get(5)?,
        change: r.get(6)?,
    })
}

struct Record {
    entry: Entry,
    project: i64,
    identity: String,
    before: Option<Image>,
    after: Option<Image>,
}

fn image(mode: Option<u32>, body: Option<Vec<u8>>) -> Result<Option<Image>> {
    match (mode, body) {
        (Some(mode), Some(body)) if mode <= 0o777 && super::fits(body.len()) => {
            Ok(Some(Image { mode, body }))
        }
        (None, None) => Ok(None),
        _ => Err(Error::Invalid("Invalid file history record".into())),
    }
}

impl Record {
    fn read(db: &Connection, id: i64) -> Result<Self> {
        let (entry, project, identity) =
            db.query_row(&format!("{QUERY} WHERE f.id=?"), [id], |r| {
                Ok((entry(r)?, r.get(7)?, r.get(8)?))
            })?;
        check(scan::eligible(&entry.path), "Invalid project path")?;
        let (a, b, c, d) = db.query_row(
            "SELECT old_mode,old_body,new_mode,new_body FROM recovery_files
            WHERE id=? AND coalesce(length(old_body),0)<=? AND coalesce(length(new_body),0)<=?",
            params![id, MAX_FILE, MAX_FILE],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let (before, after) = (image(a, b)?, image(c, d)?);
        check(before != after, "Unchanged file")?;
        Ok(Self {
            entry,
            project,
            identity,
            before,
            after,
        })
    }

    fn locate(&self, db: &Connection) -> Result<(File, String, Side)> {
        idle(db, self.project)?;
        let path = &self.entry.root;
        check(
            Store::roots(db, self.project)?.contains(path),
            "Folder no longer belongs to this project",
        )?;
        crate::folder::verify_root(db, self.project, path)?;
        let root = disk::root(path)?;
        check(
            crate::folder::mark::same(&disk::identity(&root)?, &self.identity),
            "Original project folder was replaced",
        )?;
        let (folder, name) = disk::parent(&root, &self.entry.path)?;
        let current = disk::read(&folder, &name)?;
        if current == self.before {
            return Ok((folder, name, Side::Before));
        }
        check(
            current == self.after,
            "This file changed again. Your current version has been kept.",
        )?;
        Ok((folder, name, Side::After))
    }
}

impl Store {
    /// List file versions recorded during this conversation, newest first.
    /// # Errors
    /// Returns storage errors and rejects unknown conversations.
    pub fn recovery(&self, thread: i64, before: Option<i64>) -> Result<Page> {
        let db = self.db()?;
        let project: i64 =
            db.query_row("SELECT project FROM threads WHERE id=?", [thread], |r| {
                r.get(0)
            })?;
        Self::history_page(&db, project, Some(thread), before)
    }

    /// List file changes across all conversations in a project, including closed panes.
    /// # Errors
    /// Returns storage errors and rejects unknown projects.
    pub fn project_recovery(&self, project: i64, before: Option<i64>) -> Result<Page> {
        Self::history_page(&self.db()?, project, None, before)
    }

    fn history_page(
        db: &Connection,
        project: i64,
        thread: Option<i64>,
        before: Option<i64>,
    ) -> Result<Page> {
        let folders = Self::roots(db, project)?;
        let roots = db
            .prepare("SELECT root FROM recovery_roots WHERE project=? ORDER BY root LIMIT 32")?
            .query_map([project], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let warnings = db
            .prepare(
                "SELECT prompt,warning FROM recovery_turns t JOIN messages m ON t.prompt=m.id
            WHERE t.project=?1 AND (?2 IS NULL OR m.thread=?2) AND t.warning IS NOT NULL ORDER BY prompt DESC LIMIT 5",
            )?
            .query_map(params![project,thread], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut entries = db
            .prepare(&format!(
                "{QUERY} WHERE t.project=?1 AND (?2 IS NULL OR m.thread=?2) AND f.id<?3 ORDER BY f.id DESC LIMIT 51"
            ))?
            .query_map(params![project,thread, before.unwrap_or(i64::MAX)], entry)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let more = entries.len() > 50;
        entries.truncate(50);
        let next = entries.last().filter(|_| more).map(|v| v.id);
        Ok(Page {
            roots,
            folders,
            entries,
            warnings,
            next,
        })
    }

    /// Read both saved versions and verify the current file without writing it.
    /// # Errors
    /// Returns an error if the entry is missing or corrupt.
    pub fn recovery_preview(&self, id: i64) -> Result<Preview> {
        let db = self.writer()?;
        let file = Record::read(&db, id)?;
        let (current, blocked) = match file.locate(&db) {
            Ok((_, _, side)) => (Some(side), None),
            Err(e) => (None, Some(e.to_string())),
        };
        Ok(Preview {
            entry: file.entry,
            before: file.before.map(Into::into),
            after: file.after.map(Into::into),
            current,
            blocked,
        })
    }

    /// Restore exactly one file. Never replays a turn, changes a message or writes the index.
    /// # Errors
    /// Refuses replaced roots, unsafe paths, concurrent turns, divergent content and stale requests.
    pub fn restore_file(&self, id: i64, side: Side) -> Result<()> {
        self.write(|db| {
            let file = Record::read(db, id)?;
            let (folder, name, current) = file.locate(db)?;
            check(
                current != side,
                "File is already at this version. Refresh the preview.",
            )?;
            let (expected, desired) = match side {
                Side::Before => (&file.after, &file.before),
                Side::After => (&file.before, &file.after),
            };
            disk::restore(&folder, &name, expected.as_ref(), desired.as_ref())
        })
    }
}
