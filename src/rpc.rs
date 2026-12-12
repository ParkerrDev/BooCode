use crate::{Error, Result, check};
use serde_json::Value;
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
};

pub(crate) fn invalid(message: &str) -> Error {
    Error::Invalid(message.to_owned())
}

pub(crate) async fn exchange(cmd: Command, input: Option<&Value>) -> Result<String> {
    bounded(cmd, input, Duration::from_secs(12)).await
}

pub(crate) async fn bounded(
    mut cmd: Command,
    input: Option<&Value>,
    limit: Duration,
) -> Result<String> {
    let mut child = cmd
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| invalid("Missing RPC input"))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| invalid("Missing RPC output"))?
        .take(1_048_577);
    let mut text = String::new();
    tokio::time::timeout(limit, async {
        if let Some(body) = input {
            stdin.write_all(format!("{body}\n").as_bytes()).await?;
        }
        drop(stdin);
        stdout.read_to_string(&mut text).await?;
        check(text.len() <= 1_048_576, "RPC response exceeds one MiB")?;
        let status = child.wait().await?;
        check(
            status.success()
                || (input.is_some()
                    && serde_json::from_str::<Value>(&text)
                        .is_ok_and(|v| v.get("type").and_then(Value::as_str) == Some("error"))),
            "RPC process failed",
        )?;
        Ok(text)
    })
    .await
    .map_err(|_| invalid("RPC timed out"))?
}

pub(crate) async fn protocol(mut cmd: Command, required: &[&str]) -> Result<()> {
    cmd.arg("protocol");
    let version: Value = serde_json::from_str(&exchange(cmd, None).await?)?;
    check(
        version.get("version").and_then(Value::as_u64) == Some(1),
        "Unsupported protocol version",
    )?;
    let caps = version
        .get("capabilities")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("Missing capabilities"))?;
    check(
        required
            .iter()
            .all(|op| caps.iter().any(|v| v.as_str() == Some(op))),
        "Required RPC capability unavailable",
    )
}

pub(crate) fn event(line: &str, id: &str) -> Result<Value> {
    let v: Value = serde_json::from_str(line)?;
    check(
        v.get("id").and_then(Value::as_str) == Some(id)
            && v.get("version").and_then(Value::as_u64) == Some(1),
        "Mismatched RPC reply",
    )?;
    if v.get("type").and_then(Value::as_str) == Some("error") {
        let reason = string(&v, "message")?
            .chars()
            .filter(|c| !c.is_control())
            .take(512)
            .collect();
        return Err(Error::Invalid(reason));
    }
    Ok(v)
}

pub(crate) fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("Malformed RPC event"))
}
