//! Grok's stdio agent can ask about individual tool calls during a turn.
mod reply;
use super::{missing, structured::permission};
use crate::{
    Output, Result, Tool, ToolState, check,
    rpc::invalid,
    run::Request,
    work::{answered, asked},
};
use reply::Reply;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines, Take},
    process::{Child, ChildStdin, ChildStdout},
};

/// Only translate the stock profile and model picker flags. Custom commands
/// keep their own sandbox, permission and transport choices.
pub(super) fn options(req: &Request) -> Option<&[String]> {
    let [flag, path, options @ ..] = req.profile.args.as_slice() else {
        return None;
    };
    if req.watch.is_none()
        || req.profile.command != "grok"
        || flag != "--prompt-file"
        || path != "/dev/stdin"
    {
        return None;
    }
    match options {
        [] => Some(options),
        [model, _] if model == "--model" => Some(options),
        [model, _, effort, _] if model == "--model" && effort == "--reasoning-effort" => {
            Some(options)
        }
        _ => None,
    }
}

struct Client {
    input: ChildStdin,
    output: Lines<BufReader<Take<ChildStdout>>>,
    session: String,
    answer: Reply,
    /// The agent's own list is shown.
    plan: bool,
}

fn field<'a>(data: &'a Value, path: &str) -> Result<&'a str> {
    data.pointer(path)
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| invalid("Missing field in Grok agent response"))
}

fn option<'a>(request: &'a Value, kind: &str) -> Option<&'a str> {
    request
        .get("options")?
        .as_array()?
        .iter()
        .take(32)
        .find(|o| o.get("kind").and_then(Value::as_str) == Some(kind))?
        .get("optionId")?
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 256)
}

async fn decide(req: &Request, params: &Value, emit: &mut impl FnMut(Output<'_>)) -> Result<Value> {
    let call = params
        .get("toolCall")
        .ok_or_else(|| invalid("Missing Grok permission details"))?;
    let title = field(call, "/title").unwrap_or("Tool request");
    let detail = call
        .get("rawInput")
        .filter(|v| !v.is_null())
        .map_or_else(String::new, Value::to_string);
    let description = format!("Grok · {title} {detail}");
    let allow = if description.len() <= 8192
        && (title != "Tool request" || !detail.is_empty())
        && let Some(choice) = option(params, "allow_once")
        && Some(choice) != option(params, "reject_once")
        && permission(req, &description, emit).await?
    {
        Some(choice)
    } else {
        option(params, "reject_once")
    };
    Ok(allow.map_or_else(
        || json!({"outcome":{"outcome":"cancelled"}}),
        |id| json!({"outcome":{"outcome":"selected","optionId":id}}),
    ))
}

impl Client {
    async fn send(&mut self, data: Value) -> Result<()> {
        self.input.write_all(format!("{data}\n").as_bytes()).await?;
        Ok(())
    }

    fn update(&mut self, params: &Value, emit: &mut impl FnMut(Output<'_>)) -> Result<()> {
        let Some(update) = params.get("update") else {
            return Ok(());
        };
        match field(update, "/sessionUpdate")? {
            "agent_message_chunk"
                if update.pointer("/content/type").and_then(Value::as_str) == Some("text") =>
            {
                let part = update
                    .pointer("/content/text")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                self.answer.push(part, emit)?;
            }
            "tool_call" | "tool_call_update" => {
                let state = match field(update, "/status").unwrap_or("") {
                    "completed" => ToolState::Completed,
                    "failed" => ToolState::Failed,
                    _ => ToolState::Running,
                };
                let label = field(update, "/title").unwrap_or("Grok tool");
                let id = field(update, "/toolCallId")?;
                self.answer.tool(id, state, emit)?;
                let input = update.get("rawInput").map_or_default(asked);
                let output = update.get("content").map_or_default(answered);
                let tool = Tool::new(label, state).carry(&input, &output).identify(id);
                emit(Output::Tool(&tool));
            }
            "plan" if self.plan => super::steps::whole(update.get("entries"), emit),
            _ => (),
        }
        Ok(())
    }

    async fn incoming(
        &mut self,
        req: &Request,
        data: &Value,
        method: &str,
        emit: &mut impl FnMut(Output<'_>),
    ) -> Result<()> {
        let params = data.get("params").unwrap_or(&Value::Null);
        let matches = !self.session.is_empty()
            && params.get("sessionId").and_then(Value::as_str) == Some(&self.session);
        if let Some(id) = data.get("id") {
            let reply = if matches && method == "session/request_permission" {
                self.answer.boundary(emit);
                let result = decide(req, params, emit).await?;
                json!({"jsonrpc":"2.0","id":id,"result":result})
            } else {
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unsupported request"}})
            };
            self.send(reply).await?;
        } else if matches && method == "session/update" {
            self.update(params, emit)?;
        }
        Ok(())
    }

    async fn call(
        &mut self,
        req: &Request,
        (id, method): (u8, &str),
        params: Value,
        emit: &mut impl FnMut(Output<'_>),
    ) -> Result<Value> {
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .await?;
        for _ in 0..262_144 {
            let line = self
                .output
                .next_line()
                .await?
                .ok_or_else(|| invalid("Grok disconnected before finishing the turn"))?;
            let mut data: Value = serde_json::from_str(&line)?;
            if let Some(event) = data.get("method").and_then(Value::as_str) {
                self.incoming(req, &data, event, emit).await?;
                continue;
            }
            check(
                data.get("id").and_then(Value::as_u64) == Some(u64::from(id)),
                "Unexpected Grok response",
            )?;
            if let Some(error) = data.get("error") {
                let message = field(error, "/message")
                    .unwrap_or("Request failed")
                    .chars()
                    .take(400)
                    .collect::<String>();
                return Err(crate::Error::Invalid(format!("Grok {method} · {message}")));
            }
            return data
                .get_mut("result")
                .map(Value::take)
                .ok_or_else(|| invalid("Missing Grok response"));
        }
        Err(invalid("Grok exceeded the event limit"))
    }
}

pub(super) async fn communicate(
    req: &Request,
    child: &mut Child,
    text: &str,
    mut emit: impl FnMut(Output<'_>),
) -> Result<String> {
    let mut client = Client {
        input: child.stdin.take().ok_or_else(missing)?,
        output: BufReader::new(child.stdout.take().ok_or_else(missing)?.take(33_554_432)).lines(),
        session: String::new(),
        answer: Reply::default(),
        plan: req.planned(),
    };
    let init = json!({"protocolVersion":1,"clientCapabilities":{},"clientInfo":{"name":"p3code","version":env!("CARGO_PKG_VERSION")}});
    let response = client.call(req, (1, "initialize"), init, &mut emit).await?;
    check(
        response.get("protocolVersion").and_then(Value::as_u64) == Some(1),
        "Incompatible Grok agent protocol",
    )?;
    let servers = req.control.as_ref().map(crate::mcp::Attachment::protocol);
    let servers = servers.unwrap_or_else(|| json!([]));
    let start = json!({"cwd":req.roots.first().ok_or_else(missing)?,"mcpServers":servers});
    let session = client
        .call(req, (2, "session/new"), start, &mut emit)
        .await?;
    client.session = field(&session, "/sessionId")?.to_owned();
    let prompt = json!({"sessionId":client.session,"prompt":[{"type":"text","text":text}]});
    let result = client
        .call(req, (3, "session/prompt"), prompt, &mut emit)
        .await?;
    let reason = field(&result, "/stopReason")?;
    let answer = client.answer.finish(reason)?;
    drop(client.input);
    match tokio::time::timeout(std::time::Duration::from_secs(2), child.wait()).await {
        Ok(status) => {
            status?;
        }
        Err(_) => child.kill().await?,
    }
    emit(Output::Confirmed(&answer));
    Ok(answer)
}
