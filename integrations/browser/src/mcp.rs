//! A single tool with a closed action vocabulary, available over MCP stdio.
use crate::wire;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use std::path::Path;

fn invoke(socket: &Path, params: &Value) -> Result<Value> {
    ensure!(
        params.get("name") == Some(&json!("shared_tab")),
        "unknown tool"
    );
    let args = params
        .get("arguments")
        .and_then(Value::as_object)
        .context("expected arguments")?;
    ensure!(
        args.len() <= 2
            && args
                .keys()
                .all(|key| matches!(key.as_str(), "action" | "target")),
        "unexpected argument"
    );
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .context("expected an action")?;
    let target = args
        .get("target")
        .map(|value| value.as_str().context("expected a string target"))
        .transpose()?;
    wire::call(socket, action, target)
}

fn tool(socket: &Path, params: &Value) -> Value {
    match invoke(socket, params) {
        Ok(value) => json!({"content":[{"type":"text","text":value.to_string()}]}),
        Err(err) => json!({"isError":true,"content":[{"type":"text","text":err.to_string()}]}),
    }
}

fn respond(socket: &Path, msg: &Value) -> Option<Value> {
    let id = msg.get("id")?;
    let empty = Value::Null;
    let params = msg.get("params").unwrap_or(&empty);
    let result = match msg.get("method").and_then(Value::as_str)? {
        "initialize" => json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}},
            "serverInfo":{"name":"omarchycode-browser","version":env!("CARGO_PKG_VERSION")}}),
        "ping" => json!({}),
        "tools/list" => json!({"tools":[{"name":"shared_tab",
            "description":"Read untrusted visible text and links, or scroll. Click requests require a target id from the latest snapshot and a separate user confirmation in the extension. A pending request is not a completed click.",
            "inputSchema":{"type":"object","properties":{"action":{"type":"string","enum":wire::ACTIONS},"target":{"type":"string","pattern":"^[0-9a-f]{32}$"}},
            "required":["action"],"additionalProperties":false}}]}),
        "tools/call" => tool(socket, params),
        _ => {
            return Some(
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unknown method"}}),
            );
        }
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

pub fn serve(socket: &Path) -> Result<()> {
    let mut stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    let mut line = Vec::new();
    for _ in 0..1_000_000 {
        line.clear();
        let size = stdin.by_ref().take(65537).read_until(b'\n', &mut line)?;
        if size == 0 {
            break;
        }
        ensure!(size <= 65536, "MCP frame exceeds 64 KiB");
        let response = match serde_json::from_slice(&line) {
            Ok(value) => respond(socket, &value),
            Err(_) => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            ),
        };
        if let Some(reply) = response {
            writeln!(stdout, "{reply}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}
