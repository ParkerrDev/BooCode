//! The web chat adapter owns the signed-in session. Only the complete answer
//! crosses the provider boundary. Each turn gets its edited local context once.
mod turn;
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    io::{self, Read, Write},
    process::{self, Child, Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

fn limited(source: impl Read, limit: u64) -> Result<String> {
    let mut text = String::new();
    let bytes = source
        .take(limit.saturating_add(1))
        .read_to_string(&mut text)?;
    ensure!(u64::try_from(bytes)? <= limit, "ChatGPT message too long");
    Ok(text)
}

fn exchange(child: &mut Child, prompt: &str) -> Result<String> {
    let mut input = child.stdin.take().context("missing ChatGPT input")?;
    input.write_all(prompt.as_bytes())?;
    drop(input);
    let output = child.stdout.take().context("missing ChatGPT output")?;
    limited(output, 8 * 1024 * 1024)
}

fn ask(prompt: &str) -> Result<String> {
    let turn = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let name = format!("omarchycode-{}-{turn}", process::id());
    let mut child = Command::new("chatgpt-agent")
        .args([
            "new",
            &name,
            "-",
            "--json",
            "--keep",
            "--no-window",
            "--close-window",
            "--timeout",
            "3500",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("install the signed-in chatgpt-agent adapter first")?;
    let reply = exchange(&mut child, prompt);
    if reply.is_err() {
        let _terminated = child.kill();
    }
    let status = child.wait()?;
    let output = reply?;
    ensure!(
        status.success(),
        "ChatGPT could not complete {name}. Check chatgpt-agent status before retrying"
    );
    let value: Value = serde_json::from_str(&output).context("invalid chatgpt-agent response")?;
    ensure!(
        value.get("chat").and_then(Value::as_str) == Some(name.as_str()),
        "mismatched ChatGPT turn"
    );
    ensure!(
        value.get("failed") == Some(&Value::Bool(false)),
        "ChatGPT turn failed"
    );
    value
        .get("text")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .context("no final ChatGPT answer")
}

fn main() -> Result<()> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("turn")) {
        let payload = limited(io::stdin().lock(), 1_048_576)?;
        writeln!(io::stdout().lock(), "{}", turn::normalize(&payload)?)?;
        return Ok(());
    }
    let prompt = limited(io::stdin().lock(), 262_144)?;
    if prompt.trim().is_empty() {
        bail!("enter a prompt on stdin")
    }
    let result = ask(&prompt)?;
    io::stdout().lock().write_all(result.as_bytes())?;
    Ok(())
}
