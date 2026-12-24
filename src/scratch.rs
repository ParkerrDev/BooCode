//! Threads that belong to no project. They work in one folder of their own,
//! which stands in the list as "No project".
//!
//! Every thread also gets a folder for throwaway files. The app clears it, so
//! agents leave nothing behind that anyone has to sort out later.
use crate::{Error, Project, Result, Store, switches::Switch};
use rusqlite::OptionalExtension;
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

const NAME: &str = "No project";
/// Entries looked at to tell when a folder was last used.
const LOOKED: usize = 20_000;

/// When anything in a folder last changed.
fn touched(folder: &Path) -> SystemTime {
    walkdir::WalkDir::new(folder)
        .into_iter()
        .take(LOOKED)
        .filter_map(|e| e.ok()?.metadata().ok()?.modified().ok())
        .max()
        .unwrap_or_else(SystemTime::now)
}

impl Store {
    fn scratch_folder(&self) -> PathBuf {
        self.directory().join("scratch")
    }

    /// Where the threads' throwaway folders are.
    #[must_use]
    pub fn work_home(&self) -> PathBuf {
        self.directory().join("work")
    }

    /// A thread's folder for throwaway files, made on first use.
    /// # Errors
    /// Reports a folder that cannot be made.
    pub fn work_folder(&self, thread: i64) -> Result<PathBuf> {
        let folder = self.work_home().join(thread.to_string());
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&folder)?;
        Ok(folder)
    }

    /// Clears the throwaway folders of threads that are gone or have rested
    /// long enough. Returns how many went.
    /// # Errors
    /// Returns storage errors.
    pub fn sweep_work(&self) -> Result<usize> {
        let home = self.work_home();
        let days = self.switch(Switch::ScratchDays)?;
        let Ok(entries) = fs::read_dir(&home) else {
            return Ok(0);
        };
        let mut gone = 0_usize;
        for folder in entries.take(65_536).filter_map(|e| Some(e.ok()?.path())) {
            let name = folder.file_name().and_then(|n| n.to_str());
            let Some(thread) = name.and_then(|n| n.parse::<i64>().ok()) else {
                continue;
            };
            let known = self.inspect(thread).ok();
            let rested = u64::try_from(days).is_ok_and(|days| {
                let long = Duration::from_secs(days.saturating_mul(86_400));
                touched(&folder).elapsed().is_ok_and(|age| age >= long)
            });
            if known.as_ref().is_some_and(crate::Turn::running) || (known.is_some() && !rested) {
                continue;
            }
            #[cfg(target_os = "linux")]
            if crate::commands::alive(&home, thread) {
                continue;
            }
            if fs::remove_dir_all(&folder).is_ok() {
                gone = gone.saturating_add(1);
            }
        }
        Ok(gone)
    }

    /// Whether this is where threads without a project live.
    #[must_use]
    pub fn is_scratch(&self, project: &Project) -> bool {
        let folder = self.scratch_folder();
        matches!(project.roots.as_slice(), [root] if folder.as_os_str() == root.as_str())
    }

    /// The place for threads without a project, made on first use.
    /// # Errors
    /// Reports a folder that cannot be made and storage failures.
    pub fn scratch(&self) -> Result<i64> {
        let folder = self.scratch_folder();
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&folder)?;
        let path = folder
            .to_str()
            .ok_or_else(|| Error::Invalid("Folder name needs UTF-8".into()))?
            .to_owned();
        let roots = serde_json::to_string(&[&path])?;
        let known: Option<i64> = self
            .db()?
            .query_row(
                "SELECT id FROM projects WHERE roots=? ORDER BY id LIMIT 1",
                [&roots],
                |r| r.get(0),
            )
            .optional()?;
        match known {
            Some(id) => Ok(id),
            None => self.project(NAME, &[path]),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Result, Store};

    #[test]
    fn a_threads_throwaway_folder_goes_with_it_or_once_it_rested() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let id = store.thread(1, "Codex", None)?;
        let kept = store.work_folder(id)?;
        let lost = store.work_folder(id + 40)?;
        std::fs::write(kept.join("notes"), "x")?;
        assert_eq!(store.sweep_work()?, 1);
        assert!(kept.join("notes").is_file() && !lost.exists());
        store.set_switch(crate::switches::Switch::ScratchDays, -1)?;
        assert_eq!(store.sweep_work()?, 0);
        store.set_switch(crate::switches::Switch::ScratchDays, 0)?;
        assert_eq!(store.sweep_work()?, 1);
        assert!(!kept.exists());
        Ok(())
    }

    #[test]
    fn threads_without_a_project_share_one_private_place() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let id = store.scratch()?;
        assert_eq!(store.scratch()?, id);
        let projects = store.snapshot()?.projects;
        assert_eq!(projects.iter().filter(|p| store.is_scratch(p)).count(), 1);
        assert!(projects.iter().any(|p| p.id == id && store.is_scratch(p)));
        store.remove_project(id)?;
        assert!(store.scratch()? > 0);
        Ok(())
    }
}
