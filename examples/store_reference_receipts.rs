//! Freeze the Rust usage and first-request writers without launching a provider.
use anyhow::{Context, Result, ensure};
use omarchycode::{
    FirstRequest, Store,
    statistics::{ModelUsage, Tokens},
};
use std::{env, path::PathBuf};

fn measured(model: &str, input: u64, output: u64, reasoning: u64) -> ModelUsage {
    ModelUsage {
        model: Some(model.into()),
        tokens: Some(Tokens {
            uncached: input,
            output,
            reasoning,
            ..Tokens::default()
        }),
        cost_usd: Some(0.0),
    }
}

fn main() -> Result<()> {
    let home = PathBuf::from(env::args_os().nth(1).context("expected new fixture path")?);
    ensure!(!home.try_exists()?, "expected a disposable store");
    let store = Store::at(&home)?;
    let thread = store.thread(1, "Claude", None)?;
    let launch = ("claude", 1_800_009_000);
    let first = |tokens, lean| Some(FirstRequest { tokens, lean });
    let rows = [
        measured("π", 0, 0, 0),
        measured("π", 999, 2, 1),
        measured("large", 1_000_000_000_001, 17, 0),
        measured("inconsistent", 1, 2, 3),
        ModelUsage {
            cost_usd: Some(1_000_000.0),
            ..ModelUsage::default()
        },
        measured("", 2, 1, 1),
    ];
    store.record_reply((thread, "first"), launch, &rows, first(0, true))?;
    store.record_reply((thread, "second"), launch, &[], None)?;
    let counted = [measured("max", 1_000_000_000_000, 4, 3)];
    store.record_reply((thread, "third"), launch, &counted, first(u64::MAX, false))?;
    let db = rusqlite::Connection::open(home.join("state.db"))?;
    let busy: i64 = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
    ensure!(busy == 0, "incomplete checkpoint");
    Ok(())
}
