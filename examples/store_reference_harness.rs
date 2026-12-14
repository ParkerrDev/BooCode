//! Freeze launch settings and reply measurements without loading profiles or running agents.
use anyhow::{Context, Result, ensure};
use omarchycode::{FirstRequest, Store};
use rusqlite::Connection;
use std::{env, fmt::Write, fs, path::Path};

fn replies(store: &Store, db: &Connection) -> Result<()> {
    db.execute_batch(
        "INSERT INTO threads(id,project,provider) VALUES
         (1,1,'Claude'),(2,1,'Codex'),(3,1,'OpenCode'),(4,1,'Claude Code');",
    )?;
    let first = |tokens, lean| Some(FirstRequest { tokens, lean });
    let claude = ("claude", 1_800_009_000);
    let zero = store.record_reply((1, "zero"), claude, &[], first(0, true))?;
    store.record_reply((1, "missing"), claude, &[], None)?;
    store.record_reply((2, "other"), ("codex", claude.1), &[], first(42, false))?;
    store.record_reply((1, "cap"), claude, &[], first(u64::MAX, false))?;
    store.record_reply(
        (3, "other launch"),
        ("opencode", claude.1),
        &[],
        first(0, false),
    )?;
    store.record_reply((4, "custom name"), claude, &[], first(17, true))?;
    store.edit(zero, "edited")?;
    let failed = store.record_reply((1, "failed"), claude, &[], first(99, false))?;
    db.execute("UPDATE messages SET role='error' WHERE id=?", [failed])?;
    Ok(())
}

fn requests(store: &Store, out: &mut String) -> Result<()> {
    for thread in [1, 2, 3, 4, 99] {
        let messages = store.messages(thread)?;
        writeln!(out, "thread {thread}")?;
        for (id, first) in store.first_requests(thread)? {
            let message = messages
                .iter()
                .find(|m| m.id == id)
                .context("missing reply")?;
            writeln!(
                out,
                "{id} {} {} {}",
                message.version,
                first.tokens,
                u8::from(first.lean)
            )?;
        }
    }
    Ok(())
}

fn choices(home: &Path, out: &mut String) -> Result<()> {
    let store = Store::at(home)?;
    for (command, lean) in store.harness_modes()? {
        ensure!(store.harness_lean(&command)? == lean);
        writeln!(out, "{command:?} {}", u8::from(lean))?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let home = std::path::PathBuf::from(args.next().context("expected new fixture path")?);
    ensure!(!home.try_exists()?, "expected a disposable store");
    let store = Store::at(&home)?;
    let db = Connection::open(home.join("state.db"))?;
    replies(&store, &db)?;
    let mut out = String::new();
    choices(&home, &mut out)?;
    for (command, lean) in [
        ("codex", false),
        ("claude", true),
        ("codex", true),
        ("codex", true),
        ("claude", false),
    ] {
        store.set_harness_lean(command, lean)?;
        choices(&home, &mut out)?;
    }
    for alias in [
        "Codex",
        "Claude",
        "Claude Code",
        "claude-code",
        "CODEX",
        "codex ",
        "/bin/codex",
        "grok",
        "",
    ] {
        ensure!(!store.harness_lean(alias)?);
        let error = store
            .set_harness_lean(alias, true)
            .err()
            .context("accepted alias")?;
        writeln!(out, "{alias:?} {error}")?;
    }
    requests(&Store::at(&home)?, &mut out)?;
    fs::write(home.join("cases.txt"), out)?;
    let busy: i64 = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
    ensure!(busy == 0, "incomplete checkpoint");
    Ok(())
}
