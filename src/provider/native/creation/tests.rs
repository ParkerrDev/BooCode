use super::{Calls, Format::*};
use serde_json::{Value, json};

const URL: &str = "https://github.com/acme/garden/pull/42";

fn opened() -> Calls {
    let mut calls = Calls::default();
    let init = json!({"type":"system","subtype":"init","session_id":"root"});
    let start = json!({"session_id":"root","type":"assistant","message":{"content":[
        {"type":"tool_use","id":"create","name":"Bash","input":{"command":"gh pr create --fill"}}
    ]}});
    assert!(calls.process(Claude, &init).is_none());
    assert!(calls.process(Claude, &start).is_none());
    calls
}

fn completed() -> Value {
    json!({"session_id":"root","type":"user","message":{"content":[
        {"type":"tool_result","tool_use_id":"create","is_error":false}
    ]},"tool_use_result":{"stdout":URL,"interrupted":false,
          "gitOperation":{"pr":{"action":"created","url":URL,"number":42}}}})
}

#[test]
fn claude_requires_a_correlated_top_level_pair() {
    let mut calls = opened();
    assert!(Calls::default().process(Claude, &completed()).is_none());
    let mut nested = completed();
    if let Some(obj) = nested.as_object_mut() {
        obj.insert("parent_tool_use_id".to_owned(), json!("child"));
    }
    assert!(calls.process(Claude, &nested).is_none());
    for path in ["/session_id", "/message/content/0/tool_use_id"] {
        let mut other = completed();
        if let Some(item) = other.pointer_mut(path) {
            *item = json!("other");
        }
        assert!(calls.process(Claude, &other).is_none());
    }
    assert!(
        calls
            .process(Claude, &completed())
            .is_some_and(|c| c.matches(URL, 42))
    );
    assert!(calls.process(Claude, &completed()).is_none());
}

#[test]
fn ambiguous_claude_results_cannot_be_replayed_as_success() {
    for (path, value) in [
        ("/message/content/0/is_error", json!(true)),
        ("/message/content/0/is_error", Value::Null),
        ("/tool_use_result/interrupted", json!(true)),
        ("/tool_use_result/gitOperation/pr/number", json!(41)),
        ("/tool_use_result/gitOperation/pr/action", json!("viewed")),
        (
            "/tool_use_result/gitOperation/pr/url",
            json!("https://github.com/acme/other/pull/42"),
        ),
    ] {
        let mut calls = opened();
        let mut err = completed();
        if let Some(field) = err.pointer_mut(path) {
            *field = value;
        }
        assert!(calls.process(Claude, &err).is_none(), "{path}");
        assert!(calls.process(Claude, &completed()).is_none());
    }
}

#[test]
fn opencode_needs_a_complete_successful_shell_result_from_this_session() {
    let init = json!({"sessionID":"root","type":"step_start"});
    let result = json!({"sessionID":"root","type":"tool_use","part":{
        "type":"tool","sessionID":"root","tool":"shell","callID":"cmd",
        "state":{"status":"completed","input":{"command":"gh pr create --fill"},
             "metadata":{"metadata":{"exit":0,"truncated":false}},"output":URL}
    }});
    let mut calls = Calls::default();
    assert!(calls.process(OpenCode, &result).is_none());
    assert!(calls.process(OpenCode, &init).is_none());
    for (path, value) in [
        ("/type", json!("text")),
        ("/sessionID", json!("other")),
        ("/part/sessionID", json!("other")),
        ("/part/tool", json!("read")),
        ("/part/state/metadata/metadata/exit", json!(1)),
        ("/part/state/metadata/metadata/exit", Value::Null),
        ("/part/state/metadata/metadata/truncated", json!(true)),
    ] {
        let mut bad = result.clone();
        if let Some(field) = bad.pointer_mut(path) {
            *field = value;
        }
        let mut isolated = Calls::default();
        assert!(isolated.process(OpenCode, &init).is_none());
        assert!(isolated.process(OpenCode, &bad).is_none(), "{path}");
    }
    assert!(
        calls
            .process(OpenCode, &result)
            .is_some_and(|c| c.matches(URL, 42))
    );
    assert!(calls.process(OpenCode, &result).is_none());
}
