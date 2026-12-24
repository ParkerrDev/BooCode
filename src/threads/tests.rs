use super::{Facts, Mark, Moved, remove::Removal};
use crate::{Result, Store};
use rusqlite::params;

fn store(dir: &tempfile::TempDir) -> Result<Store> {
    std::fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Echo","command":"cat","args":[]}]"#,
    )?;
    Store::at(dir.path())
}

fn facts(store: &Store, id: i64) -> Result<Facts> {
    let mut all = store.sidebar()?.threads;
    all.remove(&id)
        .ok_or_else(|| crate::Error::Invalid(format!("No facts for {id}")))
}

/// A prompt and its reply, as a finished turn leaves them.
fn turn(store: &Store, thread: i64, status: &str) -> Result<i64> {
    store.write(|db| {
        db.execute("UPDATE threads SET status='running' WHERE id=?", [thread])?;
        db.execute(
            "INSERT INTO messages(thread,role,body) VALUES(?,'user','go')",
            [thread],
        )?;
        crate::work::start(db, thread, db.last_insert_rowid())?;
        db.execute(
            "INSERT INTO messages(thread,role,body) VALUES(?,'assistant','done')",
            [thread],
        )?;
        let reply = db.last_insert_rowid();
        db.execute(
            "UPDATE threads SET status=? WHERE id=?",
            params![status, thread],
        )?;
        Ok(reply)
    })
}

#[test]
fn a_finished_turn_is_unread_until_the_thread_is_opened() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let id = store.thread(1, "Echo", None)?;
    let new = Facts {
        blank: true,
        ..Facts::default()
    };
    assert_eq!(facts(&store, id)?, new);
    turn(&store, id, "idle")?;
    let after = facts(&store, id)?;
    assert!(after.unread && after.replied && after.started.is_some() && after.active.is_some());
    store.mark_thread(id, Mark::Unread(false))?;
    assert!(!facts(&store, id)?.unread);
    store.mark_thread(id, Mark::Unread(true))?;
    assert!(facts(&store, id)?.unread);
    // The user stopped this one, so there is nothing to catch up on.
    turn(&store, id, "stopped")?;
    assert!(!facts(&store, id)?.unread);
    Ok(())
}

#[test]
fn marks_follow_t3_and_undo_restores_the_exact_place() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let id = store.thread(1, "Echo", None)?;
    store.mark_thread(id, Mark::Pin(true))?;
    let old = store.mark_thread(id, Mark::Settle(true))?;
    let settled = facts(&store, id)?;
    assert!(settled.settled.is_some() && settled.pinned.is_none());
    store.restore_thread(id, &old)?;
    let back = facts(&store, id)?;
    assert!(back.settled.is_none() && back.pinned.is_some());

    store.mark_thread(id, Mark::Snooze(None))?;
    assert!(facts(&store, id)?.asleep(i64::MAX));
    assert!(store.mark_thread(id, Mark::Snooze(Some(5))).is_err());
    turn(&store, id, "idle")?;
    assert!(facts(&store, id)?.snoozed.is_none());
    store.mark_thread(id, Mark::Archive(true))?;
    turn(&store, id, "idle")?;
    assert!(facts(&store, id)?.archived.is_none());
    Ok(())
}

#[test]
fn a_running_thread_cannot_be_archived_moved_or_deleted() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let id = store.thread(1, "Echo", None)?;
    let folder = tempfile::tempdir()?;
    let root = folder.path().display().to_string();
    let other = store.project("Other", &[root])?;
    store.change("UPDATE threads SET status='running' WHERE id=?", [id])?;
    assert!(store.mark_thread(id, Mark::Archive(true)).is_err());
    assert_eq!(store.move_thread(id, other)?, Moved::WhenDone);
    assert_eq!(store.thread_by_id(id)?.project, 1);
    assert!(store.delete_thread(id).is_err());
    assert!(store.removal(id)?.running);
    store.change("UPDATE threads SET status='idle' WHERE id=?", [id])?;
    // Another process holds the thread for its turn.
    let guard = store.lock(id)?;
    assert!(store.delete_thread(id).is_err());
    assert!(store.move_thread(id, 1).is_err());
    drop(guard);
    // The move asked for during the turn happened when it ended.
    assert_eq!(store.thread_by_id(id)?.project, other);
    let side = store.thread(other, "Echo", Some(id))?;
    store.change("UPDATE threads SET status='running' WHERE id=?", [side])?;
    assert_eq!(store.move_thread(id, 1)?, Moved::WhenDone);
    assert!(store.move_thread(side, 1).is_err());
    store.change("UPDATE threads SET status='idle' WHERE id=?", [side])?;
    for thread in [id, side] {
        assert_eq!(store.thread_by_id(thread)?.project, 1);
    }
    assert_eq!(store.move_thread(id, other)?, Moved::Now);
    Ok(())
}

#[test]
fn deleting_takes_the_thread_and_leaves_its_neighbours() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let id = store.thread(1, "Echo", None)?;
    let reply = turn(&store, id, "idle")?;
    store.revise_if_unchanged(reply, 0, Some("edited"))?;
    let child = store.thread(1, "Echo", Some(id))?;
    turn(&store, child, "idle")?;
    let fork = store.branch(reply, None, None, false)?.thread;
    let merged = store.snapshot_branch(child, Some(id))?.thread;
    store.save_layout(&[id, child])?;
    store.change(
        "INSERT INTO github_links VALUES(?,'https://github.com/octo/app/pull/3','Fix')",
        [id],
    )?;
    let expected = Removal {
        running: false,
        messages: 2,
        side: 1,
        changes: 0,
    };
    assert_eq!(store.removal(id)?, expected);
    store.delete_thread(id)?;
    assert!(store.thread_by_id(id).is_err());
    assert!(store.delete_thread(id).is_err());
    assert_eq!(store.layout()?, [child]);
    assert_eq!(store.thread_by_id(child)?.parent, None);
    for kept in [child, fork, merged] {
        assert!(!store.messages(kept)?.is_empty(), "lost {kept}");
    }
    let db = store.db()?;
    let left: i64 = db.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
        r.get(0)
    })?;
    assert_eq!(left, 0);
    Ok(())
}

#[test]
fn a_deleted_number_is_never_given_to_a_new_thread() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let first = store.thread(1, "Echo", None)?;
    store.delete_thread(first)?;
    let second = store.thread(1, "Echo", None)?;
    assert!(second > first, "{second} reuses {first}");
    Ok(())
}

/// A table added later that points at threads or messages must either follow
/// them on delete or be named in the delete itself.
#[test]
fn every_reference_to_a_thread_is_handled_by_delete() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let db = store.db()?;
    let mut query = db.prepare(
        "SELECT m.name,f.\"table\" FROM sqlite_schema m, pragma_foreign_key_list(m.name) f
         WHERE m.type='table' AND f.\"table\" IN ('threads','messages','handoffs','recovery_turns','count_evidence')
          AND f.on_delete NOT IN ('CASCADE','SET NULL')",
    )?;
    let rows = query
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    assert!(rows.len() > 10);
    for (table, target) in rows {
        let named = super::remove::STEPS.iter().any(|sql| {
            sql.contains(&format!("DELETE FROM {table} "))
                || sql.contains(&format!("UPDATE {table} "))
        });
        assert!(named, "{table} references {target} and delete ignores it");
    }
    Ok(())
}

#[test]
fn titles_groups_and_project_pins_are_saved() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let id = store.thread(1, "Echo", None)?;
    store.rename_thread(id, "  Parser work ")?;
    assert_eq!(store.thread_by_id(id)?.title, "Parser work");
    assert!(store.rename_thread(id, " ").is_err());
    assert!(store.rename_thread(id, "a\nb").is_err());
    store.group_thread(id, Some("Fixes"))?;
    assert_eq!(store.groups()?.get(&id).map(String::as_str), Some("Fixes"));
    store.group_thread(id, None)?;
    assert!(store.groups()?.is_empty());
    store.pin_project(1, true)?;
    assert!(store.sidebar()?.pins.contains_key(&1));
    store.pin_project(1, false)?;
    assert!(store.sidebar()?.pins.is_empty());
    Ok(())
}

#[test]
fn t3_places_are_adopted_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let id = store.thread(1, "Echo", None)?;
    let state = r#"{"pinnedAt":"2026-01-02T03:04:05.000Z","snoozedUntil":"9999-12-31T23:59:59.000Z","snoozedAt":"2026-01-02T03:04:05.000Z"}"#;
    store.change(
        "INSERT INTO t3_thread_state VALUES(?,?)",
        params![id, state],
    )?;
    store.write(super::adopt_t3)?;
    let seen = facts(&store, id)?;
    assert!(seen.pinned.is_some() && seen.snoozed.is_some() && seen.wake.is_none());
    store.mark_thread(id, Mark::Pin(false))?;
    store.write(super::adopt_t3)?;
    assert!(facts(&store, id)?.pinned.is_none());
    Ok(())
}

#[test]
fn a_checkout_and_a_linked_worktree_name_their_branch() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let main = dir.path().join("main");
    let linked = dir.path().join("linked");
    let git = main.join(".git/worktrees/linked");
    std::fs::create_dir_all(&git)?;
    std::fs::create_dir_all(&linked)?;
    std::fs::write(main.join(".git/HEAD"), "ref: refs/heads/master\n")?;
    std::fs::write(git.join("HEAD"), "ref: refs/heads/fix/parser\n")?;
    std::fs::write(linked.join(".git"), format!("gitdir: {}\n", git.display()))?;
    let place = super::Place::of(&main.join("."));
    assert_eq!(
        place.map(|p| (p.branch, p.worktree)),
        Some(("master".into(), false))
    );
    let place = super::Place::of(&linked);
    assert_eq!(
        place.map(|p| (p.branch, p.worktree)),
        Some(("fix/parser".into(), true))
    );
    Ok(())
}

#[test]
fn removing_a_project_takes_its_threads_and_leaves_the_others() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let folder = tempfile::tempdir()?;
    let other = store.project("Other", &[folder.path().display().to_string()])?;
    let kept = store.thread(1, "Echo", None)?;
    let gone = store.thread(other, "Echo", None)?;
    turn(&store, gone, "idle")?;
    store.pin_project(other, true)?;
    store.change("UPDATE threads SET status='running' WHERE id=?", [gone])?;
    assert_eq!(store.project_removal(other)?.running, 1);
    assert!(store.remove_project(other).is_err());
    store.change("UPDATE threads SET status='idle' WHERE id=?", [gone])?;
    assert_eq!(store.project_removal(other)?.threads, 1);
    store.remove_project(other)?;
    let now = store.snapshot()?;
    assert_eq!(now.projects.iter().map(|p| p.id).collect::<Vec<_>>(), [1]);
    assert_eq!(now.threads.iter().map(|t| t.id).collect::<Vec<_>>(), [kept]);
    assert!(store.remove_project(1).is_err(), "the last one stays");
    assert!(store.project_removal(other).is_err());
    assert!(folder.path().is_dir());
    Ok(())
}

#[test]
fn only_projects_without_threads_are_cleared() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let folder = tempfile::tempdir()?;
    let mut ids = Vec::new();
    for name in ["Used", "Pinned", "Empty", "Open"] {
        let root = folder.path().join(name);
        std::fs::create_dir(&root)?;
        ids.push(store.project(name, &[root.display().to_string()])?);
    }
    let [used, pinned, _, open] = ids[..] else {
        return Err(crate::Error::Invalid("projects".into()));
    };
    store.thread(used, "Echo", None)?;
    store.pin_project(pinned, true)?;
    // The first project of a new workspace is empty too.
    assert_eq!(store.remove_empty_projects(open)?, 2);
    let left: Vec<_> = store.snapshot()?.projects.iter().map(|p| p.id).collect();
    assert_eq!(left, [used, pinned, open]);
    Ok(())
}

/// A table added later that points at projects must follow them on delete or
/// be named in the removal.
#[test]
fn every_reference_to_a_project_is_handled_by_removal() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let db = store.db()?;
    let mut query = db.prepare(
        "SELECT m.name FROM sqlite_schema m, pragma_foreign_key_list(m.name) f
         WHERE m.type='table' AND f.\"table\" IN ('projects','ci_repos','recovery_roots')
          AND f.on_delete NOT IN ('CASCADE','SET NULL') AND m.name<>'threads'",
    )?;
    let rows = query
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    assert!(rows.len() > 4);
    for table in rows {
        let named = super::projects::STEPS
            .iter()
            .any(|sql| sql.contains(&format!("DELETE FROM {table} ")));
        assert!(named, "{table} references projects and removal ignores it");
    }
    Ok(())
}
