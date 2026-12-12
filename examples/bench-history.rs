use anyhow::{Context, Result, ensure};
use omarchycode::{Message, Store};
use rusqlite::{Connection, functions::FunctionFlags, params};
use std::{hint::black_box, io, time::Instant};

fn fixture(dir: &tempfile::TempDir) -> Result<Store> {
    let store = Store::at(dir.path())?;
    let mut db = Connection::open(dir.path().join("state.db"))?;
    db.create_scalar_function("reusable", 1, FunctionFlags::SQLITE_UTF8, |ctx| {
        Ok(ctx
            .get_raw(0)
            .as_str()
            .is_ok_and(|body| omarchycode::validate_body(body).is_ok()))
    })?;
    for number in 1..=4 {
        let thread = store.thread(1, "Codex", None)?;
        ensure!(thread == number, "Unexpected thread order");
        let tx = db.transaction()?;
        let body = "x".repeat(1019);
        tx.execute(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<4096)
             INSERT INTO messages(thread,role,body)
             SELECT ?, 'assistant', printf('%04d ',i) || ? FROM n",
            params![thread, body],
        )?;
        tx.commit()?;
    }
    Ok(store)
}

fn read(store: &Store, paged: bool) -> Result<Vec<Vec<Message>>> {
    let mut panes = Vec::with_capacity(4);
    for thread in 1..=4 {
        let messages = if paged {
            store.desktop_page(thread, None)?.0
        } else {
            store.messages(thread)?
        };
        panes.push(messages);
    }
    Ok(panes)
}

fn verify(store: &Store) -> Result<()> {
    let full = read(store, false)?;
    let pages = read(store, true)?;
    for (all, page) in full.iter().zip(pages).take(4) {
        ensure!(all.len() == 4096 && page.len() == 128);
        let window = all.last_chunk::<128>().context("Incomplete fixture")?;
        ensure!(serde_json::to_vec(window.as_slice())? == serde_json::to_vec(&page)?);
    }
    Ok(())
}

fn main() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = fixture(&dir)?;
    verify(&store)?;
    let mut full = Vec::with_capacity(30);
    let mut pages = Vec::with_capacity(30);
    for run in 0..32_u8 {
        let first = run.is_multiple_of(2);
        for paged in [first, !first] {
            let start = Instant::now();
            let result = black_box(read(&store, paged)?);
            let elapsed = start.elapsed().as_micros();
            ensure!(result.len() == 4);
            if run >= 2 {
                let target = if paged { &mut pages } else { &mut full };
                target.push(elapsed);
            }
        }
    }
    serde_json::to_writer_pretty(
        io::stdout().lock(),
        &serde_json::json!({"unit":"us","full":full,"pages":pages}),
    )?;
    Ok(())
}
