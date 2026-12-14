//! Capture the actual desktop messages and Store::rewind_checked without a provider.
#![forbid(unsafe_code)]

#[path = "../../examples/kern_core_reference/workspace.rs"]
#[allow(dead_code)]
mod workspace;

use anyhow::{Context, Result, ensure};
use std::io::{self, Write};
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

fn main() -> Result<()> {
    live_refusal()?;
    let mut out = io::stdout().lock();
    writeln!(
        out,
        "thread branch revision prompt version reply edited turn body title original copied"
    )?;
    capture(101, &mut out)?;
    capture(102, &mut out)
}
