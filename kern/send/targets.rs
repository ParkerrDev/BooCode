//! Compare native hashes with the Rust store using only disposable state.
use anyhow::{Context, Result, ensure};
use omarchycode::{DeliveryTarget, Profile, Store};
use rusqlite::Connection;
use std::fmt::Write as _;
use std::io::{self, Write};

fn vectors() -> Result<String> {
    let mut out = String::new();
    for n in [
        1, 32, 63, 64, 65, 96, 128, 1023, 1024, 1025, 2048, 3073, 4097, 131072, 131288,
        // Reuse the compressor for short tails after full trees and odd leaf counts.
        3, 127, 129, 959, 960, 961, 2047, 2049, 3072, 4096, 5120, 7169, 65535, 65536, 65537, 131071,
        131073, 131287, 2,
    ] {
        let bytes: Vec<u8> = (0..n)
            .map(|i| u8::try_from(i % 251))
            .collect::<Result<_, _>>()?;
        writeln!(out, "{n} {}", blake3::hash(&bytes).to_hex())?;
    }
    Ok(out)
}

fn target(root: &str, provider: &str, turn: &str, revision: i64) -> Result<String> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    if provider == "Grok" {
        store.add_profile(Profile {
            name: "Grok".into(),
            command: "grok".into(),
            args: vec!["--prompt-file".into(), "/dev/stdin".into()],
            home: None,
            usage_file: None,
            usage_account: None,
        })?;
    }
    store.project("other", &[root.to_owned()])?;
    ensure!(store.project("synthetic", &[root.to_owned()])? == 3);
    let db = Connection::open(dir.path().join("state.db"))?;
    db.execute(
        "INSERT INTO threads(id,project,provider) VALUES(61,3,?)",
        [provider],
    )?;
    if revision > 0 {
        db.execute(
            "INSERT INTO context_versions(thread,version) VALUES(61,?)",
            [revision],
        )?;
    }
    if turn != "-" {
        // The prompt catalog trigger sees only the fixture's one literal.
        db.create_scalar_function(
            "reusable",
            1,
            rusqlite::functions::FunctionFlags::SQLITE_UTF8,
            |ctx| Ok(ctx.get::<String>(0)? == "example"),
        )?;
        db.execute(
            "INSERT INTO messages(id,thread,role,body) VALUES(1,61,'user','example')",
            [],
        )?;
        db.execute(
            "INSERT INTO reply_turns(turn,thread,prompt) VALUES(?,61,1)",
            [turn],
        )?;
    }
    let DeliveryTarget::Bound { route, after } = store.delivery_target(61, provider)? else {
        anyhow::bail!("unexpected legacy target");
    };
    let after = after.map_or_else(
        || "-".into(),
        |a| blake3::Hash::from(a).to_hex().to_string(),
    );
    Ok(format!("{} {after}\n", blake3::Hash::from(route).to_hex()))
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let text = if let Some(root) = args.next() {
        let provider = args.next().context("provider")?;
        let turn = args.next().context("turn")?;
        let revision = args.next().context("revision")?.parse()?;
        target(&root, &provider, &turn, revision)?
    } else {
        vectors()?
    };
    Ok(io::stdout().write_all(text.as_bytes())?)
}
