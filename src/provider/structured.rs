use super::{Request, missing};
use crate::{
    Error, Output, Result, Tool, ToolState, check,
    rpc::{self, invalid, string},
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
};

/// pBrainShell is optional. Say which command is missing instead of a bare
/// operating system error.
fn absent(error: Error, provider: &str) -> Error {
    match error {
        Error::Io(io) if io.kind() == std::io::ErrorKind::NotFound => Error::Invalid(format!(
            "{provider} needs the bs command from pBrainShell, which is not installed. \
             Install pBrainShell or choose another provider."
        )),
        other => other,
    }
}

pub(super) async fn available(req: &Request) -> Result<bool> {
    if req.profile.command != "bs" {
        return Ok(false);
    }
    let cwd = req.roots.first().ok_or_else(missing)?;
    crate::folder::verify(cwd)?;
    let mut help = Command::new("bs");
    super::restrict_environment(&mut help, req);
    help.current_dir(cwd).arg("--help");
    // The legacy shell treats unrecognized subcommands as model prompts.
    let usage = rpc::exchange(help, None)
        .await
        .map_err(|error| absent(error, &req.profile.name))?;
    if !["bs protocol", "bs rpc"].iter().all(|hint| {
        usage
            .lines()
            .any(|line| line.split_whitespace().take(2).eq(hint.split_whitespace()))
    }) {
        return Ok(false);
    }
    let mut probe = Command::new("bs");
    super::restrict_environment(&mut probe, req);
    probe.current_dir(cwd);
    rpc::protocol(
        probe,
        &[
            "turn",
            "text",
            "tool",
            "tool_done",
            "progress",
            "usage",
            "permission",
            "cancel",
            "resume",
            "result",
        ],
    )
    .await?;
    Ok(true)
}

struct Call {
    id: String,
    scope: String,
    body: Value,
}

fn request(req: &Request) -> Result<Call> {
    let scope = blake3::hash(&serde_json::to_vec(&(&req.profile, &req.roots))?)
        .to_hex()
        .to_string();
    let id = req
        .watch
        .as_ref()
        .map_or_else(|| "test".to_owned(), |watch| watch.turn.clone());
    let text = req.watch.as_ref().map_or_else(
        || std::borrow::Cow::Borrowed(req.text.as_str()),
        crate::turn::Watch::provider_prompt,
    );
    let mut body = json!({"version":1,"id":id,"op":"turn","text":text});
    let fields = body.as_object_mut().ok_or_else(missing)?;
    if req.session == crate::run::Session::Resume
        && let Some(watch) = &req.watch
        && let Some(session) = watch.resume(&scope)?
    {
        fields.insert("session".into(), json!(session));
    } else if req.delegated || req.session == crate::run::Session::New {
        fields.insert("text".into(), json!(req.text));
    }
    if let Some(files) = &req.files {
        let prompt = fields
            .get("text")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(missing)?;
        fields.insert("text".into(), json!(files.include(prompt)));
    }
    let mut args = req.profile.args.iter();
    if args.any(|arg| matches!(arg.as_str(), "-m" | "--model"))
        && let Some(model) = args.next()
    {
        fields.insert("model".into(), json!(model));
    }
    Ok(Call { id, scope, body })
}

#[derive(Default)]
struct Stream {
    session: Option<String>,
    usage: Option<String>,
    emitted: usize,
}

fn label<'a>(event: &'a Value, key: &str) -> Result<&'a str> {
    let text = string(event, key)?;
    check(
        !text.is_empty()
            && text.len() <= 8192
            && !text
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t'),
        "Invalid event label",
    )?;
    Ok(text)
}

impl Stream {
    fn progress(&mut self, v: &Value, emit: &mut impl FnMut(Output<'_>)) -> Result<()> {
        match string(v, "type")? {
            "text" => {
                let text = string(v, "text")?;
                self.emitted = self.emitted.saturating_add(text.len());
                check(
                    self.emitted <= crate::MAX_REPLY_BYTES,
                    "Streamed text exceeds 2 MiB",
                )?;
                emit(Output::Preview(text));
            }
            "tool" => emit(Output::Tool(&Tool::new(
                label(v, "name")?,
                ToolState::Running,
            ))),
            "tool_done" => {
                let failed = v
                    .get("failed")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| invalid("Missing tool status"))?;
                let state = if failed {
                    ToolState::Failed
                } else {
                    ToolState::Completed
                };
                let mut tool = Tool::new(label(v, "name")?, state);
                if let Some(lines) = v.get("lines").and_then(Value::as_u64) {
                    tool.detail = if lines == 1 {
                        "1 line".into()
                    } else {
                        format!("{lines} lines")
                    };
                }
                emit(Output::Tool(&tool));
            }
            "progress" => emit(Output::Progress(label(v, "message")?)),
            "usage" => {
                let mut stats = serde_json::Map::new();
                for key in ["input", "output", "cached", "window", "budget"] {
                    let n = v
                        .get(key)
                        .and_then(Value::as_u64)
                        .ok_or_else(|| invalid("Incomplete token counts"))?;
                    stats.insert(key.into(), json!(n));
                }
                self.usage = Some(Value::Object(stats).to_string());
            }
            _ => return Err(invalid("Unsupported shell event")),
        }
        Ok(())
    }

    fn finish(
        self,
        req: &Request,
        call: Call,
        event: &Value,
        emit: &mut impl FnMut(Output<'_>),
    ) -> Result<String> {
        let session = label(event, "session")?;
        check(
            self.session.as_deref() == Some(session),
            "Shell session changed during a turn",
        )?;
        let text = string(event, "text")?;
        check(
            !text.trim().is_empty() && text.len() <= crate::MAX_REPLY_BYTES && !text.contains('\0'),
            "Invalid final shell reply",
        )?;
        if self.emitted == 0 {
            emit(Output::Preview(text));
        }
        if let Some(watch) = &req.watch {
            watch
                .completed
                .set((call.scope, session.into(), self.usage))
                .map_err(|_| invalid("Duplicate shell result"))?;
        }
        Ok(text.into())
    }
}

pub(super) async fn permission(
    req: &Request,
    what: &str,
    emit: &mut impl FnMut(Output<'_>),
) -> Result<bool> {
    let Some(watch) = &req.watch else {
        return Ok(false);
    };
    let request = crate::Permission {
        ticket: watch.ask(what)?,
        what: what.to_owned(),
        wants: crate::access::Wants::Tool,
    };
    emit(Output::Permission(Some(&request)));
    emit(Output::Progress(&format!(
        "Permission requested · {what}\nReview with boocode permission {}",
        req.thread
    )));
    let result = watch.wait_for_decision(&request.ticket).await;
    emit(Output::Permission(None));
    result
}

async fn stream(
    req: &Request,
    mut input: ChildStdin,
    out: ChildStdout,
    mut emit: impl FnMut(Output<'_>),
) -> Result<String> {
    let call = request(req)?;
    input
        .write_all(format!("{}\n", call.body).as_bytes())
        .await?;
    let mut state = Stream::default();
    let mut lines = BufReader::new(out.take(33_554_433)).lines();
    for _ in 0..=262_144 {
        let line = lines
            .next_line()
            .await?
            .ok_or_else(|| invalid("Shell stream ended before the result"))?;
        let event = rpc::event(&line, &call.id)?;
        let kind = string(&event, "type")?;
        if state.session.is_none() {
            check(kind == "start", "Expected shell start")?;
            state.session = Some(label(&event, "session")?.to_owned());
            emit(Output::Progress(&format!(
                "Model {}",
                label(&event, "model")?
            )));
            continue;
        }
        match kind {
            "permission" => {
                let allow = permission(req, label(&event, "what")?, &mut emit).await?;
                let response = json!({"id":call.id,"version":1,"op":"approve","allow":allow});
                input.write_all(format!("{response}\n").as_bytes()).await?;
            }
            "result" => {
                drop(input);
                check(
                    lines.next_line().await?.is_none() && lines.get_ref().get_ref().limit() > 0,
                    "Data after shell result",
                )?;
                return state.finish(req, call, &event, &mut emit);
            }
            _ => state.progress(&event, &mut emit)?,
        }
    }
    Err(invalid("Too many shell events"))
}

pub(super) async fn communicate(
    req: &Request,
    child: &mut Child,
    emit: impl FnMut(Output<'_>),
) -> Result<String> {
    let input = child.stdin.take().ok_or_else(missing)?;
    let out = child.stdout.take().ok_or_else(missing)?;
    let mut stderr = child.stderr.take().ok_or_else(missing)?.take(8_388_609);
    let (reply, ()) = tokio::try_join!(stream(req, input, out, emit), async {
        let n = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await?;
        check(n <= 8_388_608, "Shell diagnostics exceeded 8 MiB")
    })?;
    let status = child.wait().await?;
    if !status.success() {
        return Err(Error::Invalid(format!(
            "Shell failed after result ({status})"
        )));
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::{Error, absent};
    use std::io::{self, ErrorKind};

    #[test]
    fn a_missing_brainshell_is_named() {
        let missing = absent(io::Error::from(ErrorKind::NotFound).into(), "Brainshell");
        assert!(
            matches!(&missing, Error::Invalid(text) if text.starts_with("Brainshell needs the bs command")),
            "{missing}"
        );
        let denied = absent(
            io::Error::from(ErrorKind::PermissionDenied).into(),
            "Brainshell",
        );
        assert!(matches!(denied, Error::Io(io) if io.kind() == ErrorKind::PermissionDenied));
    }
}
