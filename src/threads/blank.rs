//! Threads nobody ever wrote in. Choosing a model starts one, so most of them
//! are left behind by a change of mind.
use crate::{Result, Store};
use rusqlite::Connection;
use std::{
    collections::BTreeSet,
    path::Path,
    time::{Duration, SystemTime},
};

/// A thread with nothing in it that anybody could miss.
const BLANK: &str = "SELECT t.id FROM threads t WHERE t.status='idle' AND t.title='New thread'
 AND t.source IS NULL AND t.parent IS NULL
 AND NOT EXISTS(SELECT 1 FROM messages WHERE thread=t.id)
 AND NOT EXISTS(SELECT 1 FROM threads c WHERE c.parent=t.id)
 AND NOT EXISTS(SELECT 1 FROM activity WHERE thread=t.id)
 AND NOT EXISTS(SELECT 1 FROM thread_events WHERE thread=t.id)
 AND NOT EXISTS(SELECT 1 FROM live_turns WHERE thread=t.id)
 AND NOT EXISTS(SELECT 1 FROM github_links WHERE thread=t.id)
 AND NOT EXISTS(SELECT 1 FROM t3_work WHERE thread=t.id OR child=t.id)
 AND NOT EXISTS(SELECT 1 FROM t3_schedules WHERE thread=t.id)
 AND NOT EXISTS(SELECT 1 FROM conversation_branches WHERE thread=t.id OR root=t.id OR origin=t.id)";
/// Window files a client may hold.
const SLOTS: u8 = 16;
/// How long a thread stays blank before a sweep may take it. An agent or the
/// terminal may have made it a moment ago and be about to write.
const REST: Duration = Duration::from_hours(1);
/// Values read from one window file before giving up on it.
const VALUES: usize = 1_000_000;

fn blank(db: &Connection) -> Result<BTreeSet<i64>> {
    Ok(db
        .prepare(BLANK)?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

/// Every thread a saved window names. `None` when the file cannot be read whole.
fn named(path: &Path) -> Option<BTreeSet<i64>> {
    let saved: Option<serde_json::Value> = crate::session::read(path).ok()?;
    let mut found = BTreeSet::new();
    let mut left: Vec<serde_json::Value> = saved.into_iter().collect();
    for _ in 0..VALUES {
        let Some(value) = left.pop() else {
            return Some(found);
        };
        match value {
            serde_json::Value::Array(items) => left.extend(items),
            serde_json::Value::Object(fields) => {
                found.extend(fields.get("thread").and_then(serde_json::Value::as_i64));
                left.extend(fields.into_iter().map(|(_, v)| v));
            }
            _ => (),
        }
    }
    None
}

/// The blank threads an earlier sweep noted, and how long ago that was.
fn noted(note: &Path, now: SystemTime) -> Option<(Duration, BTreeSet<i64>)> {
    let age = now
        .duration_since(std::fs::metadata(note).ok()?.modified().ok()?)
        .ok()?;
    let ids = serde_json::from_slice(&std::fs::read(note).ok()?).ok()?;
    Some((age, ids))
}

impl Store {
    /// Drop a thread that was started and never written in. False when it holds
    /// anything, which leaves it as it is.
    /// # Errors
    /// Returns storage errors.
    pub fn discard_blank(&self, thread: i64) -> Result<bool> {
        // Whoever holds the lock is starting a turn in it.
        let Ok(_guard) = self.lock(thread) else {
            return Ok(false);
        };
        // Open in a terminal, or written in there.
        if self.kept_threads()?.contains(&thread) {
            return Ok(false);
        }
        self.write(|db| {
            let empty = blank(db)?.contains(&thread);
            if empty {
                super::remove::remove(db, thread)?;
            }
            Ok(empty)
        })
    }

    /// Drop every thread that stayed blank since an earlier sweep and that no
    /// saved window shows or keeps a draft for.
    /// # Errors
    /// Returns storage errors.
    pub fn discard_blanks(&self) -> Result<usize> {
        self.sweep(SystemTime::now())
    }

    fn sweep(&self, now: SystemTime) -> Result<usize> {
        let note = self.directory().join("blank-threads.json");
        let empty = blank(&self.db()?)?;
        let earlier = noted(&note, now);
        if earlier.as_ref().is_some_and(|(age, _)| *age < REST) {
            return Ok(0);
        }
        std::fs::write(&note, serde_json::to_vec(&empty)?)?;
        let Some((_, before)) = earlier else {
            return Ok(0);
        };
        let mut kept = self.kept_threads()?;
        for client in ["desktop", "terminal"] {
            for slot in 1..=SLOTS {
                let file = self.directory().join(format!("{client}-{slot}.json"));
                // A window that cannot be read may hold a draft for any of them.
                let Some(found) = named(&file) else {
                    return Ok(0);
                };
                kept.extend(found);
            }
        }
        let mut gone = 0_usize;
        for thread in empty.intersection(&before).filter(|t| !kept.contains(t)) {
            gone = gone.saturating_add(usize::from(self.discard_blank(*thread)?));
        }
        Ok(gone)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Client, Result, Session, Store};
    use serde_json::json;
    use std::time::SystemTime;

    fn store(dir: &tempfile::TempDir) -> Result<Store> {
        std::fs::write(
            dir.path().join("providers.json"),
            r#"[{"name":"Echo","command":"cat","args":[]}]"#,
        )?;
        Store::at(dir.path())
    }

    #[test]
    fn a_thread_goes_only_while_nothing_was_said_in_it() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = store(&dir)?;
        let empty = store.thread(1, "Echo", None)?;
        let named = store.thread(1, "Echo", None)?;
        store.rename_thread(named, "Plan the trip")?;
        let parent = store.thread(1, "Echo", None)?;
        let child = store.thread(1, "Echo", Some(parent))?;
        assert!(store.discard_blank(empty)?);
        assert!(store.thread_deleted(empty)?);
        for id in [named, parent, child] {
            assert!(!store.discard_blank(id)?);
            assert!(!store.thread_deleted(id)?);
        }
        assert!(!store.discard_blank(9_999)?);
        Ok(())
    }

    #[test]
    fn a_sweep_leaves_what_a_window_still_holds() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = store(&dir)?;
        let open = store.thread(1, "Echo", None)?;
        let parked = store.thread(1, "Echo", None)?;
        let left = store.thread(1, "Echo", None)?;
        let window = Session::reserve(&store, Client::Desktop)?;
        window.save(&json!({
            "open": [{"target": {"project": 1, "thread": open}}],
            "parked": [{"target": {"project": 1, "thread": parked}, "draft": "Later"}],
        }))?;
        let later = SystemTime::now() + super::REST * 2;
        assert_eq!(store.discard_blanks()?, 0);
        assert_eq!(store.discard_blanks()?, 0);
        let fresh = store.thread(1, "Echo", None)?;
        assert_eq!(store.sweep(later)?, 1);
        assert!(!store.thread_deleted(fresh)?);
        assert!(store.thread_deleted(left)?);
        assert!(!store.thread_deleted(open)? && !store.thread_deleted(parked)?);
        std::fs::write(dir.path().join("desktop-2.json"), "{")?;
        let other = store.thread(1, "Echo", None)?;
        assert_eq!(store.sweep(later)?, 0);
        assert_eq!(store.sweep(later)?, 0);
        assert!(!store.thread_deleted(other)?);
        Ok(())
    }
}
