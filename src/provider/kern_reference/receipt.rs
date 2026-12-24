//! Freeze the rows written by `Store::finish`, including unsuccessful turns.
use super::{AtomicBool, Error, FIXTURE, Ordering, Output, Path, Result, Store, ensure, env, fs};
use rusqlite::{Connection, types::ValueRef};
use std::io::Write;

#[path = "opencode.rs"]
mod opencode;

const HEAD: &str = "SELECT t.status,m.role,m.body,r.tools,coalesce(i.problems,0),c.tokens,c.lean
    FROM reply_turns r JOIN threads t ON r.thread=t.id JOIN messages m ON r.reply=m.id
    LEFT JOIN turn_issues i ON i.turn=r.turn LEFT JOIN reply_context c ON c.message=m.id
    WHERE t.id=?1";
const TOOLS: &str = "SELECT d.number,a.status,a.title,d.detail
    FROM activity a JOIN tool_details d ON d.activity=a.id
    WHERE a.thread=?1 AND a.kind='tool_call' ORDER BY d.number";
const USAGE: &str = "SELECT u.harness,u.model,u.input,u.cached,u.cache_write,u.output,
    u.reasoning,u.cost_micros FROM reply_usage u JOIN reply_turns r ON u.message=r.reply
    WHERE r.thread=?1 ORDER BY u.model";

fn rows(db: &Connection, thread: i64, sql: &str, out: &mut fs::File) -> Result<usize> {
    let mut stmt = db.prepare(sql)?;
    let columns = stmt.column_count();
    ensure!(columns <= 8);
    let mut rows = stmt.query([thread])?;
    for n in 0..=1024 {
        let Some(row) = rows.next()? else {
            return Ok(n);
        };
        for i in 0..columns {
            if i > 0 {
                write!(out, "|")?;
            }
            match row.get_ref(i)? {
                ValueRef::Null => write!(out, "~")?,
                ValueRef::Integer(v) => write!(out, "{v}")?,
                ValueRef::Text(v) => {
                    let s = std::str::from_utf8(v)?;
                    ensure!(!s.contains(['|', '\n']) && s != "~");
                    write!(out, "{s}")?;
                }
                _ => anyhow::bail!("unexpected receipt field"),
            }
        }
        writeln!(out)?;
    }
    anyhow::bail!("too many receipt rows")
}

fn turn(store: &Store, dest: &Path, profile: &str, case: &str, lean: bool) -> Result<()> {
    let command = profile.to_ascii_lowercase();
    let project = if profile == "Grok" {
        let folder = env::current_dir()?.join(case);
        fs::create_dir(&folder)?;
        store.project(case, &[folder.display().to_string()])?
    } else {
        if profile != "OpenCode" {
            store.set_harness_lean(&command, lean)?;
        }
        1
    };
    let thread = store.thread(project, profile, None)?;
    if profile == "OpenCode" && case == "model" {
        store.set_model(thread, Some("team/unit"))?;
    }
    let prompt = format!("{case} \"π\"\n");
    let cancel = AtomicBool::new(false);
    let result = store.run_notified(
        thread,
        &prompt,
        &cancel,
        (
            |_| {},
            |event| {
                if case == "stopmeta" && matches!(event, Output::Preview(_)) {
                    cancel.store(true, Ordering::Release);
                }
            },
        ),
    );
    match case {
        "stopmeta" => ensure!(matches!(result, Err(Error::Stopped)), "{result:?}"),
        "laterefusal" | "malformed" | "exit" | "pending" | "early" => {
            ensure!(matches!(result, Err(Error::Invalid(_))));
        }
        _ => result?,
    }
    let mode = if lean { "lean" } else { "default" };
    let mut file = fs::File::create_new(dest.join(format!("{command}-{case}-{mode}.out")))?;
    let db = store.db()?;
    ensure!(rows(&db, thread, HEAD, &mut file)? == 1);
    rows(&db, thread, TOOLS, &mut file)?;
    ensure!(rows(&db, thread, USAGE, &mut file)? <= crate::statistics::MAX_MODELS);
    Ok(())
}

pub(super) fn record(dest: &Path) -> Result<()> {
    let root = env::current_dir()?;
    ensure!(env::var_os("PATH").as_deref() == Some(root.as_os_str()));
    ensure!(fs::read(root.join("grok"))? == super::GROK);
    let store = super::fixture_store(&root)?;
    opencode::record(&store, dest)?;
    let dest = dest.join("receipt");
    fs::create_dir(&dest)?;
    for profile in ["Claude", "Codex"] {
        ensure!(fs::read(root.join(profile.to_ascii_lowercase()))? == FIXTURE);
        turn(&store, &dest, profile, "paired", false)?;
        turn(&store, &dest, profile, "paired", true)?;
        turn(&store, &dest, profile, "tools", false)?;
    }
    for case in [
        "stopmeta",
        "laterefusal",
        "malformed",
        "exit",
        "context",
        "models",
    ] {
        turn(&store, &dest, "Claude", case, false)?;
    }
    turn(&store, &dest, "Codex", "emptyusage", false)?;
    for case in ["parallel", "pending", "duplicate"] {
        turn(&store, &dest, "Grok", case, false)?;
    }
    Ok(())
}
