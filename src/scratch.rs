//! Threads that belong to no project. They work in one folder of their own,
//! which stands in the list as chats.
//!
//! Every thread also gets a folder for throwaway files. The app clears it, so
//! agents leave nothing behind that anyone has to sort out later.
use crate::{Error, Project, Result, Store, switches::Switch};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::BTreeSet,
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

/// Whether another app made this folder for a thread without a project.
/// T3 Code gives each of those a folder with a date and a title in its name.
pub(crate) fn loose(root: &str) -> bool {
    let parts: Vec<_> = Path::new(root).iter().collect();
    parts.windows(2).any(|two| two == [".t3", "scratch"])
}

/// Whether a thread without a project brought this folder.
pub(crate) fn brought(db: &Connection, project: i64, path: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM loose_folders WHERE project=? AND path=?)",
        params![project, path],
        |r| r.get(0),
    )?)
}

/// Let a thread work in a checkout of its own beside its project's folder.
pub(crate) fn bring(db: &Connection, (thread, project): (i64, i64), path: &str) -> Result<()> {
    db.execute(
        "INSERT OR IGNORE INTO loose_folders(project,path) VALUES(?,?)",
        params![project, path],
    )?;
    db.execute(
        "INSERT OR IGNORE INTO thread_folders(thread,path) VALUES(?,?)",
        params![thread, path],
    )?;
    Ok(())
}

/// Where an imported thread without a project is by now.
pub(crate) fn kept(db: &Connection, root: &str, source: &str) -> Result<Option<i64>> {
    if !loose(root) {
        return Ok(None);
    }
    Ok(db
        .query_row(
            "SELECT project FROM threads WHERE source=?",
            [source],
            |r| r.get(0),
        )
        .optional()?)
}

/// What names a project and goes along when its threads do.
const FOLLOW: [&str; 6] = [
    "UPDATE tasks SET project=?2 WHERE project=?1",
    "UPDATE project_drafts SET project=?2 WHERE project=?1",
    "UPDATE t3_schedules SET project=?2 WHERE project=?1",
    "UPDATE recovery_turns SET project=?2 WHERE project=?1",
    "UPDATE agent_chat SET project=?2 WHERE project=?1",
    "UPDATE routines SET project=?2 WHERE project=?1",
];

/// Put the threads of one such project with the others. Each keeps its folder.
fn gather(db: &Connection, (from, root): (i64, &str), home: i64) -> Result<bool> {
    let busy: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM threads WHERE project=? AND status='running')",
        [from],
        |r| r.get(0),
    )?;
    if busy {
        return Ok(false);
    }
    db.execute(
        "INSERT OR IGNORE INTO loose_folders(project,path) SELECT ?1,?3
         WHERE EXISTS(SELECT 1 FROM threads WHERE project=?2)",
        params![home, from, root],
    )?;
    db.execute(
        "INSERT OR IGNORE INTO thread_folders(thread,path) SELECT id,?2 FROM threads WHERE project=?1",
        params![from, root],
    )?;
    db.execute(
        "INSERT OR IGNORE INTO recovery_roots(project,root,identity)
         SELECT ?2,root,identity FROM recovery_roots WHERE project=?1",
        [from, home],
    )?;
    for sql in FOLLOW {
        db.execute(sql, [from, home])?;
    }
    db.execute(
        "UPDATE threads SET project=?2 WHERE project=?1",
        [from, home],
    )?;
    crate::threads::drop_project(db, from)?;
    Ok(true)
}

impl Store {
    /// Projects that are only another app's folder for one thread go, and
    /// their threads join the others without a project. Returns how many went.
    /// # Errors
    /// Leaves everything in place when any part fails.
    pub fn gather_loose(&self) -> Result<usize> {
        let all: Vec<(i64, String)> = self
            .db()?
            .prepare(
                "SELECT id,json_extract(roots,'$[0]') FROM projects
                 WHERE json_array_length(roots)=1 ORDER BY id LIMIT 4096",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let found: Vec<_> = all.into_iter().filter(|(_, root)| loose(root)).collect();
        if found.is_empty() {
            return Ok(0);
        }
        let home = self.scratch()?;
        self.write(|db| {
            let mut gone = 0_usize;
            for (id, root) in found.iter().filter(|(id, _)| *id != home) {
                gone = gone.saturating_add(usize::from(gather(db, (*id, root), home)?));
            }
            Ok(gone)
        })
    }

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

    /// Projects that stand for no project: the place for threads without one,
    /// the home folder, and a folder that only holds other projects. Such a
    /// folder counts as a project once somebody gives it a name of its own.
    #[must_use]
    pub fn loose_projects(&self, projects: &[Project]) -> BTreeSet<i64> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let roots: Vec<_> = projects
            .iter()
            .flat_map(|p| p.roots.iter().map(|root| (p.id, Path::new(root))))
            .collect();
        let holds = |p: &Project| {
            let [root] = p.roots.as_slice() else {
                return false;
            };
            let root = Path::new(root);
            root.file_name().is_some_and(|name| *name == *p.name)
                && !root.join(".git").exists()
                && (home.as_deref() == Some(root)
                    || roots.iter().any(|(id, other)| {
                        *id != p.id && *other != root && other.starts_with(root)
                    }))
        };
        projects
            .iter()
            .filter(|p| self.is_scratch(p) || holds(p))
            .map(|p| p.id)
            .collect()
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
    fn folders_another_app_made_for_one_thread_are_no_projects() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let base = dir.path().canonicalize()?;
        let store = Store::at(base.join("data"))?;
        let mut threads = Vec::new();
        for name in ["", "2026-12-02-is-this-real", "2026-12-12-act-as"] {
            let root = base.join(".t3/scratch").join(name);
            std::fs::create_dir_all(&root)?;
            let root = root.components().collect::<std::path::PathBuf>();
            let id = store.project(
                &format!("No project / {name}"),
                &[root.display().to_string()],
            )?;
            if !name.is_empty() {
                threads.push((store.thread(id, "Codex", None)?, root));
            }
        }
        assert_eq!(store.gather_loose()?, 3);
        assert_eq!(store.gather_loose()?, 0, "nothing is left to do");
        let home = store.scratch()?;
        let all = store.snapshot()?;
        assert!(all.projects.iter().all(|p| !p.name.contains("2026")));
        for (id, root) in &threads {
            let thread = store.thread_by_id(*id)?;
            assert_eq!(thread.project, home);
            assert_eq!(thread.folder.as_deref(), root.to_str());
            // It still works where it did, and no other thread joins it there.
            let at = Store::context_roots(&store.writer()?, home, *id)?;
            assert_eq!(at, [root.display().to_string()]);
        }
        let next = store.thread(home, "Codex", None)?;
        assert_eq!(Store::context_roots(&store.writer()?, home, next)?.len(), 1);
        assert_eq!(store.thread_by_id(next)?.folder, None);
        Ok(())
    }

    #[test]
    fn a_folder_that_only_holds_projects_is_none_until_it_is_named() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let base = dir.path().canonicalize()?;
        let store = Store::at(base.join("data"))?;
        let code = base.join("Code");
        let app = code.join("app");
        std::fs::create_dir_all(&app)?;
        let roots = |at: &std::path::Path| [at.display().to_string()];
        let holder = store.project("Code", &roots(&code))?;
        assert!(
            !store
                .loose_projects(&store.snapshot()?.projects)
                .contains(&holder)
        );
        let inner = store.project("app", &roots(&app))?;
        let home = store.scratch()?;
        let loose = store.loose_projects(&store.snapshot()?.projects);
        assert!(loose.contains(&holder) && loose.contains(&home) && !loose.contains(&inner));
        let mut named = store.snapshot()?.projects;
        named.retain(|p| p.id != holder);
        named.extend(
            store
                .snapshot()?
                .projects
                .into_iter()
                .filter(|p| p.id == holder)
                .map(|p| crate::Project {
                    name: "Everything".into(),
                    ..p
                }),
        );
        assert!(!store.loose_projects(&named).contains(&holder));
        std::fs::create_dir(code.join(".git"))?;
        assert!(
            !store
                .loose_projects(&store.snapshot()?.projects)
                .contains(&holder)
        );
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
