//! A fake MCP server for mcp-lazy's integration tests.
//!
//! Flags:
//!   --tools-file F   comma-separated tool names (read at each tools/list)
//!   --mark F         append one line to F at every start
//!   --fail-file F    exit 1 at start when F exists
//!   anything else    ignored (lets tests change the command line)
//!
//! Tools: `echo` returns its `text` argument; `ask` sends progress and log
//! notifications and a sampling request, then returns the client's answer;
//! `crash` exits with status 3 without answering.

use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::{BufRead, Write};
use std::path::PathBuf;

use serde_json::{Value, json};

const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const PAGE: usize = 2;
const MAX_LINES: usize = 1_000_000;

struct Input {
    lines: Box<dyn Iterator<Item = String>>,
    backlog: VecDeque<String>,
}

#[derive(Default)]
struct Flags {
    tools_file: Option<PathBuf>,
    mark: Option<PathBuf>,
    fail_file: Option<PathBuf>,
}

fn flags() -> Flags {
    let mut flags = Flags::default();
    let mut args = std::env::args_os().skip(1).take(64);
    while let Some(arg) = args.next() {
        let slot = match arg.to_str() {
            Some("--tools-file") => &mut flags.tools_file,
            Some("--mark") => &mut flags.mark,
            Some("--fail-file") => &mut flags.fail_file,
            _ => continue,
        };
        *slot = args.next().map(PathBuf::from);
    }
    flags
}

fn send(message: &Value) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{message}").ok();
    out.flush().ok();
}

fn tool_names(flags: &Flags) -> Vec<String> {
    let text = flags
        .tools_file
        .as_ref()
        .and_then(|f| std::fs::read_to_string(f).ok());
    let text = text.unwrap_or_else(|| "echo".to_owned());
    text.trim()
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn tools_page(flags: &Flags, params: &Value) -> Value {
    let names = tool_names(flags);
    let start: usize = params
        .get("cursor")
        .and_then(Value::as_str)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    let end = start.saturating_add(PAGE).min(names.len());
    let page: Vec<Value> = names
        .get(start..end)
        .unwrap_or_default()
        .iter()
        .map(|n| json!({"name": n, "inputSchema": {"type": "object"}}))
        .collect();
    let mut result = json!({ "tools": page });
    if let (true, Some(object)) = (end < names.len(), result.as_object_mut()) {
        object.insert("nextCursor".into(), json!(end.to_string()));
    }
    result
}

fn initialize(params: &Value) -> Value {
    let asked = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or("");
    let version = VERSIONS
        .iter()
        .find(|v| **v == asked)
        .copied()
        .unwrap_or("2025-11-25");
    json!({
        "protocolVersion": version,
        "capabilities": {"tools": {"listChanged": true}, "prompts": {}, "resources": {}},
        "serverInfo": {"name": "fake", "version": "1.0.0"},
        "instructions": "a fake server",
    })
}

fn ask(input: &mut Input, params: &Value) -> Value {
    if let Some(token) = params.pointer("/_meta/progressToken") {
        send(
            &json!({"jsonrpc": "2.0", "method": "notifications/progress", "params": {"progressToken": token, "progress": 1}}),
        );
    }
    send(
        &json!({"jsonrpc": "2.0", "method": "notifications/message", "params": {"level": "info", "data": "asking"}}),
    );
    send(
        &json!({"jsonrpc": "2.0", "id": "srv-1", "method": "sampling/createMessage", "params": {"messages": [], "maxTokens": 1}}),
    );
    let mut deferred = Vec::new();
    let mut answer = None;
    for _ in 0..MAX_LINES {
        let Some(line) = input.lines.next() else {
            break;
        };
        let parsed = serde_json::from_str::<Value>(&line).ok();
        if let Some(m) =
            parsed.filter(|m| m.get("id") == Some(&json!("srv-1")) && m.get("method").is_none())
        {
            answer = m.get("result").cloned();
            break;
        }
        deferred.push(line);
    }
    input.backlog.extend(deferred);
    let text = answer.unwrap_or(Value::Null).to_string();
    json!({"content": [{"type": "text", "text": text}]})
}

fn call(input: &mut Input, params: &Value) -> Value {
    match params.get("name").and_then(Value::as_str) {
        Some("crash") => std::process::exit(3),
        Some("ask") => ask(input, params),
        _ => {
            let text = params
                .pointer("/arguments/text")
                .cloned()
                .unwrap_or(Value::Null);
            json!({"content": [{"type": "text", "text": text}]})
        }
    }
}

fn answer(flags: &Flags, input: &mut Input, method: &str, params: &Value) -> Result<Value, Value> {
    match method {
        "initialize" => Ok(initialize(params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tools_page(flags, params)),
        "prompts/list" => Ok(json!({"prompts": [{"name": "p1"}]})),
        "resources/list" => Ok(json!({"resources": []})),
        "tools/call" => Ok(call(input, params)),
        _ => Err(json!({"code": -32601, "message": "Method not found"})),
    }
}

fn main() {
    let flags = flags();
    if let Some(mark) = &flags.mark
        && let Ok(mut file) = OpenOptions::new().create(true).append(true).open(mark)
    {
        writeln!(file, "started {}", std::process::id()).ok();
    }
    if flags.fail_file.as_ref().is_some_and(|f| f.exists()) {
        std::process::exit(1);
    }
    let stdin = std::io::stdin();
    let lines = Box::new(stdin.lock().lines().map_while(Result::ok).take(MAX_LINES));
    let mut input = Input {
        lines,
        backlog: VecDeque::new(),
    };
    for _ in 0..MAX_LINES {
        let Some(line) = input.backlog.pop_front().or_else(|| input.lines.next()) else {
            break;
        };
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let (Some(id), Some(method)) = (
            message.get("id"),
            message.get("method").and_then(Value::as_str),
        ) else {
            continue;
        };
        let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
        let reply = match answer(&flags, &mut input, method, &params) {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(error) => json!({"jsonrpc": "2.0", "id": id, "error": error}),
        };
        send(&reply);
    }
}
