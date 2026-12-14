//! Observe `Store::thread` and every trigger against the synthetic desktop.
use super::checkpoint;
use crate::{connect, thread_table, workspace};
use anyhow::{Context, Result, ensure};
use omarchycode::Store;
use std::{fmt::Write as _, fs, path::Path};

type Case = (i64, &'static str, Option<i64>, bool);

const CASES: &[Case] = &[
    (1, "Codex", None, true),
    (2, "Claude", None, true),
    (9999, "Codex", None, false),
    (1, "Missing", None, false),
    (1, "codex", None, false),
    (1, "ChatGPT", None, false),
    (2, "Claude", Some(2), false),
    (1, "Claude", Some(9999), false),
    (9999, "Codex", Some(2), false),
    (1, "Brainshell", Some(11), true),
    (1, "OpenCode", Some(1), true),
    (1, "Claude", Some(5), true),
    (1, "Codex", Some(7), true),
    (1, "Claude", Some(63), true),
    (2, "Codex", Some(3), true),
];

pub(super) fn freeze(store: &Store, out: &Path) -> Result<()> {
    let home = store.directory();
    let db = connect(home)?;
    db.execute("INSERT INTO disabled(name) VALUES('ChatGPT')", [])?;
    // Give every message in this long thread a version. Only 32 non-error
    // messages from its tail may enter the child's frozen handoff.
    db.execute(
        "INSERT OR IGNORE INTO message_versions SELECT id,3 FROM messages WHERE thread=11",
        [],
    )?;
    checkpoint(home, &db, "creation-00.db")?;
    let mut calls = String::new();
    for (i, &(project, provider, parent, accepted)) in CASES.iter().enumerate() {
        let version = || db.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0));
        let before = version()?;
        let result = store.thread(project, provider, parent);
        ensure!(result.is_ok() == accepted, "{provider} returned {result:?}");
        write!(calls, "thread {project} {provider}")?;
        if let Some(id) = parent {
            write!(calls, " {id}")?;
        }
        match result {
            Ok(id) => {
                writeln!(calls, "\t{id}\tok")?;
                let index = i.checked_add(1).context("case index")?;
                checkpoint(home, &db, &format!("creation-{index:02}.db"))?;
            }
            Err(error) => {
                ensure!(before == version()?, "rejected creation committed");
                writeln!(calls, "\t\t{error}")?;
            }
        }
    }
    fs::write(out.join("creations.txt"), calls)?;
    fs::write(
        out.join("created.out"),
        thread_table(&store.snapshot()?.threads)?,
    )?;
    fs::write(
        out.join("created-grid.out"),
        workspace(store, &[61, 62, 63, 67])?,
    )?;
    Ok(())
}
