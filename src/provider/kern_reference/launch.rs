//! Freezes how `execute` starts a provider command line: the folders it
//! checks, where the program runs, its arguments and environment, and the
//! errors that stop it first. Each case under `transcripts/launch` runs in
//! a fresh folder BASE laid out by `layout`, through `execute` in a child
//! test process whose environment is exactly `environment`. The program is
//! `fake/launch`, which appends what it was started with to
//! BASE/report.jsonl. The reference holds the events, the reply or error,
//! then the report lines, with BASE written as `@BASE@`.
use super::{flush, join, last, settle, store, transcripts, writing};
use crate::{Profile, run::Request, turn::Watch};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::atomic::AtomicBool,
};
use tokio::process::Command;

/// The ignored test that runs one case.
const CHILD: &str = "provider::kern_reference::launch::launch_turn";
/// The names the launch fake answers to, besides `noexec` and `badexec`.
const NAMES: [&str; 7] = ["claude", "codex", "grok", "opencode", "agy", "bs", "plain"];
/// The interpreter `fake/launch` names through `env`.
const PYTHON: &str = "/usr/bin/python3";
/// A folder name that JSON and messages must escape.
const ODD: &str = "odd \"\\\t é";

/// The folders, links and programs every case starts from.
fn layout(root: &Path, base: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{PermissionsExt, symlink};
    for dir in ["a/sub", "b", "c", ODD, "home", "bin", "tmp"] {
        std::fs::create_dir_all(base.join(dir))?;
    }
    symlink("a", base.join("link"))?;
    std::fs::write(base.join("file"), "not a folder\n")?;
    for name in NAMES {
        symlink(root.join("fake/launch"), base.join("bin").join(name))?;
    }
    // The fake's interpreter, so that the path holds nothing else and no
    // real provider is ever found on it.
    symlink(PYTHON, base.join("bin/python3"))?;
    let (noexec, badexec) = (base.join("bin/noexec"), base.join("bin/badexec"));
    std::fs::write(&noexec, "#!/bin/sh\n")?;
    std::fs::set_permissions(&noexec, std::fs::Permissions::from_mode(0o644))?;
    std::fs::write(&badexec, "not a program\n")?;
    std::fs::set_permissions(&badexec, std::fs::Permissions::from_mode(0o755))
}

/// The whole environment a case starts with. Stale values show which
/// variables `execute` replaces or removes, and `FAKE_CANARY` which survive
/// a delegated run's whitelist.
fn environment(base: &Path) -> Vec<(String, String)> {
    let at = |rest: &str| format!("{}{rest}", base.display());
    let mut env = vec![
        (String::from("PATH"), at("/bin")),
        (String::from("HOME"), at("")),
        (String::from("TMPDIR"), at("/tmp")),
    ];
    for (key, value) in [
        ("LANG", "C.UTF-8"),
        ("USER", "tester"),
        ("BS_LEARN", "1"),
        ("FAKE_CANARY", "kept"),
        ("OMARCHYCODE_THREAD", "77"),
        ("OMARCHYCODE_ATTACHMENTS", "stale"),
        ("GIT_REFLOG_ACTION", "stale"),
        ("CODEX_HOME", "stale"),
        ("CLAUDE_CONFIG_DIR", "stale"),
        ("GROK_HOME", "stale"),
        ("OPENAI_API_KEY", "placeholder"),
        ("ANTHROPIC_API_KEY", "placeholder"),
        ("XAI_API_KEY", "placeholder"),
    ] {
        env.push((String::from(key), String::from(value)));
    }
    env
}

/// One case's request, with `@BASE@` in its strings replaced by BASE.
fn request(spec: &Value, base: &Path, dir: &Path) -> anyhow::Result<Request> {
    let base = base.display().to_string();
    let text = |key: &str, default: &str| {
        spec.get(key)
            .and_then(Value::as_str)
            .unwrap_or(default)
            .replace("@BASE@", &base)
    };
    let list = |key: &str| -> anyhow::Result<Vec<String>> {
        let items: Vec<String> = match spec.get(key) {
            Some(v) => serde_json::from_value(v.clone())?,
            None => Vec::new(),
        };
        Ok(items.iter().map(|s| s.replace("@BASE@", &base)).collect())
    };
    let (store, thread) = store(dir)?;
    let times = spec.get("times").and_then(Value::as_u64).unwrap_or(1);
    let prompt = text("prompt", "Say hello.").repeat(usize::try_from(times)?);
    let watched = spec.get("watch").and_then(Value::as_bool) != Some(false);
    Ok(Request {
        files: None,
        delegated: spec.get("delegated").and_then(Value::as_bool) == Some(true),
        link_pulls: false,
        lean: false,
        profile: Profile {
            name: text("name", "Tester"),
            command: text("command", "plain"),
            args: list("args")?,
            home: spec.get("home").map(|_| PathBuf::from(text("home", ""))),
            usage_file: None,
            usage_account: None,
        },
        roots: list("roots")?,
        text: prompt.clone(),
        thread,
        watch: if watched {
            Some(Watch::new(&store, thread, "turn", &prompt, None)?)
        } else {
            None
        },
    })
}

/// One case through `execute`, run by `launches_match_the_kern_reference`
/// with BASE/tmp as its `TMPDIR`. It writes the lines to BASE/events.
#[test]
#[ignore = "the launch reference test runs it for each case"]
fn launch_turn() -> anyhow::Result<()> {
    let Some(base) = std::env::var_os("TMPDIR")
        .map(PathBuf::from)
        .and_then(|tmp| tmp.parent().map(Path::to_path_buf))
    else {
        return Ok(());
    };
    let Ok(spec) = std::fs::read(base.join("case.json")) else {
        return Ok(());
    };
    let dir = tempfile::tempdir()?;
    let req = request(&serde_json::from_slice(&spec)?, &base, dir.path())?;
    let cancel = AtomicBool::new(false);
    let (mut lines, mut text, mut failure) = (Vec::new(), String::new(), None);
    let outcome = super::execute(&req, &cancel, |event| {
        if let Err(e) = join(event, &[], &mut text, &mut lines) {
            failure.get_or_insert(e);
        }
    });
    if let Some(e) = failure {
        return Err(e);
    }
    flush(&mut text, &mut lines)?;
    lines.push(last(&outcome)?);
    lines.push(String::new());
    std::fs::write(base.join("events"), lines.join("\n"))?;
    Ok(())
}

/// Lay out a fresh BASE for one case, run it and return its lines.
async fn launch(root: &Path, case: &Path) -> anyhow::Result<Vec<String>> {
    let dir = tempfile::tempdir()?;
    let base = dir.path().canonicalize()?;
    layout(root, &base)?;
    std::fs::copy(case, base.join("case.json"))?;
    let spec: Value = serde_json::from_slice(&std::fs::read(case)?)?;
    let unlink: Vec<String> = match spec.get("unlink") {
        Some(names) => serde_json::from_value(names.clone())?,
        None => Vec::new(),
    };
    for name in unlink {
        std::fs::remove_file(base.join("bin").join(name))?;
    }
    let status = Command::new(std::env::current_exe()?)
        .args(["--exact", CHILD, "--ignored", "--quiet", "--test-threads=1"])
        .env_clear()
        .envs(environment(&base))
        .stdout(Stdio::null())
        .status()
        .await?;
    anyhow::ensure!(status.success(), "{CHILD} failed for {}", case.display());
    let mut text = std::fs::read_to_string(base.join("events"))?;
    match std::fs::read_to_string(base.join("report.jsonl")) {
        Ok(report) => text.push_str(&report),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    let text = text.replace(&base.display().to_string(), "@BASE@");
    Ok(text.lines().map(String::from).collect())
}

/// The cases under `transcripts/launch`, side by side.
#[tokio::test]
async fn launches_match_the_kern_reference() -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("kern/provider")
        .canonicalize()?;
    let mut runs = tokio::task::JoinSet::new();
    for case in transcripts(&root.join("transcripts/launch"), "case")? {
        let root = root.clone();
        runs.spawn(async move {
            let lines = launch(&root, &case).await;
            (case, lines)
        });
    }
    let mut mismatched = Vec::new();
    while let Some(joined) = runs.join_next().await {
        let (case, lines) = joined?;
        let name = case.with_extension("jsonl");
        let reference = super::named(&root.join("reference/launch"), &name)?;
        settle(&lines?, &reference, writing(), &mut mismatched)?;
    }
    anyhow::ensure!(mismatched.is_empty(), "reference differs: {mismatched:?}");
    Ok(())
}
