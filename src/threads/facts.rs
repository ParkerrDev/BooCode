//! Everything a sidebar row shows, read in one pass.
use super::Place;
use crate::{Result, Store};
use rusqlite::Row;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

const FACTS: &str = "SELECT t.id,s.pinned,s.settled,s.archived,s.snoozed,s.wake,
 coalesce(s.unread,0),s.started,
 EXISTS(SELECT 1 FROM bs_permissions p WHERE p.thread=t.id AND p.decision IS NULL),
 coalesce((SELECT at FROM message_times WHERE message=(SELECT max(id) FROM messages WHERE thread=t.id)),
  (SELECT max(u.at) FROM reply_usage u WHERE u.message=(SELECT max(id) FROM messages WHERE thread=t.id AND role='assistant')),
  (SELECT unixepoch(updated) FROM activity WHERE thread=t.id ORDER BY id DESC LIMIT 1)),
 (SELECT st.status FROM github_links l JOIN github_link_status st USING(thread,url)
  WHERE l.thread=t.id AND l.url LIKE 'https://github.com/%/pull/%' ORDER BY l.rowid DESC LIMIT 1),
 (SELECT count(*) FROM github_links l WHERE l.thread=t.id AND l.url LIKE 'https://github.com/%/issues/%'),
 (SELECT count(*) FROM threads c WHERE c.parent=t.id AND c.status='running'),
 EXISTS(SELECT 1 FROM messages WHERE thread=t.id AND role='assistant'),
 t.status='idle' AND t.title='New thread' AND t.parent IS NULL
  AND NOT EXISTS(SELECT 1 FROM messages WHERE thread=t.id)
 FROM threads t LEFT JOIN thread_state s ON s.thread=t.id
 WHERE t.id IN (SELECT id FROM threads ORDER BY id DESC LIMIT 4096)";

/// What is known about one thread. A missing value was never recorded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent facts, each read from its own column"
)]
pub struct Facts {
    pub pinned: Option<i64>,
    pub settled: Option<i64>,
    pub archived: Option<i64>,
    pub snoozed: Option<i64>,
    /// When a snooze ends. A snoozed thread without one sleeps until woken.
    pub wake: Option<i64>,
    /// A reply or failure nobody opened yet.
    pub unread: bool,
    /// When the last turn here began, in Unix milliseconds.
    pub started: Option<i64>,
    /// An agent waits for permission.
    pub approval: bool,
    /// Unix seconds of the last message or tool.
    pub active: Option<i64>,
    /// Last known state of the linked pull request.
    pub pull: Option<String>,
    pub issues: u32,
    /// Side threads that are running now.
    pub side: u32,
    pub replied: bool,
    /// Started and never written in.
    pub blank: bool,
}

impl Facts {
    fn read(r: &Row<'_>) -> rusqlite::Result<(i64, Self)> {
        Ok((
            r.get(0)?,
            Self {
                pinned: r.get(1)?,
                settled: r.get(2)?,
                archived: r.get(3)?,
                snoozed: r.get(4)?,
                wake: r.get(5)?,
                unread: r.get(6)?,
                started: r.get(7)?,
                approval: r.get(8)?,
                active: r.get(9)?,
                pull: r.get(10)?,
                issues: r.get(11)?,
                side: r.get(12)?,
                replied: r.get(13)?,
                blank: r.get(14)?,
            },
        ))
    }

    /// Out of sight for now. A question for the user ends a snooze early.
    #[must_use]
    pub fn asleep(&self, now: i64) -> bool {
        self.snoozed.is_some() && self.wake.is_none_or(|at| at > now) && !self.approval
    }

    /// The snooze ran out and nobody opened the thread since.
    #[must_use]
    pub fn woke(&self, now: i64) -> bool {
        self.snoozed.is_some() && self.wake.is_some_and(|at| at <= now)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Sidebar {
    pub threads: BTreeMap<i64, Facts>,
    /// Pinned projects and when they were pinned.
    pub pins: BTreeMap<i64, i64>,
    /// What each project or thread folder has checked out.
    pub places: BTreeMap<String, Place>,
    /// Seconds between this computer's clock and UTC.
    pub offset: i64,
}

impl Store {
    /// What the last turn of each failed thread said, newest threads first.
    /// # Errors
    /// Returns storage errors.
    pub fn troubles(&self) -> Result<BTreeMap<i64, String>> {
        Ok(self
            .db()?
            .prepare(
                "SELECT t.id,substr(m.body,1,2048) FROM threads t JOIN messages m
                 ON m.id=(SELECT max(id) FROM messages WHERE thread=t.id)
                 WHERE t.status='failed' AND m.role='error' ORDER BY t.id DESC LIMIT 512",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Read what the sidebar shows about every recent thread.
    /// # Errors
    /// Returns storage errors.
    pub fn sidebar(&self) -> Result<Sidebar> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let threads = tx
            .prepare(FACTS)?
            .query_map([], Facts::read)?
            .collect::<rusqlite::Result<_>>()?;
        let pins = tx
            .prepare("SELECT project,pinned FROM project_pins LIMIT 2048")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut roots: BTreeSet<String> = tx
            .prepare("SELECT DISTINCT path FROM thread_folders LIMIT 512")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let first = tx
            .prepare("SELECT roots->>'$[0]' FROM projects WHERE json_valid(roots) LIMIT 2048")?
            .query_map([], |r| r.get::<_, Option<String>>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        roots.extend(first.into_iter().flatten());
        let places = roots
            .into_iter()
            .filter_map(|root| Place::of(Path::new(&root)).map(|place| (root, place)))
            .collect();
        let offset = tx.query_row("SELECT unixepoch('now','localtime')-unixepoch()", [], |r| {
            r.get(0)
        })?;
        Ok(Sidebar {
            threads,
            pins,
            places,
            offset,
        })
    }
}
