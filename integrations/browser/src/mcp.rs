//! A single tool with a closed action vocabulary, available over MCP stdio.
use crate::wire;
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use std::path::Path;

fn tool(socket: &Path, args: &Value) -> Value {
    let result = if args.get("name") == Some(&json!("shared_tab")) {
        let action = args
            .pointer("/arguments/action")
            .and_then(Value::as_str)
            .unwrap_or("");
        let target = args.pointer("/arguments/target").and_then(Value::as_str);
        wire::call(socket, action, target)
    } else {
        Err(anyhow::anyhow!("unknown tool"))
    };
    match result {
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
