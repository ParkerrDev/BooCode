//! Capture the actual desktop messages and Store::rewind_checked with disposable offline data.
#![forbid(unsafe_code)]

#[path = "../../examples/kern_core_reference/workspace.rs"]
#[allow(dead_code)]
mod workspace;

use anyhow::{Context, Result, ensure};
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use workspace::Workspace;

fn fixture() -> Result<Workspace> {
    let ws = Workspace::new()?;
    ws.db.execute_batch(
        "INSERT INTO threads(id,project,title,provider,status) VALUES
          (101,1,'Parser','Codex','idle'),(102,1,'Second','Codex','idle');
         INSERT INTO messages VALUES
          (50001,101,'user','keep this',NULL),(50002,101,'assistant','earlier answer',NULL),
          (50003,101,'user','Fix the parser 漢字',NULL),(50004,101,'assistant','done',NULL),
          (50005,102,'user','Start a draft',NULL),(50006,102,'assistant','second answer',NULL);
         INSERT INTO reply_turns(turn,thread,prompt,reply) VALUES
          ('prior',101,50001,50002),('latest',101,50003,50004),('single',102,50005,50006);",
    )?;
    Ok(ws)
}

fn capture(id: i64, out: &mut impl Write) -> Result<()> {
    let ws = fixture()?;
    let s = &ws.store;
    if id == 101 {
        let (stale, _) = s.rewind_preview(id)?.context("turn before edit")?;
        s.edit(50002, "temporary")?;
        s.undo(50002)?;
        ensure!(s.rewind_checked(&stale, false).is_err());
    }
    let before = s.desktop_page(id, None)?.0;
    let reply = before.last().context("latest reply")?;
    let work = reply.work.as_ref().context("completed turn")?;
    let (point, preview) = s.rewind_preview(id)?.context("missing review")?;
    ensure!(point.turn == work.turn);
    let prompt = before
        .iter()
        .find(|m| m.id == point.prompt)
        .context("prompt")?;
    ensure!(preview == prompt.body);
    let result = s.rewind_checked(&point, false)?;
    let after = s.desktop_page(id, None)?.0;
    ensure!(before.len() == after.len());
    for (a, b) in before.iter().zip(&after) {
        ensure!((a.id, &a.body, a.version) == (b.id, &b.body, b.version));
    }
    let copied = s.desktop_page(result.id, None)?.0;
    ensure!(copied.len().checked_add(2) == Some(before.len()));
    ensure!(s.rewind_preview(result.id)?.is_none());
    for (a, b) in copied.iter().zip(&before) {
        ensure!((&a.role, &a.body) == (&b.role, &b.body));
    }
    writeln!(
        out,
        "{} {} {} {} {} {} {} {:?} {:?} {:?} {} {}",
        point.thread,
        result.id,
        point.revision,
        point.prompt,
        prompt.version,
        reply.id,
        reply.version,
        point.turn,
        preview,
        result.title,
        after.len(),
        copied.len()
    )?;
    Ok(())
}

fn live_refusal() -> Result<()> {
    let ws = fixture()?;
    ws.db.execute_batch(
        "UPDATE threads SET status='running' WHERE id=101;
         INSERT INTO live_turns(thread,turn) VALUES(101,'latest');",
    )?;
    let (point, _) = ws.store.rewind_preview(101)?.context("live review")?;
    ensure!(ws.store.rewind_checked(&point, false).is_err());
    let stopping: i64 = ws.db.query_row(
        "SELECT stopping FROM live_turns WHERE thread=101",
        [],
        |r| r.get(0),
    )?;
    ensure!(stopping == 0);
    Ok(())
}

// Use the same synthetic executable as the native delivery tests. Stop
// only after a preview has actually arrived from the accepted child.
fn terminal(prompt: &str, stop: bool, out: &mut impl Write) -> Result<()> {
    let ws = Workspace::new()?;
    let s = &ws.store;
    let id = s.thread(1, "Claude", None)?;
    let target = s.delivery_target(id, "Claude")?;
    let cancel = AtomicBool::new(false);
    let mut saved = None;
    let result = s.run_for(
        (id, Some(&target)),
        (prompt, &[], &[]),
        &cancel,
        (
            |turn| saved = Some(turn),
            |event| {
                if stop && matches!(event, omarchycode::Output::Preview(_)) {
                    cancel.store(true, Ordering::Release);
                }
            },
        ),
    );
    ensure!(result.is_err() && matches!(result, Err(omarchycode::Error::Stopped)) == stop);
    let status: String = ws
        .db
        .query_row("SELECT status FROM threads WHERE id=?", [id], |row| {
            row.get(0)
        })?;
    let before = s.desktop_page(id, None)?.0;
    let reply = before.last().context("missing error")?;
    let work = reply.work.as_ref().context("missing work")?;
    let (point, preview) = s.rewind_preview(id)?.context("missing review")?;
    ensure!(point.turn == saved.context("turn not accepted")? && point.turn == work.turn);
    ensure!(preview == prompt && reply.role == "error" && !reply.body.is_empty());
    let branch = s.rewind_checked(&point, false)?;
    let after = s.desktop_page(id, None)?.0;
    ensure!(
        after
            .last()
            .is_some_and(|m| m.id == reply.id && m.body == reply.body)
    );
    let copied = s.desktop_page(branch.id, None)?.0;
    writeln!(
        out,
        "{:?} {:?} {:?} {:?} {:?} {} {}",
        status,
        reply.role,
        reply.body,
        preview,
        branch.title,
        after.len(),
        copied.len()
    )?;
    Ok(())
}

fn main() -> Result<()> {
    let dir = std::env::current_dir()?;
    ensure!(std::env::var_os("PATH").as_deref() == Some(dir.as_os_str()));
    ensure!(
        dir.join("claude")
            .canonicalize()?
            .ends_with("kern/provider/fixture.py")
    );
    live_refusal()?;
    let mut out = io::stdout().lock();
    writeln!(
        out,
        "thread branch revision prompt version reply edited turn body title original copied"
    )?;
    capture(101, &mut out)?;
    capture(102, &mut out)?;
    writeln!(out, "status role result prompt title original copied")?;
    terminal("stopmeta \"π\"\n", true, &mut out)?;
    terminal("exit \"π\"\n", false, &mut out)
}
