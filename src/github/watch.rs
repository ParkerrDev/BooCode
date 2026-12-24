pub(crate) mod delivery;
mod read;

use super::{
    Section,
    links::{self, Location},
};
use crate::{Result, Store, check, rpc::invalid};
use read::Reading;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Deserialize, Serialize)]
struct Snapshot {
    viewer: String,
    head: String,
    conflict: Option<bool>,
    queued: bool,
    notes: BTreeMap<String, (String, String)>,
    failed: BTreeSet<String>,
    passed: bool,
    partial: bool,
}

impl Snapshot {
    fn changes(&self, old: &Self) -> (Vec<String>, bool) {
        let mut changes = Vec::new();
        let failed = self.failed.difference(&old.failed).count();
        if failed > 0 {
            changes.push(format!("New failing checks · {failed}"));
        }
        if self.passed && (!old.passed || self.head != old.head) {
            changes.push("Required checks passed".to_owned());
        }
        if self.conflict == Some(true) && old.conflict != Some(true) {
            changes.push("Merge conflict".to_owned());
        }
        if old.queued && !self.queued {
            changes.push("Left the merge queue".to_owned());
        }
        let notes = self
            .notes
            .iter()
            .filter(|(key, value)| old.notes.get(*key) != Some(*value))
            .count();
        let discussion_only = changes.is_empty() && notes > 0;
        if notes > 0 {
            changes.push(format!("New or edited comments and reviews · {notes}"));
        }
        (changes, discussion_only)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ReviewWatch {
    pub stopped: Option<String>,
    pub failures: u32,
    pub partial: bool,
    pub latest: Option<String>,
}

impl ReviewWatch {
    pub(super) fn load(row: &rusqlite::Row<'_>) -> rusqlite::Result<Option<Self>> {
        if row.get::<_, Option<i64>>(4)?.is_none() {
            return Ok(None);
        }
        Ok(Some(Self {
            stopped: row.get(5)?,
            failures: row.get(6)?,
            partial: row.get(7)?,
            latest: row.get(8)?,
        }))
    }

    #[must_use]
    pub fn label(&self) -> String {
        if let Some(reason) = &self.stopped {
            return format!("Stopped · {reason}");
        }
        if self.failures > 0 {
            return format!("Retrying · {} of 8 reads failed", self.failures);
        }
        if self.partial {
            "Watching · partial results".into()
        } else {
            "Watching".into()
        }
    }
}

fn refresh(db: &Connection, thread: i64, url: &str, reading: &Reading) -> Result<()> {
    db.execute(
        "UPDATE github_links SET title=? WHERE thread=? AND url=?",
        params![reading.title, thread, url],
    )?;
    links::remember(db, thread, url, reading.status)
}

impl Store {
    /// Start from a fresh baseline or stop locally and discard this watch's notices.
    /// # Errors
    /// Starting requires a linked open pull request, a top-level thread and read access.
    pub fn github_watch(&self, thread: i64, url: &str, enabled: bool) -> Result<()> {
        let item = Location::parse(url)?;
        check(item.section == Section::Pr, "Select a linked pull request")?;
        let url = item.url();
        if !enabled {
            return self.write(|db| {
                db.execute("DELETE FROM github_watches WHERE thread=? AND url=?",params![thread,url])?;
                db.execute("UPDATE github_link_status SET revision=hex(randomblob(16)) WHERE thread=? AND url=?",params![thread,url])?;
                Ok(())
            });
        }
        let db = self.db()?;
        let revision = links::link_revision(&db, thread, &url)?;
        check(
            revision != links::Revision::Absent,
            "Link the pull request first",
        )?;
        check(
            db.query_row(
                "SELECT parent IS NULL FROM threads WHERE id=?",
                [thread],
                |r| r.get(0),
            )?,
            "Only a top-level thread can watch a pull request",
        )?;
        if db.query_row("SELECT EXISTS(SELECT 1 FROM github_watches WHERE thread=? AND url=? AND stopped IS NULL)",
            params![thread,url], |r| r.get(0))? {
            return Ok(());
        }
        let reading = read::fetch(&item)
            .map_err(|_| invalid("Cannot read this pull request. Check gh access"))?;
        check(
            matches!(reading.status, "open" | "draft"),
            "This pull request has already ended",
        )?;
        self.write(|db| {
            revision.validate(db,thread,&url)?;
            refresh(db,thread,&url,&reading)?;
            db.execute("INSERT OR REPLACE INTO github_watches(thread,url,snapshot,partial) VALUES(?,?,?,?)",
                params![thread,url,serde_json::to_string(&reading.snapshot)?,reading.snapshot.partial])?;
            Ok(())
        })
    }

    /// Poll a bounded batch of distinct pull requests with local watches.
    /// # Errors
    /// Returns a failure if another poll owns the lock or a read failed.
    pub fn poll_reviews(&self, force: bool) -> Result<usize> {
        self.check_workspace()?;
        let _guard = crate::lock::Lock::acquire(std::fs::File::create(
            self.directory().join("reviews.lock"),
        )?)
        .map_err(|_| invalid("Pull request poll already in progress"))?;
        let db = self.db()?;
        let mut query = db.prepare("SELECT w.id,w.url,s.revision FROM github_watches w
            JOIN github_link_status s USING(thread,url)
            WHERE stopped IS NULL AND (? OR next_poll<=unixepoch()) ORDER BY next_poll,w.id LIMIT 32")?;
        let mut batch = BTreeMap::<String, Vec<(i64, String)>>::new();
        for row in query.query_map([force], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
            let (id, url, revision) = row?;
            batch.entry(url).or_default().push((id, revision));
        }
        let mut failed = false;
        let mut total = 0usize;
        for (url, watches) in batch {
            let result = Location::parse(&url).and_then(|item| read::fetch(&item));
            for (id, revision) in watches {
                let outcome = self.write(|db| record(db, id, &revision, result.as_ref().ok()))?;
                match outcome {
                    Outcome::Failed => failed = true,
                    Outcome::Updated => total = total.saturating_add(1),
                    Outcome::Unchanged => (),
                }
            }
        }
        check(
            !failed,
            "Pull request read failed. Check watch status and gh access",
        )?;
        Ok(total)
    }

    /// Keep local subscriptions current without blocking the Actions poller.
    pub fn monitor_reviews(&self) {
        let store = self.clone();
        std::thread::spawn(move || {
            for _ in 0..u32::MAX {
                if matches!(store.poll_reviews(false), Err(crate::Error::Incompatible)) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(10));
            }
        });
    }
}

enum Outcome {
    Failed,
    Updated,
    Unchanged,
}

fn record(db: &Connection, id: i64, revision: &str, result: Option<&Reading>) -> Result<Outcome> {
    let saved = db
        .query_row(
            "SELECT thread,url,snapshot,rounds FROM github_watches WHERE id=? AND stopped IS NULL",
            [id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, u32>(3)?,
                ))
            },
        )
        .optional()?;
    let Some((thread, url, raw, rounds)) = saved else {
        return Ok(Outcome::Unchanged);
    };
    let old: Snapshot = serde_json::from_str(&raw)?;
    let Some(reading) = result.filter(|r| r.snapshot.viewer == old.viewer) else {
        db.execute(
            "UPDATE github_watches SET failures=failures+1,next_poll=unixepoch()+120,
            stopped=CASE WHEN failures>=7 THEN '8 failed reads' END WHERE id=?",
            [id],
        )?;
        return Ok(Outcome::Failed);
    };
    let current = links::link_revision(db, thread, &url)?;
    if matches!(current,links::Revision::Current(ref value) if value == revision) {
        refresh(db, thread, &url, reading)?;
    }
    advance(db, id, rounds, reading, &old)
}

fn advance(
    db: &Connection,
    id: i64,
    rounds: u32,
    reading: &Reading,
    old: &Snapshot,
) -> Result<Outcome> {
    let mut snapshot = reading.snapshot.clone();
    snapshot.conflict = snapshot.conflict.or(old.conflict);
    let (mut changes, only_comments) = snapshot.changes(old);
    let rounds = match (only_comments, changes.is_empty()) {
        (true, _) => rounds.saturating_add(1),
        (false, true) => rounds,
        (false, false) => 0,
    };
    let stopped = match reading.status {
        "closed" | "merged" => {
            changes = vec![format!("Pull request {}", reading.status)];
            Some(reading.status)
        }
        _ if rounds >= 10 => {
            changes.push("Watch stopped after 10 discussion updates".into());
            Some("10 discussion updates")
        }
        _ => None,
    };
    db.execute("UPDATE github_watches SET snapshot=?,failures=0,rounds=?,partial=?,next_poll=unixepoch()+120,
        stopped=? WHERE id=?",params![serde_json::to_string(&snapshot)?,rounds,snapshot.partial,stopped,id])?;
    if changes.is_empty() {
        return Ok(Outcome::Unchanged);
    }
    db.execute(
        "INSERT INTO github_review_events(watch,head,notice) VALUES(?,?,?)",
        params![id, snapshot.head, changes.join(" · ")],
    )?;
    db.execute(
        "DELETE FROM github_review_events WHERE watch=?1 AND delivered AND id NOT IN
            (SELECT id FROM github_review_events WHERE watch=?1 ORDER BY id DESC LIMIT 50)",
        [id],
    )?;
    Ok(Outcome::Updated)
}
