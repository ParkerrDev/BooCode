//! Drive the Rust store on the edited and imported fixture. Only temporary
//! checkpoints are SQLite. The frozen deltas are derived by the KTB1 importer.
#[path = "creation.rs"]
mod creation;
#[path = "drafts.rs"]
mod drafts;
#[path = "panes.rs"]
mod panes;
#[path = "turns.rs"]
mod turns;

use super::{connect, message_table};
use anyhow::{Context, Result, ensure};
use omarchycode::Store;
use rusqlite::{Connection, params};
use std::{fmt::Write as _, fs, path::Path};

fn setup(store: &Store, db: &Connection) -> Result<(i64, i64)> {
    let fork = store.branch(2, Some(2), Some("fork title"), false)?;
    let first = store.messages(fork.thread)?.first().context("fork")?.id;
    db.execute(
        "INSERT INTO bs_sessions(thread,scope,message,session)
         VALUES(2,'root',2,'new'),(8,'error',7,'old'),(?, 'fork',?,'saved')",
        params![fork.thread, first],
    )?;
    db.execute_batch(
        "INSERT INTO handoff_revisions VALUES(14,2,1);
         INSERT INTO revisions(message,body) SELECT id,body FROM messages WHERE id=13;
         INSERT INTO revisions(message,body) VALUES(1,'   ');",
    )?;
    Ok((fork.thread, first))
}

fn checkpoint(home: &Path, db: &Connection, name: &str) -> Result<()> {
    let busy: i64 = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
    ensure!(busy == 0, "incomplete checkpoint");
    fs::copy(home.join("state.db"), home.join(name))?;
    Ok(())
}

enum Action {
    Edit(&'static str),
    Undo,
    Redo,
}

type Case = (Action, i64, Option<i64>, bool);

fn cases(fork: i64) -> [Case; 36] {
    use Action::{Edit, Redo, Undo};
    [
        (Undo, 9999, None, false),
        (Redo, 3, Some(42), false),
        (Undo, 3, None, false),
        (Edit(""), 2, Some(0), false),
        (Undo, 2, Some(-1), false),
        (Redo, 2, None, false),
        (Undo, 2, Some(2), true),
        (Undo, 2, Some(2), false),
        (Redo, 2, Some(2), false),
        (Edit("stale"), 2, Some(2), false),
        (Undo, 60, None, true),
        (Undo, 2, None, true),
        (Undo, 2, Some(4), false),
        (Redo, 2, Some(4), true),
        (Edit("\u{3000}"), 2, Some(5), false),
        (Redo, 60, Some(2), true),
        (Redo, 2, None, true),
        (Redo, 2, Some(6), false),
        (Edit("  final title\t\nbody  "), 2, Some(6), false),
        (Undo, 2, Some(6), true),
        (Undo, 2, Some(7), true),
        (Edit("  new path 😀\r\nnext"), 2, Some(8), true),
        (Redo, 2, Some(9), false),
        (Edit("stale"), 2, Some(8), false),
        (Undo, 116, Some(2), true),
        (Redo, 116, None, true),
        (Undo, 7, Some(1), true),
        (Undo, fork, Some(1), true),
        (Redo, fork, Some(2), true),
        (Edit("fork only"), fork, Some(3), true),
        (Undo, 13, Some(0), true),
        (Redo, 13, Some(0), true),
        (Undo, 1, Some(0), true),
        (Edit("zero version"), 1, Some(0), false),
        (Edit("a\0b"), 60, Some(3), false),
        (Edit("from zero"), 9, Some(0), true),
    ]
}

fn call(store: &Store, case: Case, calls: &mut String) -> Result<bool> {
    let (action, id, version, accepted) = case;
    let (op, text, result) = match action {
        Action::Edit(body) => {
            let v = version.context("conditional edit requires a version")?;
            ("edit", body, store.revise_if_unchanged(id, v, Some(body)))
        }
        Action::Undo => {
            let result = match version {
                Some(v) => store.revise_if_unchanged(id, v, None),
                None => store.undo(id),
            };
            ("undo", "", result)
        }
        Action::Redo => ("redo", "", store.redo(id, version)),
    };
    ensure!(result.is_ok() == accepted, "{op} {id} returned {result:?}");
    write!(calls, "{op} {id}")?;
    if let Some(v) = version {
        write!(calls, " {v}")?;
    }
    calls.push('\t');
    for byte in text.bytes() {
        write!(calls, "{byte:02x}")?;
    }
    match result {
        Ok(()) => writeln!(calls, "\tok")?,
        Err(error) => writeln!(calls, "\t{error}")?,
    }
    Ok(accepted)
}

pub(super) fn freeze(store: &Store, out: &Path) -> Result<()> {
    let home = store.directory();
    let db = connect(home)?;
    checkpoint(home, &db, "inserted.db")?;
    let (thread, fork) = setup(store, &db)?;
    checkpoint(home, &db, "revision-00.db")?;
    let mut calls = String::new();
    for (i, case) in cases(fork).into_iter().enumerate() {
        let version = || db.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0));
        let before = version()?;
        if call(store, case, &mut calls)? {
            let index = i.checked_add(1).context("case index")?;
            checkpoint(home, &db, &format!("revision-{index:02}.db"))?;
        } else {
            ensure!(before == version()?, "rejected write committed");
        }
    }
    fs::write(out.join("revisions.txt"), calls)?;
    for id in [2, thread] {
        fs::write(
            out.join(format!("revised-{id}.out")),
            message_table(&store.messages(id)?)?,
        )?;
    }
    // Keep desktop writes independent of edit, import and fork history.
    let desktop = super::fixture(&home.join("desktop"))?;
    panes::freeze(&desktop, out)?;
    creation::freeze(&desktop, out)?;
    turns::freeze(&home.join("turns"), out)?;
    drafts::freeze(&super::fixture(&home.join("saves"))?)
}
