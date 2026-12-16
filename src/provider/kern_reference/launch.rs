//! Freezes how `execute` starts a provider command line: the folders it
//! checks, where the program runs, its arguments and environment, and the
//! errors that stop it first. Each case under `transcripts/launch` runs in
//! a fresh folder BASE laid out by `layout`, through `execute` in a child
//! test process whose environment is exactly `environment`. The program is
//! `fake/launch`, which appends what it was started with to
//! BASE/report.jsonl. A case's attached files are staged and saved as
//! `run_with_files` does before `execute` starts. The reference holds the
//! events, the reply or error, the report lines, then what is left in
//! BASE/tmp when there is anything, with BASE written as `@BASE@` and the
//! random part of a turn's file folder as XXXXXX. A watched turn that
//! completes a brainshell session adds a `session` line before its last
//! event.
use super::{Field, flush, join, last, object, settle, store, transcripts, writing};
use crate::{Profile, Store, files::TurnFiles, run::Request, turn::Watch};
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
/// What marks the folder that holds a turn's attached files.
const FOLDER: &str = "tasto-files-";
/// The most entries `left` lists.
const MAX_LEFT: usize = 4096;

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
/// a delegated run's whitelist. TMPDIR is the case's `tmp` or BASE/tmp.
fn environment(base: &Path, spec: &Value) -> Vec<(String, String)> {
    let at = |rest: &str| format!("{}{rest}", base.display());
    let tmp = spec.get("tmp").and_then(Value::as_str).map_or_else(
        || at("/tmp"),
        |t| t.replace("@BASE@", &base.display().to_string()),
    );
    let mut env = vec![
        (String::from("PATH"), at("/bin")),
        (String::from("HOME"), at("")),
        (String::from("TMPDIR"), tmp),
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
fn request(spec: &Value, base: &Path, store: &Store, thread: i64) -> anyhow::Result<Request> {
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
    let times = spec.get("times").and_then(Value::as_u64).unwrap_or(1);
    let prompt = text("prompt", "Say hello.").repeat(usize::try_from(times)?);
    let context = format!("{}{prompt}", text("context", ""));
    let watched = spec.get("watch").and_then(Value::as_bool) != Some(false);
    Ok(Request {
        files: None,
        delegated: spec.get("delegated").and_then(Value::as_bool) == Some(true),
        link_pulls: false,
        lean: spec.get("lean").and_then(Value::as_bool) == Some(true),
        profile: Profile {
            name: text("name", "Tester"),
            command: text("command", "plain"),
            args: list("args")?,
            home: spec.get("home").map(|_| PathBuf::from(text("home", ""))),
            usage_file: None,
            usage_account: None,
        },
        roots: list("roots")?,
        text: context,
        thread,
        watch: if watched {
            Some(Watch::new(store, thread, "turn", &prompt, None)?)
        } else {
            None
        },
    })
}

/// The bytes of one attached file: `hex`, then `pad` bytes `fill`.
fn bytes(item: &Value) -> anyhow::Result<(String, Vec<u8>)> {
    let name = item.get("name").and_then(Value::as_str).unwrap_or_default();
    let hex = item.get("hex").and_then(Value::as_str).unwrap_or_default();
    let mut data = Vec::new();
    for pair in hex.as_bytes().chunks(2) {
        data.push(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?);
    }
    let pad = usize::try_from(item.get("pad").and_then(Value::as_u64).unwrap_or(0))?;
    let fill = u8::try_from(item.get("fill").and_then(Value::as_u64).unwrap_or(0))?;
    let size = data
        .len()
        .checked_add(pad)
        .ok_or_else(|| anyhow::anyhow!("too large"))?;
    data.resize(size, fill);
    Ok((name.into(), data))
}

/// Stage the files and save them for one message, as `run_with_files`
/// does: the turn's folder, manifest and file paths, or the error that
/// stops the turn before it starts.
fn attach(
    store: &Store,
    thread: i64,
    files: &[(String, Vec<u8>)],
) -> crate::Result<Option<TurnFiles>> {
    let db = store.db()?;
    let mut drafts = Vec::new();
    for (name, data) in files {
        drafts.push(Store::stage_in(&db, name, data)?);
    }
    db.execute(
        "INSERT INTO messages(thread,role,body) VALUES(?,'user','x')",
        [thread],
    )?;
    TurnFiles::save(&db, db.last_insert_rowid(), &drafts)
}

/// Store the case's brainshell `session` for the thread's previous
/// message, under the request's scope or the case's `scope`, then add the
/// turn's own message, as a thread that resumes a session holds them.
fn seed(spec: &Value, store: &Store, req: &Request) -> anyhow::Result<()> {
    let Some(session) = spec.get("session").and_then(Value::as_str) else {
        return Ok(());
    };
    let scope = match spec.get("scope").and_then(Value::as_str) {
        Some(scope) => scope.to_owned(),
        None => blake3::hash(&serde_json::to_vec(&(&req.profile, &req.roots))?)
            .to_hex()
            .to_string(),
    };
    let db = store.db()?;
    db.execute(
        "INSERT INTO messages(thread,role,body) VALUES(?,'assistant','earlier')",
        [req.thread],
    )?;
    let earlier = db.last_insert_rowid();
    db.execute(
        "INSERT INTO bs_sessions VALUES(?,?,?,?,NULL)",
        rusqlite::params![req.thread, scope, earlier, session],
    )?;
    db.execute(
        "INSERT INTO messages(thread,role,body) VALUES(?,'user','now')",
        [req.thread],
    )?;
    Ok(())
}

/// One case through `execute`, run by `launches_match_the_kern_reference`
/// with BASE/bin as its path. It writes the lines to BASE/events.
#[test]
#[ignore = "the launch reference test runs it for each case"]
fn launch_turn() -> anyhow::Result<()> {
    let Some(base) = std::env::var_os("PATH")
        .map(PathBuf::from)
        .and_then(|bin| bin.parent().map(Path::to_path_buf))
    else {
        return Ok(());
    };
    let Ok(spec) = std::fs::read(base.join("case.json")) else {
        return Ok(());
    };
    let spec: Value = serde_json::from_slice(&spec)?;
    let dir = tempfile::tempdir_in(&base)?;
    let (store, thread) = store(dir.path())?;
    let mut req = request(&spec, &base, &store, thread)?;
    seed(&spec, &store, &req)?;
    let mut lines = Vec::new();
    if let Some(Value::Array(items)) = spec.get("files") {
        let files = items
            .iter()
            .map(bytes)
            .collect::<anyhow::Result<Vec<_>>>()?;
        match attach(&store, thread, &files) {
            Ok(saved) => req.files = saved,
            Err(e) => lines.push(last(&Err(e))?),
        }
    }
    if lines.is_empty() {
        turn(&req, &mut lines)?;
    }
    lines.push(String::new());
    std::fs::write(base.join("events"), lines.join("\n"))?;
    Ok(())
}

/// The events and outcome of `execute` for one request.
fn turn(req: &Request, lines: &mut Vec<String>) -> anyhow::Result<()> {
    let cancel = AtomicBool::new(false);
    let (mut text, mut failure) = (String::new(), None);
    let outcome = super::execute(req, &cancel, |event| {
        if let Err(e) = join(event, &[], &mut text, lines) {
            failure.get_or_insert(e);
        }
    });
    if let Some(e) = failure {
        return Err(e);
    }
    flush(&mut text, lines)?;
    if let Some((_, session, usage)) = req.watch.as_ref().and_then(|w| w.completed.get()) {
        let mut fields = vec![
            ("event", Field::Text("session")),
            ("session", Field::Text(session)),
        ];
        if let Some(usage) = usage {
            fields.push(("usage", Field::Text(usage)));
        }
        lines.push(object(&fields)?);
    }
    lines.push(last(&outcome)?);
    Ok(())
}

/// The paths under BASE/tmp, sorted, as one line, or nothing when it is
/// empty: a turn removes its file folder when it ends.
fn left(base: &Path) -> anyhow::Result<Option<String>> {
    let top = base.join("tmp");
    let (mut found, mut pending) = (Vec::new(), vec![top.clone()]);
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let path = entry?.path();
            anyhow::ensure!(found.len() < MAX_LEFT, "too much is left in BASE/tmp");
            if path.symlink_metadata()?.is_dir() {
                pending.push(path.clone());
            }
            found.push(path.strip_prefix(&top)?.display().to_string());
        }
    }
    found.sort();
    if found.is_empty() {
        return Ok(None);
    }
    Ok(Some(serde_json::to_string(
        &serde_json::json!({ "left": found }),
    )?))
}

/// The text with the random part of each turn's file folder as XXXXXX.
fn folders(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(FOLDER) {
        let end = at.saturating_add(FOLDER.len());
        let (Some(head), Some(tail)) = (rest.get(..end), rest.get(end..)) else {
            break;
        };
        out.push_str(head);
        rest = match (tail.get(..6), tail.get(6..)) {
            (Some(random), Some(after)) if random.bytes().all(|b| b.is_ascii_alphanumeric()) => {
                out.push_str("XXXXXX");
                after
            }
            _ => tail,
        };
    }
    out.push_str(rest);
    out
}

/// Lay out a fresh BASE for one case, run it and return its lines.
async fn launch(root: &Path, case: &Path) -> anyhow::Result<Vec<String>> {
    let dir = tempfile::tempdir()?;
    let base = dir.path().canonicalize()?;
    layout(root, &base)?;
    std::fs::copy(case, base.join("case.json"))?;
    let spec: Value = serde_json::from_slice(&std::fs::read(case)?)?;
    let names = |key: &str| -> anyhow::Result<Vec<String>> {
        Ok(match spec.get(key) {
            Some(names) => serde_json::from_value(names.clone())?,
            None => Vec::new(),
        })
    };
    for name in names("unlink")? {
        std::fs::remove_file(base.join("bin").join(name))?;
    }
    for dir in names("mkdir")? {
        std::fs::create_dir_all(base.join(dir))?;
    }
    let status = Command::new(std::env::current_exe()?)
        .args(["--exact", CHILD, "--ignored", "--quiet", "--test-threads=1"])
        .env_clear()
        .envs(environment(&base, &spec))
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
    if let Some(line) = left(&base)? {
        text.push_str(&line);
        text.push('\n');
    }
    let text = folders(&text.replace(&base.display().to_string(), "@BASE@"));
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
