//! Commands and notices share a pipe only for threads enrolled in GitHub updates.
use crate::{Output, Result, check, rpc::invalid, turn::Watch};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{
    io::{AsyncBufRead, AsyncWriteExt, Lines},
    process::ChildStdin,
    time::timeout,
};

const CALLBACK: &str = "p3-github";

async fn write(pipe: &mut ChildStdin, value: &Value) -> Result<()> {
    let mut bytes = serde_json::to_vec(value)?;
    bytes.push(b'\n');
    pipe.write_all(&bytes).await?;
    Ok(())
}

async fn init<R: AsyncBufRead + Unpin>(pipe: &mut ChildStdin, lines: &mut Lines<R>) -> Result<()> {
    let settings = json!({"type":"control_request","request_id":CALLBACK,"request":{
        "subtype":"initialize","hooks":{"PostToolBatch":[{"hookCallbackIds":[CALLBACK],"timeout":4}]}
    }});
    write(pipe, &settings).await?;
    for _ in 0..64 {
        let line = lines
            .next_line()
            .await?
            .ok_or_else(|| invalid("Claude Code closed during setup"))?;
        let v: Value = serde_json::from_str(&line)?;
        if v.get("type").is_some_and(|t| t == "control_response")
            && v.pointer("/response/request_id")
                .is_some_and(|id| id == CALLBACK)
        {
            return check(
                v.pointer("/response/subtype")
                    .is_some_and(|s| s == "success"),
                "Claude Code could not register the GitHub notice hook",
            );
        }
    }
    Err(invalid("Claude Code did not confirm hook setup"))
}

/// The prompt as Claude takes it. A skill or command starts a part of its own.
pub(super) fn content(input: &str, command: Option<&str>) -> Value {
    let Some(command) = command else {
        return json!(input);
    };
    let part = |text: &str| json!({"type":"text","text":text});
    if input.trim().is_empty() {
        json!([part(command)])
    } else {
        json!([part(input), part(command)])
    }
}

pub(super) struct Hook {
    pipe: ChildStdin,
    session: Option<String>,
    pending: Vec<String>,
}

impl Hook {
    pub async fn open<R: AsyncBufRead + Unpin>(
        (mut pipe, input): (ChildStdin, Value),
        lines: &mut Lines<R>,
    ) -> Result<Self> {
        timeout(Duration::from_secs(20), init(&mut pipe, lines))
            .await
            .map_err(|_| invalid("Claude Code timed out during setup"))??;
        let prompt = json!({
            "type":"user", "message":{"role":"user","content":input},
            "parent_tool_use_id":null, "session_id":""
        });
        write(&mut pipe, &prompt).await?;
        Ok(Self {
            pipe,
            session: None,
            pending: Vec::new(),
        })
    }

    fn matches(session: &str, request: &Value) -> bool {
        request.get("subtype").is_some_and(|v| v == "hook_callback")
            && request.get("callback_id").is_some_and(|v| v == CALLBACK)
            && request
                .pointer("/input/hook_event_name")
                .is_some_and(|v| v == "PostToolBatch")
            && request.pointer("/input/session_id").and_then(Value::as_str) == Some(session)
            && request
                .pointer("/input/agent_id")
                .is_none_or(Value::is_null)
            && request
                .pointer("/input/tool_calls")
                .and_then(Value::as_array)
                .is_some_and(|calls| !calls.is_empty())
    }

    fn output(&mut self, watch: &Watch, notices: Vec<(String, String)>) -> Value {
        if !self.pending.is_empty() || notices.is_empty() || watch.stopping() {
            return json!({});
        }
        let mut context = String::new();
        for (key, event) in notices.into_iter().take(12) {
            if context.len().saturating_add(event.len()) > 12_000 {
                break;
            }
            context.push_str(&event);
            context.push('\n');
            self.pending.push(key);
        }
        json!({"hookSpecificOutput":{"hookEventName":"PostToolBatch","additionalContext":context}})
    }

    async fn reply(
        &mut self,
        watch: &Watch,
        v: &Value,
        emit: &mut impl FnMut(Output<'_>),
    ) -> Result<()> {
        let id = super::item(v, "/request_id")?;
        check(id.len() <= 256, "Invalid Claude control request")?;
        let response = if let (Some(session), Some(req)) =
            (self.session.as_deref(), v.get("request"))
            && v.get("parent_tool_use_id").is_none_or(Value::is_null)
            && Self::matches(session, req)
        {
            let data = if let Ok(notices) = watch.new_alerts() {
                self.output(watch, notices)
            } else {
                emit(Output::Progress("Could not read pending GitHub notices."));
                json!({})
            };
            json!({"subtype":"success","request_id":id,"response":data})
        } else {
            json!({"subtype":"error","request_id":id,"error":"This control request is not authorized."})
        };
        write(
            &mut self.pipe,
            &json!({"type":"control_response","response":response}),
        )
        .await
    }

    pub async fn event(
        &mut self,
        watch: &Watch,
        v: &Value,
        emit: &mut impl FnMut(Output<'_>),
    ) -> Result<()> {
        match super::item(v, "/type")? {
            "system"
                if v.get("subtype").is_some_and(|s| s == "init")
                    && v.get("parent_tool_use_id").is_none_or(Value::is_null) =>
            {
                let session = super::item(v, "/session_id")?;
                check(session.len() <= 256, "Invalid Claude session")?;
                self.session.get_or_insert_with(|| session.to_owned());
            }
            "control_request" => self.reply(watch, v, emit).await?,
            "stream_event"
                if !self.pending.is_empty()
                    && v.pointer("/event/type")
                        .is_some_and(|t| t == "message_start")
                    && v.get("parent_tool_use_id").is_none_or(Value::is_null)
                    && self.session.as_deref() == Some(super::item(v, "/session_id")?) =>
            {
                for key in self.pending.drain(..) {
                    if watch.accepted(&key).is_err() {
                        emit(Output::Progress(
                            "Could not save the GitHub delivery receipt.",
                        ));
                    }
                }
            }
            _ => (),
        }
        Ok(())
    }
}

#[test]
fn a_command_starts_the_last_part_of_the_message() {
    assert_eq!(content("Hello", None), json!("Hello"));
    assert_eq!(
        content("", Some("/keep x")),
        json!([{"type":"text","text":"/keep x"}])
    );
    let both = content("Before", Some("/keep x"));
    assert_eq!(
        both.pointer("/1/text").and_then(Value::as_str),
        Some("/keep x")
    );
}

#[test]
fn hook_is_limited_to_the_owning_main_session() {
    let request = json!({
        "subtype":"hook_callback", "callback_id":CALLBACK,
        "input":{"hook_event_name":"PostToolBatch", "session_id":"own", "tool_calls":[{}]}
    });
    assert!(Hook::matches("own", &request));
    assert!(!Hook::matches("other", &request));
    for (field, replacement) in [
        ("/input/tool_calls", json!([])),
        ("/input/hook_event_name", json!("PreToolUse")),
        ("/subtype", json!("can_use_tool")),
        ("/callback_id", json!("unrelated")),
    ] {
        let mut changed = request.clone();
        if let Some(value) = changed.pointer_mut(field) {
            *value = replacement;
        }
        assert!(!Hook::matches("own", &changed));
    }
    let nested = json!({"subtype":"hook_callback", "callback_id":CALLBACK,
        "input":{"hook_event_name":"PostToolBatch", "session_id":"own",
                 "agent_id":"child", "tool_calls":[{}]}});
    assert!(!Hook::matches("own", &nested));
}
