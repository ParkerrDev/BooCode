//! Freeze the actual Rust start and finish commits. Only an offline echo
//! and a fixed failing executable are available in this disposable store.
use super::checkpoint;
use crate::{connect, fixture};
use anyhow::{Context, Result, ensure};
use omarchycode::Store;
use rusqlite::Connection;
use std::{fmt::Write as _, fs, os::unix::fs::symlink, path::Path, sync::atomic::AtomicBool};

fn prepare(home: &Path) -> Result<Store> {
    let store = fixture(home)?;
    let echo = store.directory().join("claude");
    symlink("/bin/cat", &echo)?;
    let profiles = serde_json::json!([
        {"name": "Claude", "command": echo},
        {"name": "Codex", "command": "/bin/false"}
    ]);
    fs::write(home.join("providers.json"), serde_json::to_vec(&profiles)?)?;
    let db = connect(home)?;
    db.execute(
        "UPDATE threads SET status='idle' WHERE status='running'",
        [],
    )?;
    let project = store.project("Turn fixture", &[".".into()])?;
    ensure!(store.thread(project, "Claude", None)? == 61);
    ensure!(store.thread(project, "Codex", None)? == 62);
    let origin = store.thread(project, "Codex", None)?;
    db.execute(
        "INSERT INTO messages(thread,role,body) VALUES(?,'user','old prompt')",
        [origin],
    )?;
    store.edit(db.last_insert_rowid(), "revised prompt")?;
    ensure!(store.handoff(origin, "Codex", "Claude", (None, None))? == 64);
    checkpoint(home, &db, "turn-00.db")?;
    Ok(store)
}

fn rejected(store: &Store, db: &Connection, out: &Path) -> Result<()> {
    let mut errors = String::new();
    let cancel = AtomicBool::new(true);
    let version = || db.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0));
    let before = version()?;
    for (id, body) in [
        (61, ""),
        (61, " \u{2002}"),
        (61, "a\0b"),
        (61, " /brain\n"),
        (61, "/github issue"),
        (9999, "missing"),
    ] {
        let error = store
            .run(id, body, &cancel, |_| {})
            .err()
            .context("accepted invalid prompt")?;
        writeln!(errors, "{id}\t{}\t{error}", crate::text(body)?)?;
    }
    ensure!(before == version()?);
    fs::write(out.join("turn-errors.txt"), errors)?;
    Ok(())
}

fn observe(
    store: &Store,
    db: &Connection,
    index: usize,
    (id, prompt, kind): (i64, &str, &str),
) -> Result<()> {
    let home = store.directory();
    let mut saved = None;
    let cancel = AtomicBool::new(kind == "stopped");
    let start = |_: String| -> Result<()> {
        checkpoint(home, db, &format!("turn-{index:02}.db"))?;
        let busy = store.run(id, "busy", &AtomicBool::new(true), |_| {});
        ensure!(busy.is_err_and(|e| e.to_string() == "Thread already has a running agent"));
        Ok(())
    };
    let result = store.run_notified(
        id,
        prompt,
        &cancel,
        (|key| saved = Some(start(key)), |_| {}),
    );
    saved.context("missing saved callback")??;
    match kind {
        "assistant" => result?,
        "stopped" => ensure!(matches!(result, Err(omarchycode::Error::Stopped))),
        _ => ensure!(result.is_err_and(|e| e.to_string().starts_with("Provider ended"))),
    }
    let next = index.checked_add(1).context("checkpoint index")?;
    checkpoint(home, db, &format!("turn-{next:02}.db"))
}

pub(super) fn freeze(home: &Path, out: &Path) -> Result<()> {
    let store = prepare(home)?;
    let db = connect(home)?;
    rejected(&store, &db, out)?;
    let mut calls = String::new();
    let mut index = 1usize;
    for (id, prompt, kind) in [
        (61, "  First 🦀  \r\nnext line  ", "assistant"),
        (61, "cancel this", "stopped"),
        (61, "  First 🦀  \r\nnext line  ", "assistant"),
        (64, "continue here", "assistant"),
        (62, "fail here", "failed"),
        (61, "interrupted", "stopped"),
    ] {
        observe(&store, &db, index, (id, prompt, kind))?;
        writeln!(calls, "{id}\t{}\t{kind}", crate::text(prompt)?)?;
        index = index.checked_add(2).context("turn index")?;
    }
    // Reopen only the last start checkpoint. The reply never committed there.
    let restart = home.join("restart");
    fs::create_dir(&restart)?;
    fs::copy(home.join("turn-11.db"), restart.join("state.db"))?;
    let reopened = Store::at(&restart)?;
    ensure!(reopened.thread_by_id(61)?.status == "stopped");
    checkpoint(&restart, &connect(&restart)?, "recovered.db")?;
    fs::write(out.join("turns.txt"), calls)?;
    Ok(())
}
