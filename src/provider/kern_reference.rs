//! Freezes what one Claude Code run turns into, for the Kern port in
//! `kern/provider`. Each transcript there is replayed by a fake command line
//! through the real `communicate` and `native::read` path. Every output event
//! becomes one normalized JSON line, followed by the reply or the error. With
//! `P3_KERN_REFERENCE=write` the lines replace `kern/provider/reference`;
//! otherwise they must match it. A transcript whose case names `cancel` runs
//! through the whole `execute` path instead, in a child test process.
use super::{arguments, communicate, execute, native::Format};
use crate::{Output, Store, Tool, ToolState, run::Request, statistics::ModelUsage, turn::Watch};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::process::Command;

const MAX_CASES: usize = 1024;
const MAX_STRINGS: usize = 1 << 20;
/// Longer strings are written as their length and FNV-1a hash.
const LONG: usize = 4096;
/// The ignored test that runs one cancelled turn.
const CHILD: &str = "provider::kern_reference::cancelled_claude_run";
/// How long to wait, in 10 ms steps, for the fake to stop and wait.
const HANG_STEPS: u32 = 3000;

enum Field<'a> {
    Text(&'a str),
    Number(u64),
}

struct Case {
    args: Vec<String>,
    prompt: String,
    expand: Vec<(String, String, usize)>,
    /// `before` cancels before the run starts, `hung` once the fake waits.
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
    let id = ids
        .iter()
        .find(|id| debug.contains(blake3::hash(id.as_bytes()).to_hex().as_str()))
        .ok_or_else(|| anyhow::anyhow!("no transcript string matches {debug}"))?;
    let mut fields = vec![
        ("event", Field::Text("tool")),
        ("name", Field::Text(&t.name)),
        ("state", Field::Text(state(t.state))),
        ("detail", Field::Text(&t.detail)),
    ];
    if let Some(ms) = t.elapsed_ms {
        fields.push(("elapsed", Field::Number(u64::from(ms))));
    }
    fields.push(("id", Field::Text(id)));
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
    let args = match spec.get("args") {
        Some(list) => serde_json::from_value(list.clone())?,
        None => vec![String::from("-p")],
    };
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
            name: String::from("Claude"),
            command: String::from("claude"),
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
    let mut lines = Vec::new();
    let mut failure = None;
    let run = communicate(&mut child, case.prompt.clone(), &req, |event| {
        if let Err(e) = record(event, &ids, &mut lines) {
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
    }
    let (hung, out) = (scratch.join("hung"), scratch.join("events"));
    for stale in [&hung, &out] {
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

fn transcripts(dir: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir)?.take(MAX_CASES) {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "jsonl") {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

#[tokio::test]
async fn claude_runs_match_the_kern_reference() -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("kern/provider");
    let write = std::env::var_os("P3_KERN_REFERENCE").is_some_and(|v| v == "write");
    let dir = tempfile::tempdir()?;
    std::fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Claude","command":"claude","args":["-p"]}]"#,
    )?;
    let store = Store::at(dir.path())?;
    let thread = store.thread(1, "Claude", None)?;
    let mut mismatched = Vec::new();
    for transcript in transcripts(&root.join("transcripts"))? {
        let lines = if case(&transcript)?.cancel.is_some() {
            cancelled_run(&root, &transcript, dir.path()).await?
        } else {
            replay(&root, &transcript, &store, thread).await?
        };
        let mut text = lines.join("\n");
        text.push('\n');
        let name = transcript.with_extension("jsonl");
        let name = name
            .file_name()
            .ok_or_else(|| anyhow::anyhow!("no file name"))?;
        let reference = root.join("reference").join(name);
        if write {
            std::fs::create_dir_all(root.join("reference"))?;
            std::fs::write(&reference, text)?;
        } else if std::fs::read_to_string(&reference).ok().as_deref() != Some(text.as_str()) {
            mismatched.push(reference.display().to_string());
        }
    }
    anyhow::ensure!(mismatched.is_empty(), "reference differs: {mismatched:?}");
    Ok(())
}

/// One cancelled turn through `execute`, run by `cancelled_run`.
#[test]
#[ignore = "claude_runs_match_the_kern_reference runs it for cancelled turns"]
fn cancelled_claude_run() -> anyhow::Result<()> {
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
    let (mut lines, mut failure) = (Vec::new(), None);
    let outcome = std::thread::scope(|scope| {
        scope.spawn(|| cancel_when_hung(&hung, &cancel, &done));
        let outcome = execute(&req, &cancel, |event| {
            if let Err(e) = record(event, &ids, &mut lines) {
                failure.get_or_insert(e);
            }
        });
        done.store(true, Ordering::Release);
        outcome
    });
    if let Some(e) = failure {
        return Err(e);
    }
    lines.push(last(&outcome)?);
    lines.push(String::new());
    std::fs::write(out, lines.join("\n"))?;
    Ok(())
}
