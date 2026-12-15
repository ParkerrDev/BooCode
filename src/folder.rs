use crate::{Result, Store, check};
use rusqlite::{Connection, OptionalExtension, params};
use std::{os::unix::fs::MetadataExt, path::Path};

impl Store {
    /// Validate the configured directory before launching an external app.
    /// # Errors
    /// Rejects a missing, moved or unrelated folder.
    pub fn verify_directory(&self, project: i64, path: &str) -> Result<()> {
        let db = self.writer()?;
        let _ = Self::scope(&db, project, Some(path))?;
        verify_root(&db, project, path)
    }

    /// Accept a replacement directory at an existing project's exact path.
    /// # Errors
    /// Rejects redirected paths, missing roots and projects with live turns.
    pub fn reconnect(&self, project: i64, path: &str) -> Result<()> {
        self.write(|db| {
            let _ = Self::scope(db, project, Some(path))?;
            let running: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM threads WHERE project=? AND status='running')",
                [project],
                |row| row.get(0),
            )?;
            check(
                !running,
                "Stop this project's agents before replacing a folder",
            )?;
            db.execute(
                "INSERT INTO folder_identities(project,path,identity) VALUES(?,?,?)
                ON CONFLICT(project,path) DO UPDATE SET identity=excluded.identity",
                params![project, path, identity(path)?],
            )?;
            Ok(())
        })
    }

    /// Create a conversation scoped to one project directory or the entire project.
    /// # Errors
    /// Rejects a missing folder, invalid account or unrelated parent before saving.
    pub fn thread_in_folder(
        &self,
        project: i64,
        provider: &str,
        parent: Option<i64>,
        folder: Option<&str>,
    ) -> Result<i64> {
        self.profile(provider)?;
        self.write(|db| {
            let thread = Self::create_thread(db, project, provider, parent)?;
            Self::select_folder(db, thread, folder)?;
            Ok(thread)
        })
    }

    /// Set the working directory scope of future turns in one conversation.
    /// # Errors
    /// Rejects a running turn or a path outside the project's configured roots.
    pub fn set_folder(&self, thread: i64, folder: Option<&str>) -> Result<()> {
        self.write(|db| Self::select_folder(db, thread, folder))
    }

    fn select_folder(db: &Connection, thread: i64, folder: Option<&str>) -> Result<()> {
        let (project, running): (i64, bool) = db.query_row(
            "SELECT project,status='running' FROM threads WHERE id=?",
            [thread],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        check(!running, "Stop the agent before switching folders")?;
        if let Some(path) = folder {
            let _ = Self::scope(db, project, Some(path))?;
            verify_root(db, project, path)?;
            db.execute(
                "INSERT INTO thread_folders(thread,path) VALUES(?,?)
                 ON CONFLICT(thread) DO UPDATE SET path=excluded.path",
                params![thread, path],
            )?;
        } else {
            db.execute("DELETE FROM thread_folders WHERE thread=?", [thread])?;
        }
        Ok(())
    }

    pub(crate) fn scope(
        db: &Connection,
        project: i64,
        folder: Option<&str>,
    ) -> Result<Vec<String>> {
        let roots = Self::roots(db, project)?;
        if let Some(path) = folder {
            check(roots.iter().any(|r| r == path), "Choose a project folder")?;
            return Ok(vec![path.into()]);
        }
        Ok(roots)
    }

    pub(crate) fn context_roots(db: &Connection, project: i64, thread: i64) -> Result<Vec<String>> {
        let folder: Option<String> = db.query_row(
            "SELECT (SELECT path FROM thread_folders WHERE thread=?)",
            [thread],
            |r| r.get(0),
        )?;
        let roots = Self::scope(db, project, folder.as_deref())?;
        for path in roots.iter().take(32) {
            verify_root(db, project, path)?;
        }
        Ok(roots)
    }
}

fn identity(root: &str) -> Result<String> {
    verify(root)?;
    let metadata = std::fs::metadata(root)?;
    Ok(format!("{}:{}", metadata.dev(), metadata.ino()))
}

pub(crate) fn verify_root(db: &Connection, project: i64, root: &str) -> Result<()> {
    let current = identity(root)?;
    let read = || {
        db.query_row(
            "SELECT identity FROM folder_identities WHERE project=? AND path=?",
            params![project, root],
            |r| r.get::<_, String>(0),
        )
        .optional()
    };
    let mut recorded = read()?;
    if recorded.is_none() {
        let remember = |tx: &Connection| {
            tx.execute(
                "INSERT OR IGNORE INTO folder_identities(project,path,identity) VALUES(?,?,?)",
                params![project, root, current],
            )?;
            Ok(())
        };
        if db.is_autocommit() {
            // Older projects can reach first use before an identity was saved.
            // The root must still belong to this project after the lock wait.
            crate::store::checked_write(db, |tx| {
                let _ = Store::scope(tx, project, Some(root))?;
                remember(tx)
            })?;
        } else {
            remember(db)?;
        }
        recorded = read()?;
    }
    check(
        recorded.as_ref() == Some(&current),
        &format!(
            "Folder identity changed: {root}. Restore the original mount or verify the replacement and use omarchycode reconnect {project} PATH"
        ),
    )
}

pub(crate) fn verify(root: &str) -> Result<()> {
    let path = Path::new(root);
    check(
        path.is_dir() && path.canonicalize()? == path,
        &format!("Folder unavailable or moved: {root}"),
    )
}
