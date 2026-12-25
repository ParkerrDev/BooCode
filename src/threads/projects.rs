//! Taking a project out of the list, with the conversations in it. The folder
//! on disk, its worktrees and Git are never touched.
use crate::{Error, Result, Store, check};
use rusqlite::{Connection, OptionalExtension};

/// Rows that name a project without following it when it goes, in an order
/// that respects every reference. Its threads are gone by then.
pub(super) const STEPS: [&str; 6] = [
    "DELETE FROM ci_events WHERE repo IN (SELECT repo FROM ci_repos WHERE project=?1)",
    "DELETE FROM ci_owners WHERE repo IN (SELECT repo FROM ci_repos WHERE project=?1)",
    "DELETE FROM ci_repos WHERE project=?1",
    "DELETE FROM t3_schedules WHERE project=?1",
    "DELETE FROM recovery_turns WHERE project=?1",
    "DELETE FROM recovery_roots WHERE project=?1",
];

/// What removing a project takes with it, for the question asked before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProjectRemoval {
    pub threads: u32,
    pub running: u32,
}

fn counts(db: &Connection, project: i64) -> Result<ProjectRemoval> {
    let known: Option<i64> = db
        .query_row("SELECT id FROM projects WHERE id=?", [project], |r| {
            r.get(0)
        })
        .optional()?;
    check(
        known.is_some(),
        "That project is no longer in this workspace",
    )?;
    Ok(db.query_row(
        "SELECT count(*),coalesce(sum(status='running'),0) FROM threads WHERE project=?",
        [project],
        |r| {
            Ok(ProjectRemoval {
                threads: r.get(0)?,
                running: r.get(1)?,
            })
        },
    )?)
}

pub(crate) fn remove(db: &Connection, project: i64) -> Result<()> {
    let threads = db
        .prepare("SELECT id FROM threads WHERE project=?")?
        .query_map([project], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for thread in threads {
        super::remove::remove(db, thread)?;
    }
    for sql in STEPS {
        db.execute(sql, [project])?;
    }
    db.execute("DELETE FROM projects WHERE id=?", [project])?;
    Ok(())
}

impl Store {
    /// What removing a project would take with it.
    /// # Errors
    /// Rejects an unknown project.
    pub fn project_removal(&self, project: i64) -> Result<ProjectRemoval> {
        counts(&self.db()?, project)
    }

    /// Take a project and its conversations out of this workspace.
    /// # Errors
    /// Refuses the last project and one where an agent is running, and leaves
    /// everything in place when any part fails.
    pub fn remove_project(&self, project: i64) -> Result<()> {
        self.write(|db| {
            check(
                counts(db, project)?.running == 0,
                "Stop the agents in this project before removing it",
            )?;
            let others: i64 = db.query_row(
                "SELECT count(*) FROM projects WHERE id<>? AND coalesce(source,'') NOT GLOB 'away:*'",
                [project],
                |r| r.get(0),
            )?;
            check(others > 0, "Keep at least one project")?;
            remove(db, project)
        })
    }

    /// Take every project without a conversation out of this workspace, except
    /// `keep`, and say how many went.
    /// # Errors
    /// Leaves everything in place when any part fails.
    pub fn remove_empty_projects(&self, keep: i64) -> Result<usize> {
        self.write(|db| {
            let found = db
                .prepare(
                    "SELECT id FROM projects p WHERE id<>? AND coalesce(source,'') NOT GLOB 'away:*'
                     AND NOT EXISTS(SELECT 1 FROM threads WHERE project=p.id)",
                )?
                .query_map([keep], |r| r.get::<_, i64>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let left: i64 = db.query_row(
                "SELECT count(*) FROM projects WHERE coalesce(source,'') NOT GLOB 'away:*'",
                [],
                |r| r.get(0),
            )?;
            let all = i64::try_from(found.len()).map_err(|_| Error::Invalid("Too many".into()))?;
            // An unknown `keep` must not leave the workspace without a project.
            let skip = usize::from(all >= left);
            for project in found.iter().skip(skip) {
                remove(db, *project)?;
            }
            Ok(found.len().saturating_sub(skip))
        })
    }
}
