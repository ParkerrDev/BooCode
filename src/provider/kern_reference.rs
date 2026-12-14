//! Run the real provider boundary in a test process whose PATH contains only fixtures.
use super::{Output, Request, execute};
use crate::{Error, Store, turn::Watch};
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};

mod launch;

const CASES: &str = include_str!("../../kern/provider/reference/cases.txt");
const FIXTURE: &[u8] = include_bytes!("../../kern/provider/fixture.py");

#[test]
#[ignore = "writes frozen provider traces into a new P3_PROVIDER_REFERENCE directory"]
fn freeze() -> Result<()> {
    let dest = env::var_os("P3_PROVIDER_REFERENCE").context("set P3_PROVIDER_REFERENCE")?;
    if env::var("P3_PROVIDER_CHILD").as_deref() == Ok("launch") {
        return launch::record(Path::new(&dest));
    }
    if env::var_os("P3_PROVIDER_CHILD").is_some() {
        return record(Path::new(&dest));
    }
    fs::create_dir(&dest)?;
    let path = Path::new(&dest).canonicalize()?;
    isolated(&path, "stream", FIXTURE)?;
    isolated(&path, "launch", launch::FIXTURE)
}

fn isolated(dest: &Path, suite: &str, fixture: &[u8]) -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    for name in ["claude", "codex"] {
        let path = root.join(name);
        fs::write(&path, fixture)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    let status = Command::new(env::current_exe()?)
        .args(["--ignored", "--exact", "provider::kern_reference::freeze"])
        .env_clear()
        .current_dir(&root)
        .env("PATH", &root)
        .env("HOME", &root)
        .env("TMPDIR", &root)
        .env("P3_PROVIDER_CHILD", suite)
        .env("P3_PROVIDER_REFERENCE", dest)
        .status()?;
    ensure!(status.success(), "fixture runner failed");
    Ok(())
}

fn record(dest: &Path) -> Result<()> {
    let root = env::current_dir()?;
    ensure!(env::var_os("PATH").as_deref() == Some(root.as_os_str()));
    let store = Store::at(root.join("state"))?;
    ensure!(CASES.lines().count() <= 256);
    fs::write(dest.join("cases.txt"), CASES)?;
    for line in CASES.lines().take(256) {
        let (command, case) = line.split_once(' ').context("bad fixture")?;
        ensure!(matches!(command, "claude" | "codex"));
        ensure!(case.bytes().all(|c| c.is_ascii_lowercase()));
        ensure!(fs::read(root.join(command))? == FIXTURE);
        let profile = store
            .configured()?
            .into_iter()
            .find(|p| p.command == command)
            .context("missing builtin")?;
        let mut text = format!("{case} \"π\"\n");
        if matches!(case, "pressure" | "earlyclose") {
            text.push_str(&"x".repeat(96_000));
        }
        let watch = (case != "timeout")
            .then(|| Watch::new(&store, 1, "fixture", &text, None))
            .transpose()?;
        let req = Request {
            files: None,
            delegated: false,
            link_pulls: false,
            lean: false,
            profile,
            roots: vec![root.display().to_string()],
            text,
            thread: 1,
            watch,
        };
        let mut trace = fs::File::create_new(dest.join(format!("{command}-{case}.out")))?;
        run(&req, &mut trace, case == "cancel")?;
    }
    Ok(())
}

fn run(req: &Request, trace: &mut fs::File, stop: bool) -> Result<()> {
    let cancel = AtomicBool::new(false);
    let mut log = crate::work::Log::new();
    let mut written = Ok(());
    let result = execute(req, &cancel, |event| {
        if stop && matches!(event, Output::Preview(_)) {
            cancel.store(true, Ordering::Release);
        }
        if written.is_ok() {
            written = append(trace, &mut log, event);
        }
    });
    written?;
    match result {
        Ok(_) => writeln!(trace, "idle")?,
        Err(Error::Stopped) => writeln!(trace, "stopped")?,
        Err(Error::Invalid(reason)) if reason == "Agent exceeded 20 seconds" => {
            writeln!(trace, "timeout")?;
        }
        Err(Error::Invalid(reason)) => writeln!(trace, "failed {reason}")?,
        Err(other) => return Err(other.into()),
    }
    Ok(())
}

fn append(out: &mut fs::File, log: &mut crate::work::Log, event: Output<'_>) -> Result<()> {
    match event {
        Output::Preview(s) => writeln!(out, "preview {}:{s}", s.len())?,
        Output::Confirmed(s) => writeln!(out, "confirmed {}:{s}", s.len())?,
        Output::Context(n) => writeln!(out, "context {n}")?,
        Output::Tool(t) => {
            if let Some(row) = log.record(t) {
                writeln!(
                    out,
                    "tool {} {:?} {}:{} {}:{}",
                    row.number,
                    row.state,
                    row.name.len(),
                    row.name,
                    row.detail.len(),
                    row.detail
                )?;
            }
        }
        Output::Usage(rows) => {
            writeln!(out, "usage {}", rows.len())?;
            for row in rows.iter().take(crate::statistics::MAX_MODELS) {
                if let Some(name) = &row.model {
                    write!(out, "{}:{name} ", name.len())?;
                } else {
                    write!(out, "? ")?;
                }
                if let Some(t) = row.tokens {
                    write!(
                        out,
                        "{} {} {} {} {} ",
                        t.uncached, t.cached, t.cache_write, t.output, t.reasoning
                    )?;
                } else {
                    write!(out, "? ")?;
                }
                if let Some(usd) = row.cost_usd {
                    writeln!(out, "{:.0}", usd * 1_000_000.)?;
                } else {
                    writeln!(out, "?")?;
                }
            }
        }
        _ => anyhow::bail!("unexpected event"),
    }
    Ok(())
}
