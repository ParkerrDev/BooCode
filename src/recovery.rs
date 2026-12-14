//! Local file history is independent of message revisions and Git's index.
mod compare;
mod disk;
mod review;
mod scan;
pub use compare::FileReview;
pub use review::{Entry, Page, Preview, Side, Version};

use crate::{Error, Result, Store, check};
use rusqlite::{Connection, params};
use std::{os::unix::fs::MetadataExt, path::Path};

const MAX_FILE: u32 = 2 * 1024 * 1024;

fn fits(bytes: usize) -> bool {
    u32::try_from(bytes).is_ok_and(|n| n <= MAX_FILE)
}

#[derive(PartialEq, Eq)]
struct Image {
    mode: u32,
    body: Vec<u8>,
}

pub(crate) struct Plan {
    prompt: i64,
    project: i64,
    scopes: Vec<(String, String)>,
}

pub(crate) struct Started(Plan, Result<Vec<scan::Folder>>);

fn idle(db: &Connection, project: i64) -> Result<()> {
    let busy: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM threads WHERE project=? AND status='running')",
        [project],
        |r| r.get(0),
    )?;
    check(
        !busy,
        "Wait for this project’s agents to stop before changing file history",
    )
}

impl Store {
    /// Opt in the project's current folders. Turning capture off retains existing history.
    /// # Errors
    /// Rejects live projects, unsafe roots and non-private stores.
    pub fn enable_recovery(&self, project: i64, enabled: bool) -> Result<()> {
        self.write(|db| {
            idle(db, project)?;
            let roots = Self::roots(db, project)?;
            db.execute("DELETE FROM recovery_roots WHERE project=?", [project])?;
            if !enabled {
                return Ok(());
            }
            let data = self.directory().canonicalize()?;
            check(
                data.metadata()?.mode().trailing_zeros() >= 6,
                "File history requires a private P3 Code directory",
            )?;
            check((1..=32).contains(&roots.len()), "Invalid folder count")?;
            for root in roots.iter().take(32) {
                let path = Path::new(root);
                check(
                    path.parent().is_some()
                        && !data.starts_with(path)
                        && std::env::var_os("HOME").as_deref() != Some(path.as_os_str()),
                    "Choose a project outside your home root and P3 Code’s data directory",
                )?;
                crate::folder::verify_root(db, project, root)?;
                let identity = disk::identity(&disk::root(root)?)?;
                db.execute(
                    "INSERT INTO recovery_roots VALUES(?,?,?)",
                    params![project, root, identity],
                )?;
            }
            Ok(())
        })
    }

    /// Discard the stored file versions for a project without touching its files.
    /// # Errors
    /// Refuses during a live turn and reports database failures.
    pub fn clear_recovery(&self, project: i64) -> Result<()> {
        self.write(|db| {
            idle(db, project)?;
            db.execute("DELETE FROM recovery_turns WHERE project=?", [project])?;
            Ok(())
        })
    }
}

impl Plan {
    pub(crate) fn new(
        db: &Connection,
        project: i64,
        prompt: i64,
        roots: &[String],
    ) -> Result<Option<Self>> {
        let mut stmt =
            db.prepare_cached("SELECT root,identity FROM recovery_roots WHERE project=? LIMIT 32")?;
        let scope = stmt.query_map([project], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut scopes = Vec::new();
        for entry in scope.take(32) {
            let (path, id) = entry?;
            if roots.contains(&path) {
                scopes.push((path, id));
            }
        }
        Ok((!scopes.is_empty()).then_some(Self {
            prompt,
            project,
            scopes,
        }))
    }

    fn scan(&self) -> Result<Vec<scan::Folder>> {
        if tokio::runtime::Handle::try_current().is_err() {
            return scan::snapshot(&self.scopes);
        }
        std::thread::scope(|s| {
            std::thread::Builder::new()
                .spawn_scoped(s, || scan::snapshot(&self.scopes))?
                .join()
                .map_err(|_| Error::Invalid("File history worker failed".into()))?
        })
    }

    pub(crate) fn begin(self) -> Started {
        let files = self.scan();
        Started(self, files)
    }

    fn save(&self, db: &Connection, files: &[scan::Delta], warning: Option<&str>) -> Result<()> {
        let size = files
            .iter()
            .take(512)
            .flat_map(|file| [&file.before, &file.after])
            .flatten()
            .fold(0usize, |n, image| n.saturating_add(image.body.len()));
        db.execute(
            "INSERT INTO recovery_turns(prompt,project,warning,bytes) VALUES(?,?,?,?)",
            params![
                self.prompt,
                self.project,
                warning,
                i64::try_from(size)
                    .map_err(|_| Error::Invalid("File history size overflow".into()))?
            ],
        )?;
        for file in files.iter().take(512) {
            db.execute("INSERT INTO recovery_files(prompt,root,identity,path,old_mode,old_body,new_mode,new_body)
                VALUES(?,?,?,?,?,?,?,?)",params![self.prompt,file.root,file.identity,file.path,
                    file.before.as_ref().map(|v|v.mode),file.before.as_ref().map(|v|&v.body),
                    file.after.as_ref().map(|v|v.mode),file.after.as_ref().map(|v|&v.body)])?;
        }
        db.execute(
            "DELETE FROM recovery_turns WHERE prompt IN (
            SELECT prompt FROM (SELECT prompt,row_number() OVER by_time AS age,
            sum(bytes) OVER by_time AS total FROM recovery_turns WHERE project=?
            WINDOW by_time AS (ORDER BY prompt DESC)) WHERE age>50 OR total>268435456)",
            [self.project],
        )?;
        Ok(())
    }
}

impl Started {
    pub(crate) fn finish(self, store: &Store) -> Result<Option<String>> {
        let Self(plan, before) = self;
        let result = before.and_then(|files| scan::changes(files, plan.scan()?));
        let (files, warning) = match result {
            Ok((files, 0)) => (files, None),
            Ok((files, _)) => (
                files,
                Some("File history skipped large, linked or unreadable paths.".to_owned()),
            ),
            Err(error) => (
                Vec::new(),
                Some(format!("File history unavailable. {error}")),
            ),
        };
        if !files.is_empty() || warning.is_some() {
            store.write(|db| plan.save(db, &files, warning.as_deref()))?;
        }
        Ok(warning)
    }
}
