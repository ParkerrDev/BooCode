//! Hooks handed to an agent for one run. keep's take a saved password out of
//! a tool result before the agent's model reads it. Ours tells it what other
//! agents said while it worked.
use super::Keep;
use serde_json::{Map, Value, json};

/// One word for a shell.
fn quoted(keep: &Keep) -> String {
    let program = keep.program().to_string_lossy();
    shlex::try_quote(&program).map_or_else(|_| "keep".into(), std::borrow::Cow::into_owned)
}

/// Claude Code's `--settings`. Hooks add up, so the person's own still run.
pub(crate) fn claude(keep: Option<&Keep>, listen: Option<&str>) -> Option<String> {
    let run = |command: String, limit: u32| json!({"type": "command", "command": command, "timeout": limit});
    let mut hooks = Map::new();
    let mut after = Vec::new();
    if let Some(keep) = keep {
        let program = quoted(keep);
        let before = run(format!("{program} hook pre-tool-use"), 10);
        hooks.insert(
            "PreToolUse".into(),
            json!([{"matcher": "Bash|Read|Grep|Glob|NotebookRead", "hooks": [before]}]),
        );
        after.push(run(format!("{program} hook post-tool-use"), 15));
    }
    after.extend(listen.map(|command| run(command.to_owned(), 5)));
    if after.is_empty() {
        return None;
    }
    hooks.insert(
        "PostToolUse".into(),
        json!([{"matcher": "*", "hooks": after}]),
    );
    Some(json!({"hooks": hooks}).to_string())
}

/// Codex's flags for the same. They run once [`codex_trust`] is passed on.
pub(crate) fn codex(keep: Option<&Keep>, listen: Option<&str>) -> Vec<String> {
    let hook = |name: &str, commands: &[String]| {
        let all: Vec<String> = commands
            .iter()
            // A JSON string is a TOML string.
            .map(|c| format!("{{type=\"command\",command={},timeout=15}}", json!(c)))
            .collect();
        format!("hooks.{name}=[{{matcher=\"*\",hooks=[{}]}}]", all.join(","))
    };
    let program = keep.map(quoted);
    let ours = |event: &str| {
        program
            .as_ref()
            .map(|p| format!("{p} hook {event} --codex"))
    };
    let before: Vec<String> = ours("pre-tool-use").into_iter().collect();
    let after: Vec<String> = ours("post-tool-use")
        .into_iter()
        .chain(listen.map(str::to_owned))
        .collect();
    if after.is_empty() {
        return Vec::new();
    }
    let mut values = vec!["features.hooks=true".to_owned()];
    if !before.is_empty() {
        values.push(hook("PreToolUse", &before));
    }
    values.push(hook("PostToolUse", &after));
    values
        .into_iter()
        .flat_map(|value| ["-c".to_owned(), value])
        .collect()
}

/// Codex runs a new hook only once it is trusted. Trust exactly the ones this
/// app passed, from the list Codex gives, and none of the person's or the
/// project's. None when the check on tool results is not among them.
pub(crate) fn codex_trust(list: &Value) -> Option<Value> {
    let mut trust = Map::new();
    let mut covered = false;
    let folders = list.as_array().map_or_default(Vec::as_slice);
    for hook in folders
        .iter()
        .filter_map(|folder| folder.get("hooks")?.as_array())
        .flatten()
        .take(1024)
    {
        let text = |key: &str| hook.get(key).and_then(Value::as_str);
        let (Some(key), Some(hash)) = (text("key"), text("currentHash")) else {
            continue;
        };
        if key.starts_with("/<session-flags>/") {
            covered |= key.contains(":post_tool_use:");
            trust.insert(key.to_owned(), json!({"trusted_hash": hash}));
        }
    }
    covered.then_some(Value::Object(trust))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hooks_are_passed_and_only_they_are_trusted() -> anyhow::Result<()> {
        let keep = Keep::stand_in("/home/a b/keep".into());
        let settings: Value =
            serde_json::from_str(&claude(Some(&keep), Some("listen")).unwrap_or_default())?;
        assert_eq!(
            settings.pointer("/hooks/PostToolUse/0/hooks/0/command"),
            Some(&json!("'/home/a b/keep' hook post-tool-use"))
        );
        assert_eq!(
            settings.pointer("/hooks/PostToolUse/0/hooks/1/command"),
            Some(&json!("listen"))
        );
        assert_eq!(claude(None, None), None);
        assert_eq!(codex(None, None).len(), 0);
        assert_eq!(codex(None, Some("listen")).len(), 4);
        let flags = codex(Some(&keep), Some("listen"));
        assert_eq!(flags.len(), 6);
        assert!(flags.iter().any(|f| f.starts_with("hooks.PostToolUse=")
            && f.contains(r#"command="'/home/a b/keep' hook post-tool-use --codex""#)));
        let row = |key: &str| json!({"key": key, "currentHash": "sha256:1"});
        let ours = "/<session-flags>/config.toml:post_tool_use:0:0";
        let list = json!([{"hooks": [row(ours), row("/home/a/config.toml:post_tool_use:0:0")]}]);
        assert_eq!(
            codex_trust(&list),
            Some(json!({ours: {"trusted_hash": "sha256:1"}}))
        );
        assert_eq!(codex_trust(&json!([{"hooks": []}])), None);
        Ok(())
    }
}
