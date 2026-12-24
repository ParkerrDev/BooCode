//! Run just the two Rust draft captures and verify the advertised name hashes.
use anyhow::{Context, Result, ensure};
use cases::Cases;
use std::{env, fmt::Write, fs, path::PathBuf};

#[allow(dead_code)]
#[path = "../../examples/kern_core_reference/cases.rs"]
mod cases;
#[path = "../../examples/kern_core_reference/draft_pages.rs"]
mod draft_pages;
#[path = "../../examples/kern_core_reference/draft_sync.rs"]
mod draft_sync;
#[path = "../../examples/kern_core_reference/workspace.rs"]
mod workspace;

fn projects() -> Result<String> {
    let w = workspace::Workspace::new()?;
    let identity = w.store.workspace_id()?.to_be_bytes();
    ensure!(fs::read(w.store.directory().join("sync-id"))? == identity);
    ensure!(w.store.workspace_id()?.to_be_bytes() == identity);
    let root = tempfile::tempdir()?;
    let paths = [root.path().to_str().context("temporary folder")?.to_owned()];
    let long = "é".repeat(64);
    let names = ["Alpha", "Beta", "é雪", "e\u{301}雪", "alpha", long.as_str()];
    let mut out = String::from("table keys {\n  name digest\n");
    let mut expected = Vec::new();
    for name in names {
        if !matches!(name, "Alpha" | "Beta") {
            w.store.project(name, &paths)?;
        }
        let hash = blake3::hash(name.as_bytes()).to_hex().to_string();
        writeln!(out, "  \"{name}\" \"{hash}\"")?;
        expected.push(hash);
    }
    expected.sort();
    ensure!(w.store.draft_projects()? == expected);
    w.store.project("Alpha", &paths)?;
    let duplicate = blake3::hash(b"Alpha").to_hex().to_string();
    expected.retain(|key| key != &duplicate);
    ensure!(w.store.draft_projects()? == expected);
    out.push_str("}\n");
    Ok(out)
}

fn main() -> Result<()> {
    let dir = PathBuf::from(env::args_os().nth(1).context("expected output directory")?);
    fs::create_dir(&dir)?;
    draft_sync::freeze(&dir)?;
    draft_pages::freeze(&dir)?;
    fs::write(dir.join("keys.kn"), projects()?)?;
    Ok(())
}
