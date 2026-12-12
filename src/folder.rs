use crate::{Result, Store, check};
use rusqlite::{Connection, params};
use std::path::Path;

impl Store {
    /// Validate the configured directory before launching an external app.
    /// # Errors
    /// Rejects a missing, moved or unrelated folder.
    pub fn verify_directory(&self, project: i64, path: &str) -> Result<()> {
        let _ = Self::scope(&self.db()?, project, Some(path))?;
        verify(path)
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
            verify(path)?;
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
        Self::scope(db, project, folder.as_deref())
    }
}

pub(crate) fn verify(root: &str) -> Result<()> {
    let path = Path::new(root);
    check(
        path.is_dir() && path.canonicalize()? == path,
        &format!("Folder unavailable or moved: {root}"),
    )
}
