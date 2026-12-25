//! Freezes what one Claude Code run turns into, for the Kern port in
//! `kern/provider`. Each transcript there is replayed by a fake command line
//! through the real `communicate` and `native::read` path. Every output event
//! becomes one normalized JSON line, followed by the reply or the error. With
//! `P3_KERN_REFERENCE=write` the lines replace `kern/provider/reference`;
//! otherwise they must match it. A transcript whose case names `cancel` runs
//! through the whole `execute` path instead, in a child test process.
//! Scripts under `transcripts/codex` drive `codex::communicate` against a
//! fake app server, and their reference also holds every request line the
//! client sent. Scripts under `transcripts/grok` drive `grok::communicate`
//! the same way. The raw outputs under `transcripts/plain` run through the
//! plain-text path of `communicate`, with text events joined.
//! `reference/serde.jsonl` holds what P3 reports for each text
//! in `serde/inputs.jsonl` when a Codex event line holds it. The turns under
//! `transcripts/limit` run until `execute`'s hour limit ends them, so their
//! test runs only when asked. The cases under `transcripts/launch` check how
//! `execute` starts a command line, in the `launch` module, and the cases
//! under `transcripts/account` what `Profile::account` reports, and those
//! under `transcripts/models` the model lists `Profile::codex_catalog` and
//! `Profile::opencode_models` read, in the `account` module.
mod account;
mod launch;

use super::{arguments, codex, communicate, execute, grok, native::Format};
use crate::{Output, Store, Tool, ToolState, run::Request, statistics::ModelUsage, turn::Watch};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::process::{Child, Command};

const MAX_CASES: usize = 1024;
const MAX_STRINGS: usize = 1 << 20;
/// Longer strings are written as their length and FNV-1a hash.
const LONG: usize = 4096;
/// The most texts the `serde_json` message check reads.
const MAX_TEXTS: usize = 1 << 14;
/// The ignored test that runs one cancelled turn.
const CHILD: &str = "provider::kern_reference::cancelled_turn";
/// How long to wait, in 10 ms steps, for the fake to stop and wait.
const HANG_STEPS: u32 = 3000;
/// The profile arguments `codex::active` accepts, with no options.
const CODEX_ARGS: [&str; 5] = [
    "exec",
    "--skip-git-repo-check",
    "--sandbox",
    "workspace-write",
    "-",
];

enum Field<'a> {
    Text(&'a str),
    Number(u64),
    /// JSON written as it is: a list, a Boolean or null.
    Raw(&'a str),
}

struct Case {
    /// The profile's command: `claude`, `codex` or `grok` for scripts under
    /// `transcripts/codex` or `transcripts/grok`, or the case's `command`.
    command: String,
    args: Vec<String>,
    prompt: String,
    expand: Vec<(String, String, usize)>,
    /// `before` cancels before the run starts, `hung` once the fake waits;
    /// any other value never cancels, as when the time limit ends the turn.
    cancel: Option<String>,
}

fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn object(fields: &[(&str, Field<'_>)]) -> anyhow::Result<String> {
    let mut parts = Vec::with_capacity(fields.len());
    for (key, value) in fields {
        let value = match value {
            Field::Text(text) if text.len() > LONG => serde_json::to_string(&format!(
                "@digest bytes={} fnv1a64={:016x}",
                text.len(),
                fnv(text)
            ))?,
            Field::Text(text) => serde_json::to_string(text)?,
            Field::Number(n) => n.to_string(),
            Field::Raw(json) => (*json).to_owned(),
        };
        parts.push(format!("{}:{value}", serde_json::to_string(key)?));
    }
    Ok(format!("{{{}}}", parts.join(",")))
}

fn state(state: ToolState) -> &'static str {
    match state {
        ToolState::Running => "running",
        ToolState::Completed => "completed",
        ToolState::Failed => "failed",
        ToolState::Declined => "declined",
        ToolState::Interrupted => "interrupted",
    }
}

/// The tool key is private and holds only a hash, so find the id whose
/// hash the tool's debug form shows.
fn tool(t: &Tool, ids: &[String]) -> anyhow::Result<String> {
    let debug = format!("{t:?}");
    // A tool without a key, as brainshell reports them, has no id.
    let id = if debug.contains("key: None") {
        None
    } else {
        Some(
            ids.iter()
                .find(|id| debug.contains(blake3::hash(id.as_bytes()).to_hex().as_str()))
                .ok_or_else(|| anyhow::anyhow!("no transcript string matches {debug}"))?,
        )
    };
    let mut fields = vec![
        ("event", Field::Text("tool")),
        ("name", Field::Text(&t.name)),
        ("state", Field::Text(state(t.state))),
        ("detail", Field::Text(&t.detail)),
    ];
    if let Some(ms) = t.elapsed_ms {
        fields.push(("elapsed", Field::Number(u64::from(ms))));
    }
    if let Some(id) = id {
        fields.push(("id", Field::Text(id)));
    }
    object(&fields)
}

fn usage(rows: &[ModelUsage], lines: &mut Vec<String>) -> anyhow::Result<()> {
    let count = u64::try_from(rows.len())?;
    lines.push(object(&[
        ("event", Field::Text("usage")),
        ("rows", Field::Number(count)),
    ])?);
    for row in rows {
        let mut fields = vec![("event", Field::Text("model_usage"))];
        if let Some(model) = &row.model {
            fields.push(("model", Field::Text(model)));
        }
        if let Some(t) = &row.tokens {
            fields.extend([
                ("uncached", Field::Number(t.uncached)),
                ("cached", Field::Number(t.cached)),
                ("cache_write", Field::Number(t.cache_write)),
                ("output", Field::Number(t.output)),
                ("reasoning", Field::Number(t.reasoning)),
            ]);
        }
        if let Some(cost) = row.cost_usd {
            fields.push(("cost", Field::Number(cost.to_bits())));
        }
        lines.push(object(&fields)?);
    }
    Ok(())
}

fn record(event: Output<'_>, ids: &[String], lines: &mut Vec<String>) -> anyhow::Result<()> {
    let text = |kind: &str, text: &str| {
        object(&[("event", Field::Text(kind)), ("text", Field::Text(text))])
    };
    let line = match event {
        Output::Text(t) => text("text", t)?,
        Output::Preview(t) => text("preview", t)?,
        Output::Confirmed(t) => text("confirmed", t)?,
        Output::Progress(t) => text("progress", t)?,
        Output::Permission(_) => object(&[("event", Field::Text("permission"))])?,
        Output::Tool(t) => tool(t, ids)?,
        Output::Context(n) => object(&[
            ("event", Field::Text("context")),
            ("tokens", Field::Number(n)),
        ])?,
        Output::Usage(rows) => return usage(rows, lines),
    };
    lines.push(line);
    Ok(())
}

/// Record an event, joining text events: where a read splits plain output
/// depends on the pipe's timing, not on the provider.
fn join(
    event: Output<'_>,
    ids: &[String],
    text: &mut String,
    lines: &mut Vec<String>,
) -> anyhow::Result<()> {
    if let Output::Text(t) = event {
        text.push_str(t);
        return Ok(());
    }
    flush(text, lines)?;
    record(event, ids, lines)
}

/// Write the joined text that is still pending as one event.
fn flush(text: &mut String, lines: &mut Vec<String>) -> anyhow::Result<()> {
    if !text.is_empty() {
        lines.push(object(&[
            ("event", Field::Text("text")),
            ("text", Field::Text(text)),
        ])?);
        text.clear();
    }
    Ok(())
}

/// Every string in the transcript's JSON lines, the candidates for tool ids.
fn strings(transcript: &[u8], case: &Case) -> Vec<String> {
    let mut text = transcript.to_vec();
    if !case.expand.is_empty() {
        let mut lossy = String::from_utf8_lossy(transcript).into_owned();
        for (marker, part, count) in &case.expand {
            lossy = lossy.replace(marker, &part.repeat(*count));
        }
        text = lossy.into_bytes();
    }
    let mut found = Vec::new();
    let mut stack: Vec<Value> = text
        .split(|b| *b == b'\n')
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect();
    for _ in 0..MAX_STRINGS {
        let Some(value) = stack.pop() else { break };
        match value {
            Value::String(s) => found.push(s),
            Value::Array(items) => stack.extend(items),
            Value::Object(map) => {
                stack.extend(map.into_iter().flat_map(|(k, v)| [Value::String(k), v]));
            }
            _ => (),
        }
    }
    found
}

fn case(transcript: &Path) -> anyhow::Result<Case> {
    let sidecar = transcript.with_extension("case");
    let spec: Value = match std::fs::read(&sidecar) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Value::Null,
        Err(e) => return Err(e.into()),
    };
    let folder = transcript.parent().and_then(Path::file_name);
    let codex = folder.is_some_and(|dir| dir == "codex");
    let grok = folder.is_some_and(|dir| dir == "grok");
    let plain = folder.is_some_and(|dir| dir == "plain");
    let args = match spec.get("args") {
        Some(list) => serde_json::from_value(list.clone())?,
        None if codex => CODEX_ARGS.iter().map(|a| String::from(*a)).collect(),
        None if plain => Vec::new(),
        None => vec![String::from("-p")],
    };
    let command = spec
        .get("command")
        .and_then(Value::as_str)
        .unwrap_or(if codex {
            "codex"
        } else if grok {
            "grok"
        } else {
            "claude"
        });
    let prompt = spec
        .get("prompt")
        .and_then(Value::as_str)
        .unwrap_or("Say hello.");
    let times = spec.get("times").and_then(Value::as_u64).unwrap_or(1);
    let expand = match spec.get("expand") {
        Some(list) => serde_json::from_value(list.clone())?,
        None => Vec::new(),
    };
    Ok(Case {
        command: String::from(command),
        args,
        prompt: prompt.repeat(usize::try_from(times)?),
        expand,
        cancel: spec.get("cancel").and_then(Value::as_str).map(String::from),
    })
}

fn request(store: &Store, thread: i64, root: &Path, case: &Case) -> anyhow::Result<Request> {
    Ok(Request {
        files: None,
        delegated: false,
        link_pulls: false,
        lean: false,
        profile: crate::Profile {
            name: String::from(if case.command == "codex" {
                "Codex"
            } else {
                "Claude"
            }),
            command: case.command.clone(),
            args: case.args.clone(),
            home: None,
            usage_file: None,
            usage_account: None,
        },
        roots: vec![root.display().to_string()],
        text: case.prompt.clone(),
        thread,
        watch: Some(Watch::new(store, thread, "turn", &case.prompt, None)?),
    })
}

/// Run one transcript the way `configured` and `communicate` run Claude Code.
async fn replay(
    root: &Path,
    transcript: &Path,
    store: &Store,
    thread: i64,
) -> anyhow::Result<Vec<String>> {
    let case = case(transcript)?;
    let req = request(store, thread, root, &case)?;
    let ids = strings(&std::fs::read(transcript)?, &case);
    let mut cmd = Command::new(root.join("fake/claude"));
    arguments(&mut cmd, &req);
    if let Some(format) = Format::detect(&req) {
        cmd.args(format.flags());
    }
    let mut child = cmd
        .env("FAKE_TRANSCRIPT", transcript)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .process_group(0)
        .spawn()?;
    let (mut lines, mut text, mut failure) = (Vec::new(), String::new(), None);
    let run = communicate(&mut child, case.prompt.clone(), &req, |event| {
        if let Err(e) = join(event, &ids, &mut text, &mut lines) {
            failure.get_or_insert(e);
        }
    });
    let outcome = tokio::time::timeout(Duration::from_secs(120), run).await?;
    if outcome.is_err() {
        child.start_kill()?;
    }
    child.wait().await?;
    if let Some(e) = failure {
        return Err(e);
    }
    flush(&mut text, &mut lines)?;
    lines.push(last(&outcome)?);
    Ok(lines)
}

/// The final line: the reply, or the error that ended the run.
fn last(outcome: &crate::Result<String>) -> anyhow::Result<String> {
    match outcome {
        Ok(reply) => object(&[
            ("event", Field::Text("reply")),
            ("text", Field::Text(reply)),
        ]),
        Err(e) => object(&[
            ("event", Field::Text("error")),
            ("message", Field::Text(&e.to_string())),
        ]),
    }
}

/// `execute` finds Claude Code on the path, so a cancelled turn runs in a
/// child test process whose path starts with the fake.
async fn cancelled_run(
    root: &Path,
    transcript: &Path,
    scratch: &Path,
) -> anyhow::Result<Vec<String>> {
    let bin = scratch.join("bin");
    if !bin.exists() {
        std::fs::create_dir_all(&bin)?;
        std::os::unix::fs::symlink(root.join("fake/claude"), bin.join("claude"))?;
        std::os::unix::fs::symlink(root.join("fake/codex"), bin.join("codex"))?;
        std::os::unix::fs::symlink(root.join("fake/codex"), bin.join("grok"))?;
    }
    // Plain cases name other commands, which the Claude fake stands in for.
    let link = bin.join(&case(transcript)?.command);
    if std::fs::symlink_metadata(&link).is_err() {
        std::os::unix::fs::symlink(root.join("fake/claude"), link)?;
    }
    let (hung, out, log) = (
        scratch.join("hung"),
        scratch.join("events"),
        scratch.join("cancelled requests"),
    );
    for stale in [&hung, &out, &log] {
        if stale.exists() {
            std::fs::remove_file(stale)?;
        }
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&path)))?;
    let status = Command::new(std::env::current_exe()?)
        .args(["--exact", CHILD, "--ignored", "--quiet", "--test-threads=1"])
        .env("PATH", path)
        .env("FAKE_TRANSCRIPT", transcript)
        .env("FAKE_HUNG", &hung)
        .env("KERN_REFERENCE_OUT", &out)
        .env("FAKE_LOG", &log)
        .stdout(Stdio::null())
        .status()
        .await?;
    anyhow::ensure!(
        status.success(),
        "{CHILD} failed for {}",
        transcript.display()
    );
    Ok(std::fs::read_to_string(&out)?
        .lines()
        .map(String::from)
        .collect())
}

/// Cancel once the fake has written its transcript and waits, after a pause
/// that lets every written line through first.
fn cancel_when_hung(hung: &Path, cancel: &AtomicBool, done: &AtomicBool) {
    for _ in 0..HANG_STEPS {
        if done.load(Ordering::Acquire) {
            return;
        }
        if hung.exists() {
            std::thread::sleep(Duration::from_millis(300));
            cancel.store(true, Ordering::Release);
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn transcripts(dir: &Path, extension: &str) -> anyhow::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir)?.take(MAX_CASES) {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == extension) {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

/// A store with one thread for the requests to watch.
fn store(dir: &Path) -> anyhow::Result<(Store, i64)> {
    std::fs::write(
        dir.join("providers.json"),
        r#"[{"name":"Claude","command":"claude","args":["-p"]}]"#,
    )?;
    let store = Store::at(dir)?;
    let thread = store.thread(1, "Claude", None)?;
    Ok((store, thread))
}

/// Write the lines as the reference, or note where they differ from it.
fn settle(
    lines: &[String],
    reference: &Path,
    write: bool,
    mismatched: &mut Vec<String>,
) -> anyhow::Result<()> {
    let mut text = lines.join("\n");
    text.push('\n');
    if write {
        if let Some(dir) = reference.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(reference, text)?;
    } else if std::fs::read_to_string(reference).ok().as_deref() != Some(text.as_str()) {
        mismatched.push(reference.display().to_string());
    }
    Ok(())
}

fn writing() -> bool {
    std::env::var_os("P3_KERN_REFERENCE").is_some_and(|v| v == "write")
}

fn named(dir: &Path, transcript: &Path) -> anyhow::Result<PathBuf> {
    let name = transcript
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("no file name"))?;
    Ok(dir.join(name))
}

#[tokio::test]
async fn claude_runs_match_the_kern_reference() -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("kern/provider");
    let dir = tempfile::tempdir()?;
    let (store, thread) = store(dir.path())?;
    let mut mismatched = Vec::new();
    for transcript in transcripts(&root.join("transcripts"), "jsonl")? {
        let lines = if case(&transcript)?.cancel.is_some() {
            cancelled_run(&root, &transcript, dir.path()).await?
        } else {
            replay(&root, &transcript, &store, thread).await?
        };
        let reference = named(&root.join("reference"), &transcript)?;
        settle(&lines, &reference, writing(), &mut mismatched)?;
    }
    anyhow::ensure!(mismatched.is_empty(), "reference differs: {mismatched:?}");
    Ok(())
}

/// Command lines that are not stream-json: `communicate` decodes their
/// output as plain text.
#[tokio::test]
async fn plain_runs_match_the_kern_reference() -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("kern/provider");
    let dir = tempfile::tempdir()?;
    let (store, thread) = store(dir.path())?;
    let mut mismatched = Vec::new();
    for transcript in transcripts(&root.join("transcripts/plain"), "out")? {
        let lines = if case(&transcript)?.cancel.is_some() {
            cancelled_run(&root, &transcript, dir.path()).await?
        } else {
            replay(&root, &transcript, &store, thread).await?
        };
        let name = transcript.with_extension("jsonl");
        let reference = named(&root.join("reference/plain"), &name)?;
        settle(&lines, &reference, writing(), &mut mismatched)?;
    }
    anyhow::ensure!(mismatched.is_empty(), "reference differs: {mismatched:?}");
    Ok(())
}

/// The request lines the client sent, as the fake logged them, with the
/// project folder written as `@ROOT@` so the reference does not name it.
fn sent(log: &Path, root: &Path, lines: &mut Vec<String>) -> anyhow::Result<()> {
    let text = match std::fs::read(log) {
        Ok(bytes) => String::from_utf8(bytes)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let folder = serde_json::to_string(&root.display().to_string())?;
    let folder = folder.trim_matches('"');
    for line in text.split_terminator('\n') {
        let line = line.replace(folder, "@ROOT@");
        lines.push(object(&[
            ("event", Field::Text("sent")),
            ("text", Field::Text(&line)),
        ])?);
    }
    Ok(())
}

/// Start the fake as `configured` starts Codex's app server or Grok's stdio
/// agent.
fn rpc_child(root: &Path, script: &Path, req: &Request, log: &Path) -> anyhow::Result<Child> {
    let mut cmd = Command::new(root.join("fake/codex"));
    if let Some(options) = grok::options(req) {
        cmd.args(["agent", "--no-leader"])
            .args(options)
            .arg("stdio");
    } else {
        anyhow::ensure!(codex::active(req), "{} is not active", script.display());
        cmd.arg("app-server");
    }
    Ok(cmd
        .current_dir(root)
        .env("FAKE_TRANSCRIPT", script)
        .env("FAKE_LOG", log)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .process_group(0)
        .spawn()?)
}

/// Run one script the way `codex::communicate` or `grok::communicate`
/// talks to the server.
async fn rpc_replay(
    root: &Path,
    script: &Path,
    (store, thread): (&Store, i64),
    log: &Path,
) -> anyhow::Result<Vec<String>> {
    let case = case(script)?;
    let req = request(store, thread, root, &case)?;
    let ids = strings(&std::fs::read(script)?, &case);
    if log.exists() {
        std::fs::remove_file(log)?;
    }
    let mut child = rpc_child(root, script, &req, log)?;
    let (mut lines, mut failure) = (Vec::new(), None);
    let run = async {
        let mut emit = |event: Output<'_>| {
            if let Err(e) = record(event, &ids, &mut lines) {
                failure.get_or_insert(e);
            }
        };
        if case.command == "grok" {
            grok::communicate(&req, &mut child, &case.prompt, &mut emit).await
        } else {
            codex::communicate(&req, &mut child, &case.prompt, &mut emit).await
        }
    };
    let outcome = tokio::time::timeout(Duration::from_secs(120), run)
        .await
        .map_err(|_| anyhow::anyhow!("{} did not finish", script.display()))?;
    if outcome.is_err() {
        child.start_kill()?;
    }
    child.wait().await?;
    if let Some(e) = failure {
        return Err(e);
    }
    lines.push(last(&outcome)?);
    sent(log, root, &mut lines)?;
    Ok(lines)
}

/// Every script under `transcripts/KIND` against `reference/KIND`.
async fn rpc_runs(kind: &str) -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("kern/provider")
        .canonicalize()?;
    let dir = tempfile::tempdir()?;
    let (store, thread) = store(dir.path())?;
    let log = dir.path().join("requests");
    let mut mismatched = Vec::new();
    for script in transcripts(&root.join("transcripts").join(kind), "jsonl")? {
        let lines = if case(&script)?.cancel.is_some() {
            cancelled_run(&root, &script, dir.path()).await?
        } else {
            rpc_replay(&root, &script, (&store, thread), &log).await?
        };
        let reference = named(&root.join("reference").join(kind), &script)?;
        settle(&lines, &reference, writing(), &mut mismatched)?;
    }
    anyhow::ensure!(mismatched.is_empty(), "reference differs: {mismatched:?}");
    Ok(())
}

#[tokio::test]
async fn codex_runs_match_the_kern_reference() -> anyhow::Result<()> {
    rpc_runs("codex").await
}

#[tokio::test]
async fn grok_runs_match_the_kern_reference() -> anyhow::Result<()> {
    rpc_runs("grok").await
}

/// What P3 reports for each text in `serde/inputs.jsonl` when an event line
/// holds it: `ok` for JSON, otherwise `serde_json`'s message.
#[test]
fn serde_messages_match_the_kern_reference() -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("kern/provider");
    let inputs = std::fs::read_to_string(root.join("serde/inputs.jsonl"))?;
    let mut lines = Vec::new();
    for line in inputs.lines().take(MAX_TEXTS) {
        let text: String = serde_json::from_str(line)?;
        let result = match serde_json::from_str::<Value>(&text) {
            Ok(_) => "ok".to_owned(),
            Err(e) => crate::Error::from(e).to_string(),
        };
        lines.push(serde_json::to_string(&result)?);
    }
    anyhow::ensure!(lines.len() < MAX_TEXTS, "too many texts");
    let mut mismatched = Vec::new();
    let reference = root.join("reference/serde.jsonl");
    settle(&lines, &reference, writing(), &mut mismatched)?;
    anyhow::ensure!(mismatched.is_empty(), "reference differs: {mismatched:?}");
    Ok(())
}

/// One cancelled Claude, Codex or Grok turn through `execute`, run by
/// `cancelled_run`.
#[test]
#[ignore = "the kern reference tests run it for cancelled turns"]
fn cancelled_turn() -> anyhow::Result<()> {
    let var = |key| std::env::var_os(key).map(PathBuf::from);
    let (Some(transcript), Some(hung), Some(out)) = (
        var("FAKE_TRANSCRIPT"),
        var("FAKE_HUNG"),
        var("KERN_REFERENCE_OUT"),
    ) else {
        return Ok(());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("kern/provider")
        .canonicalize()?;
    let case = case(&transcript)?;
    let dir = tempfile::tempdir()?;
    std::fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Claude","command":"claude","args":["-p"]}]"#,
    )?;
    let store = Store::at(dir.path())?;
    let thread = store.thread(1, "Claude", None)?;
    let req = request(&store, thread, &root, &case)?;
    let ids = strings(&std::fs::read(&transcript)?, &case);
    let cancel = AtomicBool::new(case.cancel.as_deref() == Some("before"));
    let done = AtomicBool::new(false);
    let (mut lines, mut text, mut failure) = (Vec::new(), String::new(), None);
    let outcome = std::thread::scope(|scope| {
        if case.cancel.as_deref() == Some("hung") {
            scope.spawn(|| cancel_when_hung(&hung, &cancel, &done));
        }
        let outcome = execute(&req, &cancel, |event| {
            if let Err(e) = join(event, &ids, &mut text, &mut lines) {
                failure.get_or_insert(e);
            }
        });
        done.store(true, Ordering::Release);
        outcome
    });
    if let Some(e) = failure {
        return Err(e);
    }
    flush(&mut text, &mut lines)?;
    lines.push(last(&outcome)?);
    if (case.command == "codex" || case.command == "grok")
        && let Some(log) = var("FAKE_LOG")
    {
        sent(&log, &root, &mut lines)?;
    }
    lines.push(String::new());
    std::fs::write(out, lines.join("\n"))?;
    Ok(())
}

/// Turns that only `execute`'s hour limit ends, under `transcripts/limit`.
/// Each runs for the whole hour, so they run side by side and only when
/// asked.
#[tokio::test]
#[ignore = "each case runs for the hour the time limit allows"]
async fn time_limits_match_the_kern_reference() -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("kern/provider")
        .canonicalize()?;
    let folder = root.join("transcripts/limit");
    let mut cases = transcripts(&folder, "jsonl")?;
    cases.extend(transcripts(&folder, "out")?);
    let mut runs = tokio::task::JoinSet::new();
    for transcript in cases {
        let (root, dir) = (root.clone(), tempfile::tempdir()?);
        runs.spawn(async move {
            let lines = cancelled_run(&root, &transcript, dir.path()).await;
            (transcript, lines)
        });
    }
    let mut mismatched = Vec::new();
    while let Some(joined) = runs.join_next().await {
        let (transcript, lines) = joined?;
        let reference = named(
            &root.join("reference/limit"),
            &transcript.with_extension("jsonl"),
        )?;
        settle(&lines?, &reference, writing(), &mut mismatched)?;
    }
    anyhow::ensure!(mismatched.is_empty(), "reference differs: {mismatched:?}");
    Ok(())
}
