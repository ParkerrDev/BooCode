//! A single tool with a closed action vocabulary, available over MCP stdio.
use crate::wire;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;

fn invoke(socket: &Path, params: &Value) -> Result<UnixStream> {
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
    wire::request(socket, action, target)
}

fn tool(result: Result<Value>) -> Value {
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
            "description":"Read untrusted visible text and links, or scroll. Use follow with a link id from the latest snapshot to wait up to 45 seconds for user review. Only opened means navigation was requested. The destination needs a fresh grant. Do not retry a denial. Click returns pending immediately.",
            "inputSchema":{"type":"object","properties":{"action":{"type":"string","enum":wire::ACTIONS},"target":{"type":"string","pattern":"^[0-9a-f]{32}$"}},
            "required":["action"],"additionalProperties":false}}]}),
        "tools/call" => tool(invoke(socket, params).and_then(wire::response)),
        _ => {
            return Some(
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unknown method"}}),
            );
        }
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

fn emit(reply: &Value) -> Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{reply}")?;
    Ok(stdout.flush()?)
}

struct Waiting {
    id: Value,
    stream: UnixStream,
    finished: Arc<AtomicBool>,
    worker: JoinHandle<Result<()>>,
}

impl Waiting {
    fn start(socket: &Path, id: &Value, params: &Value) -> Result<Self> {
        let stream = invoke(socket, params)?;
        let reader = stream.try_clone()?;
        let finished = Arc::new(AtomicBool::new(false));
        let done = finished.clone();
        let key = id.clone();
        let worker = std::thread::Builder::new()
            .name("link-decision".into())
            .spawn(move || {
                let result = tool(wire::response(reader));
                if !done.swap(true, Ordering::AcqRel) {
                    emit(&json!({"jsonrpc":"2.0","id":key,"result":result}))?;
                }
                Ok(())
            })?;
        Ok(Self {
            id: id.clone(),
            stream,
            finished,
            worker,
        })
    }

    fn close(self) -> Result<()> {
        if !self.finished.swap(true, Ordering::AcqRel) {
            let _ = self.stream.shutdown(Shutdown::Both);
        }
        self.worker
            .join()
            .map_err(|_| anyhow::anyhow!("link review failed"))?
    }
}

fn route(socket: &Path, msg: &Value, waiting: &mut Option<Waiting>) -> Result<()> {
    let method = msg.get("method").and_then(Value::as_str);
    let cancel = method == Some("notifications/cancelled") && msg.get("id").is_none();
    if let Some(call) = waiting
        && (call.finished.load(Ordering::Acquire)
            || (cancel && msg.pointer("/params/requestId") == Some(&call.id)))
        && let Some(old) = waiting.take()
    {
        old.close()?;
    }
    if method == Some("tools/call")
        && msg
            .pointer("/params/arguments/action")
            .and_then(Value::as_str)
            == Some("follow")
        && let (Some(id), Some(params)) = (msg.get("id"), msg.get("params"))
    {
        let start = if waiting.is_some() {
            Err(anyhow::anyhow!("a link request is awaiting review"))
        } else {
            Waiting::start(socket, id, params)
        };
        match start {
            Ok(call) => *waiting = Some(call),
            Err(e) => emit(&json!({"jsonrpc":"2.0","id":id,"result":tool(Err(e))}))?,
        }
    } else if let Some(reply) = respond(socket, msg) {
        emit(&reply)?;
    }
    Ok(())
}

pub fn serve(socket: &Path) -> Result<()> {
    let mut stdin = io::stdin().lock();
    let mut waiting = None;
    let mut line = Vec::new();
    for _ in 0..1_000_000 {
        line.clear();
        let size = stdin.by_ref().take(65537).read_until(b'\n', &mut line)?;
        if size == 0 {
            break;
        }
        ensure!(size <= 65536, "MCP frame exceeds 64 KiB");
        match serde_json::from_slice(&line) {
            Ok(value) => route(socket, &value, &mut waiting)?,
            Err(_) => emit(
                &json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            )?,
        }
    }
    if let Some(call) = waiting {
        call.close()?;
    }
    Ok(())
}
