use super::Format;
use crate::github::created::{Candidate, Intent};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Calls {
    session: Option<blake3::Hash>,
    items: HashMap<blake3::Hash, Option<Intent>>,
}

fn token<'a>(v: &'a Value, path: &str) -> Option<&'a str> {
    v.pointer(path)?
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 256)
}

fn key(id: &str) -> blake3::Hash {
    blake3::hash(id.as_bytes())
}

impl Calls {
    pub(super) fn process(&mut self, format: Format, v: &Value) -> Option<Candidate> {
        let (session, opening) = match format {
            Format::Claude => (
                token(v, "/session_id")?,
                v.get("type")? == "system" && v.get("subtype")? == "init",
            ),
            Format::OpenCode => (token(v, "/sessionID")?, v.get("type")? == "step_start"),
        };
        if v.get("parent_tool_use_id").is_some_and(|id| !id.is_null()) {
            return None;
        }
        if opening {
            self.session.get_or_insert_with(|| key(session));
        }
        if self.session != Some(key(session)) {
            return None;
        }
        match format {
            Format::Claude => self.claude(v),
            Format::OpenCode if v.get("type")? == "tool_use" => {
                self.open_code(v.get("part")?, session)
            }
            Format::OpenCode => None,
        }
    }

    fn claude(&mut self, v: &Value) -> Option<Candidate> {
        let parts = v.pointer("/message/content")?.as_array()?;
        match v.get("type")?.as_str()? {
            "assistant" => {
                for part in parts.iter().take(4096) {
                    if part.get("type").is_some_and(|t| t == "tool_use")
                        && let Some(id) = token(part, "/id")
                    {
                        self.start(id, part);
                    }
                }
                None
            }
            "user" => {
                let [part] = parts.as_slice() else {
                    return None;
                };
                if part.get("type")? != "tool_result" {
                    return None;
                }
                let id = token(part, "/tool_use_id")?;
                let intent = self.items.get_mut(&key(id))?.take()?;
                claude_result(v, part, intent)
            }
            _ => None,
        }
    }

    fn start(&mut self, id: &str, part: &Value) {
        if self.items.len() < 16_384 {
            self.items.entry(key(id)).or_insert_with(|| {
                if part.get("name")? != "Bash"
                    || part
                        .pointer("/input/run_in_background")
                        .is_some_and(|b| b != false)
                {
                    return None;
                }
                Intent::parse(id, part.pointer("/input/command")?.as_str()?)
            });
        }
    }

    fn open_code(&mut self, part: &Value, session: &str) -> Option<Candidate> {
        if part.get("type")? != "tool" || token(part, "/sessionID")? != session {
            return None;
        }
        let id = token(part, "/callID").or_else(|| token(part, "/id"))?;
        let state = part.get("state")?;
        if matches!(token(state, "/status")?, "pending" | "running")
            || self.items.len() >= 16_384
            || self.items.insert(key(id), None).is_some()
        {
            return None;
        }
        let meta = metadata(state)?;
        if !matches!(token(part, "/tool")?, "shell" | "bash")
            || token(state, "/status")? != "completed"
            || meta.get("exit")?.as_i64()? != 0
            || meta.get("status").is_some_and(|s| s != "completed")
            || meta.get("truncated").is_some_and(|b| b != false)
            || state
                .pointer("/input/background")
                .is_some_and(|b| b != false)
        {
            return None;
        }
        let input = state.pointer("/input/command")?.as_str()?;
        Intent::parse(id, input)?.completed(state.get("output")?.as_str()?)
    }
}

pub(super) fn metadata(state: &Value) -> Option<&Value> {
    let data = state.get("metadata")?;
    Some(data.get("metadata").unwrap_or(data))
}

fn claude_result(v: &Value, part: &Value, intent: Intent) -> Option<Candidate> {
    let result = v.get("tool_use_result")?;
    if part.get("is_error")? != false
        || result.get("interrupted")? != false
        || result.get("backgroundTaskId").is_some_and(|s| !s.is_null())
        || result
            .get("exitCode")
            .is_some_and(|n| n.as_i64() != Some(0))
    {
        return None;
    }
    let candidate = intent.completed(result.get("stdout")?.as_str()?)?;
    if let Some(pr) = result.pointer("/gitOperation/pr")
        && (pr.get("action")? != "created"
            || !candidate.matches(pr.get("url")?.as_str()?, pr.get("number")?.as_u64()?))
    {
        return None;
    }
    Some(candidate)
}

#[cfg(test)]
mod tests;
