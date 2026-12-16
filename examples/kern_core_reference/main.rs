//! Freezes reference outputs of the core text rules for the Kern port in
//! `kern/core`. Each piece gets three files in the output folder:
//! `NAME.in` (cases), `NAME.out` (expected results) and `NAME.jsonl` (the
//! same pairs for review). A case is a fixed number of fields, each a
//! little-endian u32 length followed by its bytes. A result is one such
//! field: a tag byte and a payload. The tag is `=` for a value, `-` for none
//! and `!` when a field is not UTF-8, which Rust rejects at the `&str`
//! boundary before the rule runs.
//!
//! `cargo run --example kern_core_reference -- kern/core/reference`

use anyhow::Context;
use omarchycode::{Result, thread_link};
use std::{fs, path::Path};

mod cases;
mod checks;
mod edits;
mod forks;
mod links;
mod manage;
mod names;
mod prefs;
mod providers;
mod quotes;
mod settings;
mod shim;
mod sync;
mod turns;
mod typing;
use cases::{Cases, Rule, malformed, sample};
use shim::{Comparison, Profile, Store, Target, check, rpc};

/// The real `src/model.rs`, for its crate-private model rules.
#[path = "../../src/model.rs"]
#[expect(dead_code, reason = "only the model rules run here, not the store")]
mod model;

/// `thread_link::pull_label`: one field, always a value.
fn pull_label(fields: &[&str]) -> Option<Vec<u8>> {
    let url = fields.first()?;
    Some(thread_link::pull_label(url).into_bytes())
}

fn pull_inputs() -> Vec<Vec<Vec<u8>>> {
    let mut list: Vec<Vec<u8>> = [
        "",
        "/",
        "//",
        "42",
        "0",
        "007",
        "https://github.com/o/r/pull/42",
        "https://github.com/o/r/pull/42/",
        "https://github.com/o/r/pull/",
        "https://github.com/o/r/pull/4x2",
        "https://github.com/o/r/pull/-1",
        "https://github.com/o/r/pull/+1",
        "https://github.com/o/r/pull/ 7",
        "https://github.com/o/r/pull/7 ",
        "https://github.com/o/r/pull/\u{661}\u{662}",
        "https://github.com/o/r/pull/\u{ff11}",
        "https://github.com/o/r/issues/9",
        "日本/123",
        "🦀/🦀",
        "a/b/c/99999999999999999999999999999999",
        "no slash at all",
        "x\0/5",
        "x/5\0",
        "x/\n5",
        "pull\\42",
    ]
    .iter()
    .map(|s| s.as_bytes().to_vec())
    .collect();
    list.push(format!("https://github.com/o/r/pull/{}", "9".repeat(100_000)).into_bytes());
    list.push("/".repeat(70_000).into_bytes());
    list.push(format!("{}/1", "é".repeat(40_000)).into_bytes());
    list.extend(malformed());
    list.extend(sample(0x5eed_0001, 600, 40, b"/0123456789ax"));
    list.into_iter().map(|f| vec![f]).collect()
}

fn write(dir: &Path, rule: &Rule, inputs: &[Vec<Vec<u8>>]) -> anyhow::Result<usize> {
    let mut cases = Cases::default();
    for fields in inputs {
        cases.push(rule, fields)?;
    }
    cases.save(dir, rule.name)
}

/// Runs this program again with a private, empty state folder, so the
/// palette cases write and read their own theme file and never the user's.
fn relaunch() -> anyhow::Result<()> {
    let state = std::env::temp_dir().join(format!("kern-core-state-{}", std::process::id()));
    fs::create_dir_all(&state)?;
    let status = std::process::Command::new(std::env::current_exe()?)
        .args(std::env::args_os().skip(1))
        .env(checks::STATE, &state)
        .env("XDG_STATE_HOME", &state)
        .status();
    fs::remove_dir_all(&state)?;
    anyhow::ensure!(status?.success(), "reference run failed");
    Ok(())
}

fn main() -> anyhow::Result<()> {
    if std::env::var_os(checks::STATE).is_none() {
        return relaunch();
    }
    let dir = std::env::args_os()
        .nth(1)
        .context("usage: kern_core_reference OUTDIR")?;
    fs::create_dir_all(&dir)?;
    // Absolute, since the draft sync cases change the working folder.
    let dir = fs::canonicalize(&dir)?;
    let dir = dir.as_path();
    let mut pieces = vec![(Rule::text("pull_label", 1, pull_label), pull_inputs())];
    pieces.extend(links::pieces());
    pieces.extend(names::pieces());
    pieces.extend(checks::pieces());
    pieces.extend(prefs::pieces());
    pieces.extend(quotes::pieces());
    pieces.extend(providers::pieces());
    pieces.extend(turns::pieces()?);
    pieces.extend(settings::pieces());
    pieces.extend(typing::pieces());
    pieces.extend(sync::pieces());
    pieces.extend(edits::pieces());
    pieces.extend(manage::pieces());
    pieces.extend(forks::pieces());
    for (rule, inputs) in &pieces {
        let count = write(dir, rule, inputs)?;
        anyhow::ensure!(count > 0, "no cases for {}", rule.name);
    }
    Ok(())
}
