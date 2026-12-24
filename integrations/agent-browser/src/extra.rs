//! Run a bounded sequence of browser commands.

use serde_json::{Map, Value, json};

use crate::mcp::{Outcome, Server};
use crate::tools;

/// One batch step's arguments: its own, with the batch's browser and tab
/// where the step's tool takes them and the step gave none.
fn step_args(tool: &tools::Tool, given: &Value, batch: &Map<String, Value>) -> Value {
    let mut a = given.as_object().cloned().unwrap_or_default();
    for key in ["browser", "tab"] {
        if let Some(v) = batch.get(key)
            && !a.contains_key(key)
            && tool.props.iter().any(|p| p.name == key)
        {
            a.insert(key.to_owned(), v.clone());
        }
    }
    Value::Object(a)
}

/// Several browser tools in one call.
#[must_use]
pub fn batch(s: &Server, args: &Map<String, Value>) -> Outcome {
    let steps = args
        .get("steps")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let keep_going = args.get("keep_going").and_then(Value::as_bool) == Some(true);
    let mut all = Outcome::default();
    for (i, step) in steps.iter().enumerate().take(50) {
        let n = i.saturating_add(1);
        let name = step.get("tool").and_then(Value::as_str).unwrap_or("");
        let Some(tool) = tools::find(name).filter(|t| t.name != "batch") else {
            all.content
                .push(json!({ "type": "text", "text": format!("step {n}: {name}: not a browser tool") }));
            all.is_error = true;
            break;
        };
        let o = s.call_tool(
            name,
            &step_args(tool, step.get("args").unwrap_or(&Value::Null), args),
        );
        all.content.push(json!({ "type": "text", "text": format!("step {n}: {name}: {}", if o.is_error { "failed" } else { "ok" }) }));
        all.content.extend(o.content);
        all.sensitive |= o.sensitive;
        if o.is_error {
            all.is_error = true;
            if !keep_going {
                break;
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the tests read better with json! values"
    )]
    fn m(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn batch_stops_at_a_bad_step() -> Result<(), Box<dyn std::error::Error>> {
        let t = tempfile::tempdir()?;
        let s = Server {
            socket_dir: t.path().join("run"),
            audit: crate::audit::Audit::new(t.path().join("a.log")),
        };
        let o = batch(
            &s,
            &m(json!({ "steps": [{ "tool": "nope" }, { "tool": "tabs" }] })),
        );
        assert!(o.is_error);
        assert_eq!(o.content.len(), 1);
        Ok(())
    }
}
