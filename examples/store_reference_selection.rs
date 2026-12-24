//! Offline picker changes. Only the isolated Rust store sees SQLite.
use anyhow::{Context, Result, bail, ensure};
use omarchycode::{Profile, Store, Target};
use rusqlite::{Connection, functions::FunctionFlags, types::ValueRef};
use std::{fmt::Write, io::Write as _};

const NAME: &str = "Café 工作";

fn seed(store: &Store) -> Result<Connection> {
    store.add_profile(Profile {
        name: NAME.into(),
        command: "codex".into(),
        args: vec!["exec".into()],
        home: None,
        usage_file: None,
        usage_account: None,
    })?;
    let db = Connection::open(store.directory().join("state.db"))?;
    db.create_scalar_function("reusable", 1, FunctionFlags::SQLITE_UTF8, |ctx| {
        Ok(ctx
            .get_raw(0)
            .as_str()
            .is_ok_and(|text| omarchycode::validate_body(text).is_ok()))
    })?;
    db.execute_batch(
        "INSERT INTO projects(id,name,roots) VALUES(3,'Fixture','[]');
         INSERT INTO threads(id,project,title,provider) VALUES
         (61,3,'Blank','Claude'),(62,3,'Saved','Claude');
         INSERT INTO thread_models VALUES(61,'old'),(62,'source');
         INSERT INTO thread_effort VALUES(61,'low'),(62,'high');
         INSERT INTO thread_speed VALUES(61,'fast'),(62,'fast');
         INSERT INTO thread_folders VALUES(62,'sub');
         INSERT INTO messages VALUES(101,62,'user','你好',NULL),(102,62,'assistant','reply',NULL);
         INSERT INTO prompt_models VALUES(101,'Claude','source','high');
         INSERT INTO message_citations VALUES(102,'quoted');
         INSERT INTO attachments VALUES(1,101,'file','tiny','text/plain',2,X'6f6b');
         UPDATE messages SET body='revised' WHERE id=102;",
    )?;
    Ok(db)
}

fn snapshot(db: &Connection, out: &mut String, label: &str) -> Result<()> {
    writeln!(out, "@{label}")?;
    for table in [
        "threads",
        "thread_models",
        "thread_effort",
        "thread_speed",
        "thread_folders",
        "messages",
        "message_versions",
        "context_versions",
        "conversation_branches",
        "provider_transfers",
        "transfer_details",
        "prompt_models",
        "message_citations",
        "attachments",
        "prompts",
    ] {
        let mut stmt = db.prepare(&format!("SELECT * FROM {table} ORDER BY 1 LIMIT 17"))?;
        let width = stmt.column_count();
        ensure!(width <= 8);
        let mut rows = stmt.query([])?;
        for _ in 0..16 {
            let Some(row) = rows.next()? else { break };
            write!(out, "{table}")?;
            for column in 0..width {
                match row.get_ref(column)? {
                    ValueRef::Text(s) => {
                        write!(out, " {}", serde_json::to_string(std::str::from_utf8(s)?)?)?;
                    }
                    ValueRef::Integer(n) => write!(out, " {n}")?,
                    ValueRef::Null => write!(out, " ~")?,
                    ValueRef::Blob(b"ok") => write!(out, " 0x6f6b")?,
                    _ => bail!("unexpected fixture cell"),
                }
            }
            writeln!(out)?;
        }
        ensure!(rows.next()?.is_none());
    }
    Ok(())
}

fn choose(store: &Store, id: i64, name: &str) -> omarchycode::Result<i64> {
    let target = Target {
        project: 3,
        thread: Some(id),
        parent: None,
    };
    store.configure_model(target, name, None, None)
}

fn main() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let db = seed(&store)?;
    let mut out = String::new();
    snapshot(&db, &mut out, "seed")?;
    store.set_enabled(NAME, false)?;
    for id in [61, 62] {
        let error = choose(&store, id, NAME).err().context("hidden choice")?;
        writeln!(out, "!{error}")?;
    }
    store.set_enabled(NAME, true)?;
    let error = choose(&store, 62, NAME).err().context("in-place switch")?;
    writeln!(out, "!{error}")?;
    ensure!(choose(&store, 61, NAME)? == 61);
    snapshot(&db, &mut out, "custom")?;
    ensure!(choose(&store, 61, "Codex")? == 61);
    snapshot(&db, &mut out, "builtin")?;
    let branch = store.handoff(62, "Claude", NAME, (None, None))?;
    ensure!(branch == 63);
    snapshot(&db, &mut out, "fork")?;
    ensure!(store.handoff(branch, NAME, "Codex", (None, None))? == branch);
    snapshot(&db, &mut out, "move")?;
    ensure!(store.handoff(branch, "Codex", "Claude", (None, None))? == branch);
    snapshot(&db, &mut out, "return")?;
    std::io::stdout().lock().write_all(out.as_bytes())?;
    Ok(())
}
