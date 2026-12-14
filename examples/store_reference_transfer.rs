//! Capture the first text request on a Rust handoff with an offline echo.
use anyhow::{Result, ensure};
use omarchycode::Store;
use rusqlite::{Connection, functions::FunctionFlags, params};
use std::{fs, io::Write, os::unix::fs::symlink, sync::atomic::AtomicBool};

const PROMPT: &str = "new request π\nsecond line";

fn history(store: &Store, case: &str) -> Result<(Connection, i64)> {
    let project = store.project("Fixture", &[".".into()])?;
    let other = store.thread(project, "Codex", None)?;
    let id = store.thread(project, "Codex", None)?;
    let mut db = Connection::open(store.directory().join("state.db"))?;
    db.create_scalar_function("reusable", 1, FunctionFlags::SQLITE_UTF8, |ctx| {
        Ok(ctx
            .get_raw(0)
            .as_str()
            .is_ok_and(|text| omarchycode::validate_body(text).is_ok()))
    })?;
    let tx = db.transaction()?;
    tx.execute(
        "INSERT INTO messages(thread,role,body) VALUES(?,'user','other thread')",
        [other],
    )?;
    for i in 2..=46 {
        let role = if i % 7 == 0 || case == "errors" {
            "error"
        } else if i % 2 == 0 {
            "assistant"
        } else {
            "user"
        };
        let tail = if case == "oversize" && i == 46 {
            "🦀".repeat(40_000)
        } else {
            "猫".repeat(if case == "bytes" { 1100 } else { 3 })
        };
        tx.execute(
            "INSERT INTO messages(thread,role,body) VALUES(?,?,?)",
            params![id, role, format!("turn {i}\n{tail}")],
        )?;
    }
    tx.execute(
        "INSERT INTO attachments VALUES(1,?,'file','report','text/plain',2,X'6f6b')",
        [tx.last_insert_rowid()],
    )?;
    tx.commit()?;
    Ok((db, id))
}

fn capture(case: &str) -> Result<serde_json::Value> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let echo = store.directory().join("claude");
    symlink("/bin/cat", &echo)?;
    let profiles = serde_json::json!([
        {"name": "Claude", "command": echo},
        {"name": "Codex", "command": "/bin/false"}
    ]);
    fs::write(
        store.directory().join("providers.json"),
        serde_json::to_vec(&profiles)?,
    )?;
    let (db, source) = history(&store, case)?;
    let branch = store.handoff(source, "Codex", "Claude", (None, None))?;
    ensure!(branch != source);
    store.run(branch, PROMPT, &AtomicBool::new(false), |_| {})?;
    let request: String = db.query_row(
        "SELECT body FROM messages WHERE thread=? AND role='assistant' ORDER BY id DESC LIMIT 1",
        [branch],
        |row| row.get(0),
    )?;
    ensure!(request.ends_with(PROMPT));
    let counts = db.query_row(
        "SELECT shared_messages,shared_bytes,shared_files
         FROM transfer_details d JOIN messages m ON m.id=d.message WHERE m.thread=?",
        [branch],
        |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        },
    )?;
    Ok(serde_json::json!([case, counts, request]))
}

fn main() -> Result<()> {
    let mut output = std::io::stdout().lock();
    for case in ["rows", "bytes", "oversize", "errors"] {
        serde_json::to_writer(&mut output, &capture(case)?)?;
        writeln!(output)?;
    }
    Ok(())
}
