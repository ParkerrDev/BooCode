//! Model requests as Claude Code and `OpenCode` stream them.
use crate::{
    meter::{Carried, Compacted, Meter},
    statistics::{Tokens, opencode_step},
};
use serde_json::Value;

fn text<'a>(v: &'a Value, path: &str) -> Option<&'a str> {
    v.pointer(path).and_then(Value::as_str)
}

fn number(v: &Value, path: &str) -> Option<u64> {
    v.pointer(path).and_then(Value::as_u64)
}

/// The first of several names a field has had across versions.
fn either(v: &Value, names: [&str; 2]) -> Option<i64> {
    names
        .into_iter()
        .find_map(|name| v.get(name))
        .and_then(Value::as_i64)
        .filter(|n| *n >= 0)
}

fn listed(v: &Value, key: &str) -> Option<u32> {
    let items = v.get(key)?.as_array()?;
    u32::try_from(items.len()).ok()
}

#[derive(Default)]
pub(super) struct Pace {
    read: Tokens,
    /// An `OpenCode` step ran a tool before it ended.
    tooled: bool,
}

impl Pace {
    /// Requests of the thread itself. A subagent's own requests are not its context.
    pub fn claude(&mut self, v: &Value, mut emit: impl FnMut(Meter)) {
        if v.get("parent_tool_use_id").is_some_and(|id| !id.is_null()) {
            return;
        }
        match text(v, "/type") {
            Some("stream_event") => self.stream(v, emit),
            Some("user") => emit(Meter::Returned),
            Some("system") => match text(v, "/subtype") {
                Some("init") => emit(Meter::Carried(Carried {
                    tools: listed(v, "tools"),
                    servers: listed(v, "mcp_servers"),
                    skills: listed(v, "skills"),
                })),
                Some("status") if text(v, "/status") == Some("compacting") => {
                    emit(Meter::Compacting);
                }
                Some("compact_boundary") => emit(Meter::Compacted(compacted(v))),
                _ => (),
            },
            Some("result") => {
                if let Some(size) = window(v) {
                    emit(Meter::Window(size));
                }
            }
            _ => (),
        }
    }

    fn stream(&mut self, v: &Value, mut emit: impl FnMut(Meter)) {
        match text(v, "/event/type") {
            Some("message_start") => {
                let read = |key: &str| {
                    number(v, &format!("/event/message/usage/{key}")).unwrap_or_default()
                };
                self.read = Tokens {
                    uncached: read("input_tokens"),
                    cached: read("cache_read_input_tokens"),
                    cache_write: read("cache_creation_input_tokens"),
                    ..Tokens::default()
                };
                let model = text(v, "/event/message/model");
                emit(Meter::Began(
                    model.map(|m| m.chars().take(200).collect::<String>()),
                ));
            }
            Some("content_block_start" | "content_block_delta") => emit(Meter::Wrote),
            Some("message_delta") => {
                if let Some(output) = number(v, "/event/usage/output_tokens") {
                    let tokens = Tokens {
                        output,
                        ..self.read
                    };
                    emit(Meter::Ended {
                        tokens,
                        timed: true,
                    });
                }
            }
            _ => (),
        }
    }

    pub fn opencode(&mut self, v: &Value, mut emit: impl FnMut(Meter)) {
        match text(v, "/type") {
            Some("step_start") => {
                self.tooled = false;
                emit(Meter::Began(None));
            }
            Some("tool_use") => self.tooled = true,
            Some("step_finish") => {
                if let Some((tokens, _)) = v.get("part").and_then(opencode_step) {
                    emit(Meter::Ended {
                        tokens,
                        timed: !self.tooled,
                    });
                }
            }
            _ => (),
        }
    }
}

fn compacted(v: &Value) -> Compacted {
    let empty = Value::Null;
    let facts = v
        .get("compact_metadata")
        .or_else(|| v.get("compactMetadata"))
        .unwrap_or(&empty);
    Compacted {
        cause: text(facts, "/trigger").map(|t| t.chars().take(40).collect()),
        elapsed_ms: either(facts, ["duration_ms", "durationMs"]),
        before: either(facts, ["pre_tokens", "preTokens"]),
        after: either(facts, ["post_tokens", "postTokens"]),
    }
}

/// The context window of the model that did most of the turn. Claude Code also
/// lists the small models it uses for titles.
fn window(v: &Value) -> Option<u64> {
    let models = v.get("modelUsage")?.as_object()?;
    let read = |row: &Value| {
        [
            "/inputTokens",
            "/cacheReadInputTokens",
            "/cacheCreationInputTokens",
        ]
        .into_iter()
        .filter_map(|key| number(row, key))
        .fold(0u64, u64::saturating_add)
    };
    models
        .values()
        .take(64)
        .max_by_key(|row| read(row))
        .and_then(|row| number(row, "/contextWindow"))
        .filter(|size| *size > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn claude(events: &[Value]) -> Vec<Meter> {
        let mut pace = Pace::default();
        let mut seen = Vec::new();
        for event in events {
            pace.claude(event, |meter| seen.push(meter));
        }
        seen
    }

    #[test]
    fn claude_requests_carry_their_own_tokens() {
        let seen = claude(&[
            json!({"type":"system","subtype":"init","tools":["Bash","Read"],"mcp_servers":[],"skills":["a"]}),
            json!({"type":"stream_event","event":{"type":"message_start","message":{"model":"claude-sonnet","usage":{"input_tokens":3,"cache_read_input_tokens":100,"cache_creation_input_tokens":20,"output_tokens":1}}}}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"private"}}}),
            json!({"type":"stream_event","event":{"type":"message_delta","usage":{"output_tokens":42}}}),
            json!({"type":"stream_event","parent_tool_use_id":"task","event":{"type":"message_delta","usage":{"output_tokens":9}}}),
            json!({"type":"user","message":{"content":[]}}),
        ]);
        assert_eq!(
            seen,
            [
                Meter::Carried(Carried {
                    tools: Some(2),
                    servers: Some(0),
                    skills: Some(1),
                }),
                Meter::Began(Some("claude-sonnet".into())),
                Meter::Wrote,
                Meter::Ended {
                    tokens: Tokens {
                        uncached: 3,
                        cached: 100,
                        cache_write: 20,
                        output: 42,
                        reasoning: 0,
                    },
                    timed: true,
                },
                Meter::Returned,
            ]
        );
    }

    #[test]
    fn claude_compactions_and_the_window_come_from_its_report() {
        let seen = claude(&[
            json!({"type":"system","subtype":"status","status":"compacting"}),
            json!({"type":"system","subtype":"compact_boundary","compact_metadata":{"trigger":"auto","pre_tokens":180_000,"post_tokens":30_000,"duration_ms":61_000}}),
            json!({"type":"result","modelUsage":{
                "haiku":{"inputTokens":10,"contextWindow":100_000},
                "sonnet":{"inputTokens":10,"cacheReadInputTokens":9_000,"contextWindow":200_000}}}),
        ]);
        assert_eq!(
            seen,
            [
                Meter::Compacting,
                Meter::Compacted(Compacted {
                    cause: Some("auto".into()),
                    elapsed_ms: Some(61_000),
                    before: Some(180_000),
                    after: Some(30_000),
                }),
                Meter::Window(200_000),
            ]
        );
    }

    #[test]
    fn an_opencode_step_with_tools_is_not_timed() {
        let mut pace = Pace::default();
        let mut timed = Vec::new();
        let finish =
            json!({"type":"step_finish","part":{"tokens":{"input":5,"output":2,"reasoning":1}}});
        for event in [
            json!({"type":"step_start"}),
            json!({"type":"tool_use"}),
            finish.clone(),
            json!({"type":"step_start"}),
            finish,
        ] {
            pace.opencode(&event, |meter| {
                if let Meter::Ended { timed: t, tokens } = meter {
                    timed.push((t, tokens.output));
                }
            });
        }
        assert_eq!(timed, [(false, 3), (true, 3)]);
    }
}
