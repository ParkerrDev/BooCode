mod claude;
mod creation;
mod pace;
use super::{Request, missing, steps};
use crate::{
    MAX_REPLY_BYTES, Output, Result, Tool, ToolState, check,
    rpc::invalid,
    work::{answered, asked},
};
use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::{ChildStdin, ChildStdout},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    Claude,
    OpenCode,
}

impl Format {
    pub fn detect(req: &Request) -> Option<Self> {
        req.watch.as_ref()?;
        let (first, mut rest) = req.profile.args.split_first()?;
        let format = match (req.profile.command.as_str(), first.as_str()) {
            ("claude", "-p") => Self::Claude,
            ("opencode", "run") => Self::OpenCode,
            _ => return None,
        };
        for _ in 0..3 {
            let [flag, value, tail @ ..] = rest else {
                break;
            };
            match flag.as_str() {
                "--model" => (),
                "--effort" if format == Self::Claude => (),
                "--tools" if format == Self::Claude && value.is_empty() => (),
                _ => return None,
            }
            rest = tail;
        }
        rest.is_empty().then_some(format)
    }

    pub fn notices(self, req: &Request) -> bool {
        self == Self::Claude
            && req.link_pulls
            && req.watch.as_ref().is_some_and(|w| w.inbox.is_some())
    }

    /// Claude takes its prompt as a message, which leaves the pipe open for
    /// notices or lets a skill start the message's last part.
    pub fn converses(self, req: &Request) -> bool {
        self == Self::Claude && (self.notices(req) || req.command.is_some())
    }

    /// A headless run cannot ask, so without these it refuses instead.
    pub fn freely(self) -> &'static [&'static str] {
        match self {
            Self::Claude => &["--permission-mode", "bypassPermissions"],
            Self::OpenCode => &["--auto"],
        }
    }

    pub fn flags(self) -> &'static [&'static str] {
        match self {
            Self::Claude => &[
                "--output-format",
                "stream-json",
                "--verbose",
                "--include-partial-messages",
            ],
            Self::OpenCode => &["--format", "json"],
        }
    }
}

fn item<'a>(v: &'a Value, path: &str) -> Result<&'a str> {
    v.pointer(path)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("Incomplete provider event"))
}

/// Everything Claude's first API request read: fresh, cache-written and cached input.
fn first_request(v: &Value) -> Option<u64> {
    let usage = v.pointer("/event/message/usage")?;
    let part = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or_default();
    let fresh = usage.get("input_tokens")?.as_u64()?;
    fresh
        .checked_add(part("cache_creation_input_tokens"))?
        .checked_add(part("cache_read_input_tokens"))
}

fn elapsed(v: &Value) -> Option<u32> {
    let start = v.pointer("/time/start")?.as_u64()?;
    let end = v.pointer("/time/end")?.as_u64()?;
    u32::try_from(end.checked_sub(start)?).ok()
}

#[derive(Default)]
struct Answer {
    text: String,
    emitted: usize,
    finished: bool,
    in_step: bool,
    measured: bool,
    model: Option<String>,
    spent: Option<(crate::statistics::Tokens, Option<f64>)>,
    pace: pace::Pace,
    /// When usage comes back, once Claude refused a request for it.
    refused: Option<i64>,
    /// The agent's own list, when it is shown.
    steps: Option<steps::Claude>,
}

impl Answer {
    fn preview(&mut self, delta: &str, emit: &mut impl FnMut(Output<'_>)) -> Result<()> {
        self.emitted = self.emitted.saturating_add(delta.len());
        check(self.emitted <= MAX_REPLY_BYTES, "Reply exceeds size limit")?;
        emit(Output::Preview(delta));
        Ok(())
    }

    fn claude(&mut self, v: &Value, emit: &mut impl FnMut(Output<'_>)) -> Result<()> {
        let kind = item(v, "/type")?;
        check(
            !self.finished || matches!(kind, "system" | "command_lifecycle"),
            "Data after Claude result",
        )?;
        self.pace.claude(v, |meter| emit(Output::Meter(&meter)));
        match kind {
            "stream_event"
                if !self.measured
                    && v.pointer("/event/type").and_then(Value::as_str)
                        == Some("message_start") =>
            {
                if let Some(tokens) = first_request(v) {
                    self.measured = true;
                    emit(Output::Context(tokens));
                }
            }
            "stream_event"
                if v.pointer("/event/delta/type").and_then(Value::as_str) == Some("text_delta") =>
            {
                if let Some(text) = v.pointer("/event/delta/text").and_then(Value::as_str) {
                    self.preview(text, emit)?;
                }
            }
            "assistant" | "user" => self.claude_parts(kind, v, emit)?,
            "rate_limit_event" => self.refused = crate::fallback::claude_event(v).or(self.refused),
            "result" => {
                let success = item(v, "/subtype")? == "success"
                    && v.get("is_error").and_then(Value::as_bool) != Some(true);
                if let Some(spent) = crate::fallback::claude(v, self.refused).filter(|_| !success) {
                    return Err(spent);
                }
                if !success {
                    return Err(crate::fallback::claude_failed(v));
                }
                let text = item(v, "/result")?;
                check(text.len() <= MAX_REPLY_BYTES, "Reply exceeds size limit")?;
                text.clone_into(&mut self.text);
                self.finished = true;
                let usage = crate::statistics::claude_result(v, self.model.as_deref());
                emit(Output::Usage(&usage));
            }
            "system" if v.get("subtype").and_then(Value::as_str) == Some("init") => {
                if let Some(model) = v.get("model").and_then(Value::as_str) {
                    self.model = Some(model.chars().take(200).collect());
                }
            }
            _ => (),
        }
        Ok(())
    }

    /// The tools a message uses and hears from. The agent's own list is no
    /// work: it shows as the thread's tasks.
    fn claude_parts(
        &mut self,
        role: &str,
        v: &Value,
        emit: &mut impl FnMut(Output<'_>),
    ) -> Result<()> {
        let parts = v.pointer("/message/content").and_then(Value::as_array);
        for part in parts.into_iter().flatten().take(4096) {
            if let Some(steps) = &mut self.steps
                && steps.take(role, (part, v), emit)
            {
                continue;
            }
            if let Some(tool) = claude_tool(role, part, v)? {
                emit(Output::Tool(&tool));
            }
        }
        Ok(())
    }

    fn opencode(&mut self, v: &Value, emit: &mut impl FnMut(Output<'_>)) -> Result<()> {
        self.pace.opencode(v, |meter| emit(Output::Meter(&meter)));
        match item(v, "/type")? {
            "step_start" => {
                self.in_step = true;
                self.finished = false;
            }
            "step_finish" => {
                let reason = item(v, "/part/reason")?;
                self.finished = match reason {
                    "stop" | "end_turn" => true,
                    "tool-calls" => false,
                    _ => return Err(invalid("OpenCode stopped early")),
                };
                self.in_step = false;
                self.spend(v, emit);
            }
            "tool_use" => {
                self.finished = false;
                let part = v.get("part").ok_or_else(missing)?;
                let tool = opencode_tool(part)?;
                if self.steps.is_none() || !steps::opencode(&tool, part, emit) {
                    emit(Output::Tool(&tool));
                }
            }
            "text" => {
                let delta = item(v, "/part/text")?;
                self.finished = false;
                if !self.text.is_empty() {
                    self.preview("\n\n", emit)?;
                    self.text.push_str("\n\n");
                }
                self.preview(delta, emit)?;
                self.text.push_str(delta);
            }
            "error" => {
                return Err(crate::fallback::opencode(v)
                    .unwrap_or_else(|| crate::fallback::opencode_failed(v)));
            }
            _ => (),
        }
        Ok(())
    }

    /// Add up `OpenCode`'s steps; the report after the last step is the turn's.
    fn spend(&mut self, v: &Value, emit: &mut impl FnMut(Output<'_>)) {
        if let Some((tokens, cost)) = v.get("part").and_then(crate::statistics::opencode_step) {
            let (total, spent) = self.spent.get_or_insert_default();
            total.add(&tokens);
            if let Some(usd) = cost {
                *spent = Some(spent.unwrap_or_default() + usd);
            }
        }
        if self.finished {
            let (tokens, cost_usd) = self.spent.unzip();
            let usage = [crate::statistics::ModelUsage {
                model: self.model.clone(),
                tokens,
                cost_usd: cost_usd.flatten(),
            }];
            emit(Output::Usage(&usage));
        }
    }

    fn finish(self) -> Result<String> {
        check(
            self.finished
                && !self.in_step
                && !self.text.trim().is_empty()
                && !self.text.contains('\0'),
            "Provider ended without a complete reply",
        )?;
        Ok(self.text)
    }
}

fn claude_tool(role: &str, part: &Value, event: &Value) -> Result<Option<Tool>> {
    let tool = match (role, part.get("type").and_then(Value::as_str)) {
        ("assistant", Some("tool_use")) => {
            let mut t = Tool::new(item(part, "/name")?, ToolState::Running);
            t.include_file(part.pointer("/input/file_path").and_then(Value::as_str));
            t.carry(&part.get("input").map_or_default(asked), "")
                .identify(item(part, "/id")?)
        }
        ("user", Some("tool_result")) => {
            let state = if event
                .pointer("/tool_use_result/interrupted")
                .and_then(Value::as_bool)
                == Some(true)
            {
                ToolState::Interrupted
            } else if part.get("is_error").and_then(Value::as_bool) == Some(true)
                || event
                    .pointer("/tool_use_result/exitCode")
                    .and_then(Value::as_i64)
                    .is_some_and(|code| code != 0)
            {
                ToolState::Failed
            } else {
                ToolState::Completed
            };
            Tool::new("Tool", state)
                .carry("", &part.get("content").map_or_default(answered))
                .changed(&claude_change(event))
                .identify(item(part, "/tool_use_id")?)
        }
        _ => return Ok(None),
    };
    Ok(Some(tool))
}

/// The lines an edit changed, as Claude Code reports them beside the result.
fn claude_change(event: &Value) -> String {
    let result = event.get("tool_use_result");
    let hunks = result
        .and_then(|r| r.get("structuredPatch"))
        .and_then(Value::as_array);
    let lines: Vec<&str> = hunks
        .into_iter()
        .flatten()
        .take(256)
        .filter_map(|hunk| hunk.get("lines")?.as_array())
        .flatten()
        .take(4096)
        .filter_map(Value::as_str)
        .collect();
    if !lines.is_empty() {
        return lines.join("\n");
    }
    // A new file has no patch, only its content.
    result
        .filter(|r| r.get("type").and_then(Value::as_str) == Some("create"))
        .and_then(|r| r.get("content")?.as_str())
        .map_or_default(|text| {
            text.lines()
                .flat_map(|line| ["+", line, "\n"])
                .collect::<String>()
        })
}

fn opencode_body(tool: Tool, state: &Value) -> Tool {
    let input = state.get("input").map_or_default(asked);
    let output = state.get("output").or_else(|| state.get("error"));
    let diff = creation::metadata(state)
        .and_then(|m| m.get("diff"))
        .and_then(Value::as_str);
    tool.carry(&input, &output.map_or_default(answered))
        .changed(diff.unwrap_or_default())
}

fn opencode_tool(part: &Value) -> Result<Tool> {
    let state = part.get("state").ok_or_else(missing)?;
    let status = match item(state, "/status")? {
        "completed" => ToolState::Completed,
        "pending" | "running" => ToolState::Running,
        "denied" => ToolState::Declined,
        "cancelled" => ToolState::Interrupted,
        "error" | "failed" => ToolState::Failed,
        _ => return Err(invalid("Unknown OpenCode tool state")),
    };
    let mut tool = Tool::new(item(part, "/tool")?, status);
    tool.include_file(
        state
            .pointer("/input/path")
            .or_else(|| state.pointer("/input/filePath"))
            .and_then(Value::as_str),
    );
    if matches!(tool.name.as_str(), "shell" | "bash")
        && status == ToolState::Completed
        && let Some(exit) = creation::metadata(state)
            .and_then(|m| m.get("exit"))
            .and_then(Value::as_i64)
    {
        if exit != 0 {
            tool.state = ToolState::Failed;
        }
        tool.detail = format!("Exit {exit}");
    }
    tool.elapsed_ms = elapsed(state);
    Ok(opencode_body(tool, state).identify(item(part, "/callID").or_else(|_| item(part, "/id"))?))
}

fn requested_model(req: &Request) -> Option<String> {
    let args = &req.profile.args;
    args.iter()
        .position(|a| a == "--model")
        .and_then(|i| args.get(i.saturating_add(1)))
        .cloned()
}

pub(super) async fn read(
    pipe: ChildStdout,
    duplex: Option<(ChildStdin, String)>,
    req: &Request,
    format: Format,
    mut emit: impl FnMut(Output<'_>),
) -> Result<String> {
    let mut lines = BufReader::new(pipe.take(33_554_433)).lines();
    let watch = req.watch.as_ref().ok_or_else(missing)?;
    let mut hooks = match duplex {
        Some((stdin, input)) => {
            let content = claude::content(&input, req.command.as_deref());
            Some(claude::Hook::open((stdin, content), &mut lines).await?)
        }
        None => None,
    };
    let mut calls = creation::Calls::default();
    let mut checks = crate::github::created::Checks::default();
    let mut answer = Answer {
        model: requested_model(req),
        steps: req.planned().then(steps::Claude::default),
        ..Answer::default()
    };
    for _ in 0..262_144 {
        let line = tokio::select! {
            ()=checks.next(watch,&mut emit), if checks.pending()=>continue,
            line=lines.next_line()=>line?,
        };
        let Some(line) = line else {
            check(
                lines.get_ref().get_ref().limit() > 0,
                "Provider stream exceeded 32 MiB",
            )?;
            let reply = answer.finish()?;
            checks.finish(watch, &mut emit).await;
            return Ok(reply);
        };
        if line.trim().is_empty() {
            continue;
        }
        let v = serde_json::from_str(&line)
            .map_err(|_| invalid("Invalid structured provider response"))?;
        match format {
            Format::Claude => answer.claude(&v, &mut emit)?,
            Format::OpenCode => answer.opencode(&v, &mut emit)?,
        }
        if answer.finished {
            hooks = None;
        } else if let Some(hook) = &mut hooks {
            hook.event(watch, &v, &mut emit).await?;
        }
        if req.link_pulls
            && let Some(item) = calls.process(format, &v)
        {
            checks.verify(watch, item, &mut emit);
        }
    }
    Err(invalid("Too many provider events"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn text_deltas_and_tool_data_cannot_replace_the_final_reply() -> Result<()> {
        let mut answer = Answer::default();
        let mut preview = String::new();
        let mut log = crate::work::Log::new();
        let mut emit = |event: Output<'_>| match event {
            Output::Preview(text) => preview.push_str(text),
            Output::Tool(t) => {
                log.record(t);
            }
            _ => (),
        };
        for event in [
            json!({"type":"stream_event","event":{"delta":{"type":"thinking_delta","thinking":"private"}}}),
            json!({"type":"stream_event","event":{"delta":{"type":"text_delta","text":"draft"}}}),
            json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","id":"a","input":{"file_path":"/private/example.rs"}}]}}),
            json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"a","is_error":true,"content":"private"}]}}),
            json!({"type":"result","subtype":"success","result":"authoritative"}),
        ] {
            answer.claude(&event, &mut emit)?;
        }
        assert_eq!(preview, "draft");
        assert!(log.failed());
        assert_eq!(answer.finish()?, "authoritative");
        Ok(())
    }

    #[test]
    fn incomplete_steps_and_provider_failures_do_not_become_replies() -> Result<()> {
        let mut answer = Answer::default();
        let mut emit = |_: Output<'_>| {};
        answer.opencode(&json!({"type":"text","part":{"text":"interim"}}), &mut emit)?;
        answer.opencode(
            &json!({"type":"step_finish","part":{"reason":"tool-calls"}}),
            &mut emit,
        )?;
        assert!(answer.finish().is_err());
        let mut answer = Answer::default();
        assert!(
            answer
                .opencode(
                    &json!({"type":"step_finish","part":{"reason":"unknown"}}),
                    &mut emit,
                )
                .is_err()
        );
        assert!(
            answer
                .claude(
                    &json!({"type":"result","subtype":"success","result":"failed","is_error":true}),
                    &mut emit
                )
                .is_err()
        );
        assert!(
            answer
                .opencode(&json!({"type":"error","error":"secret"}), &mut emit)
                .is_err()
        );
        assert!(answer.finish().is_err());
        Ok(())
    }

    #[test]
    fn opencode_steps_add_up_to_one_turn_report() -> Result<()> {
        let mut answer = Answer::default();
        let mut reports = Vec::new();
        let mut emit = |event: Output<'_>| {
            if let Output::Usage(rows) = event {
                reports.push(rows.to_vec());
            }
        };
        let step = |reason: &str, cost: f64| {
            json!({"type":"step_finish","part":{"reason":reason,"cost":cost,
                "tokens":{"input":10,"output":4,"reasoning":1,"cache":{"read":100,"write":0}}}})
        };
        answer.opencode(&step("tool-calls", 0.), &mut emit)?;
        answer.opencode(&step("stop", 0.25), &mut emit)?;
        let row = reports.last().and_then(|r| r.first()).cloned();
        let tokens = row.as_ref().and_then(|r| r.tokens).unwrap_or_default();
        assert_eq!(reports.len(), 1);
        assert_eq!(
            (tokens.uncached, tokens.cached, tokens.output),
            (20, 200, 10)
        );
        assert_eq!(row.and_then(|r| r.cost_usd), Some(0.25));
        Ok(())
    }
}
