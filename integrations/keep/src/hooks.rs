//! Claude Code hooks, for the routes around the tools.
//!
//! | hook               | what it does                                                  |
//! |--------------------|---------------------------------------------------------------|
//! | `PreToolUse`       | Refuses commands that read keep's items out of the keyring,   |
//! |                    | or run keep's person-only commands, or open its runtime files.|
//! | `PostToolUse`      | Rewrites a tool result that holds a saved secret.             |
//! | `UserPromptSubmit` | Stops a prompt that holds a saved secret before the model     |
//! |                    | sees it.                                                      |
//!
//! Each fails silent and open when the keyring cannot be read: a hook that
//! broke every tool call would be worse than none. A guardrail against an
//! agent helpfully going around keep, not a sandbox against a determined one.

use crate::item::Item;
use crate::scrub::Scrubbers;
use crate::store::Keyring;
use boocode_sudo::secret::Secret;
use serde_json::{json, Value};

/// What a hook says: JSON for Claude Code, a message for the person, and
/// whether to block (exit 2).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Verdict {
    pub stdout: Option<Value>,
    pub stderr: Option<String>,
    pub block: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hook {
    PreToolUse,
    PostToolUse,
    UserPromptSubmit,
}

impl Hook {
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        match word {
            "pre-tool-use" => Some(Self::PreToolUse),
            "post-tool-use" => Some(Self::PostToolUse),
            "user-prompt-submit" => Some(Self::UserPromptSubmit),
            _ => None,
        }
    }
}

/// Whose hook this is. They take a rewritten tool result differently.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Agent {
    #[default]
    Claude,
    /// Codex has no field for a new result. A blocked one is replaced by the
    /// reason, so the redacted result is the reason.
    Codex,
}

/// Run `hook` on its JSON payload.
#[must_use]
pub fn run(hook: Hook, raw: &str, keyring: &dyn Keyring, agent: Agent) -> Verdict {
    let Ok(payload) = serde_json::from_str::<Value>(raw) else {
        return Verdict::default();
    };
    match hook {
        Hook::PreToolUse => pre_tool_use(&payload),
        Hook::PostToolUse => with_secrets(keyring, |all, s| post_tool_use(&payload, all, s, agent)),
        Hook::UserPromptSubmit => with_secrets(keyring, |all, s| user_prompt(&payload, all, s)),
    }
}

fn with_secrets(
    keyring: &dyn Keyring,
    then: impl FnOnce(&[(Item, Secret)], &Scrubbers) -> Verdict,
) -> Verdict {
    match keyring.all() {
        Ok(all) if !all.is_empty() => then(&all, &Scrubbers::of(&all)),
        _ => Verdict::default(),
    }
}

/// Note which secrets `text` holds. They were stopped before the model.
fn note(all: &[(Item, Secret)], scrub: &Scrubbers, text: &str, place: &str) {
    let held = scrub.holding(&[text]);
    let items: Vec<&Item> = held
        .iter()
        .filter_map(|at| all.get(*at).map(|(item, _)| item))
        .collect();
    // A record that cannot be written does not let the secret through.
    let _ = crate::exposure::record(&items, place, false);
}

fn deny(reason: &str) -> Verdict {
    Verdict {
        stdout: Some(json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": reason,
            }
        })),
        ..Verdict::default()
    }
}

const SETTINGS: &str = "What agents may do with keep is the person's to set: in BooCode, or with \
                        `keep settings` at their own terminal.";

/// The commands of keep that no agent runs.
const PERSONS: [&str; 9] = [
    "answer",
    "app",
    "mcp",
    "add",
    "edit",
    "trust",
    "import-file",
    "export",
    "settings",
];

/// Why a shell command is refused, if it is.
#[must_use]
pub fn refused_command(command: &str) -> Option<&'static str> {
    let c = command.to_ascii_lowercase();
    let reads_keyring =
        c.contains("secret-tool") && ["lookup", "search"].iter().any(|w| c.contains(w));
    if reads_keyring && (c.contains("dev.keep") || c.contains("--all") || c.contains("keep:")) {
        return Some(
            "That reads keep's saved secrets out of the keyring. Use keep_run, keep_type or keep_fill: \
             they hand a secret to what needs it without it reaching you.",
        );
    }
    if c.contains("org.freedesktop.secrets")
        || c.contains("secretstorage")
        || c.contains("gi.repository.secret")
    {
        return Some(
            "That talks to the Secret Service directly, going around keep. Use keep's tools.",
        );
    }
    // A command on the next line is another command.
    let c = c.replace('\n', ";;");
    let words: Vec<&str> = c
        .split(|ch: char| ch.is_whitespace() || ";&|()`".contains(ch))
        .collect();
    let runs_keep = words.windows(2).any(|w| {
        matches!(w, [program, verb] if program.rsplit('/').next() == Some("keep")
            && PERSONS.contains(verb))
    });
    if runs_keep {
        return Some(
            "Those keep commands are the person's (typing a value, changing what a secret allows) or the \
             MCP server's. Use the keep_* tools, and keep_ask to have the person type a value.",
        );
    }
    if c.contains("/keep/files/") || c.contains("/keep/requests/") {
        return Some("Those are keep's private hand-over files. Use keep's tools.");
    }
    if c.contains("/keep/settings.json") {
        return Some(SETTINGS);
    }
    None
}

fn pre_tool_use(payload: &Value) -> Verdict {
    let input = payload.get("tool_input").cloned().unwrap_or(Value::Null);
    let command = input.get("command").and_then(Value::as_str).unwrap_or("");
    if let Some(why) = refused_command(command) {
        return deny(why);
    }
    let path = ["file_path", "path", "notebook_path"]
        .iter()
        .find_map(|k| input.get(*k).and_then(Value::as_str))
        .unwrap_or("");
    if path.contains("/keep/files/") || path.contains("/keep/requests/") {
        return deny("Those are keep's private hand-over files. Use keep's tools.");
    }
    if path.ends_with("/keep/settings.json") {
        return deny(SETTINGS);
    }
    Verdict::default()
}

fn post_tool_use(
    payload: &Value,
    all: &[(Item, Secret)],
    scrub: &Scrubbers,
    agent: Agent,
) -> Verdict {
    let Some(response) = payload.get("tool_response") else {
        return Verdict::default();
    };
    let encoded = response.to_string();
    let (clean, hits) = scrub.bytes(encoded.as_bytes());
    if hits == 0 {
        return Verdict::default();
    }
    let tool = payload
        .get("tool_name")
        .and_then(Value::as_str)
        .unwrap_or("a tool");
    note(all, scrub, &encoded, &format!("{tool} output"));
    // Markers only replace the inside of string literals, so this parses; if
    // it ever does not, stop rather than let the original through.
    let Ok(rewritten) = serde_json::from_slice::<Value>(&clean) else {
        return Verdict {
            stderr: Some(format!("keep: {tool} printed a saved secret and it could not be redacted. Treat it as exposed.")),
            block: true,
            ..Verdict::default()
        };
    };
    if agent == Agent::Codex {
        let plain = rewritten
            .as_str()
            .map_or_else(|| rewritten.to_string(), str::to_string);
        return Verdict {
            stdout: Some(json!({
                "decision": "block",
                "reason": format!("The tool ran. keep took a saved secret out of its result:\n{plain}"),
            })),
            ..Verdict::default()
        };
    }
    Verdict {
        stdout: Some(json!({
            "hookSpecificOutput": { "hookEventName": "PostToolUse", "updatedToolOutput": rewritten },
            "systemMessage": format!("keep: redacted a saved secret from {tool} output ({hits} time(s)). Something printed it."),
        })),
        ..Verdict::default()
    }
}

fn user_prompt(payload: &Value, all: &[(Item, Secret)], scrub: &Scrubbers) -> Verdict {
    let prompt = payload.get("prompt").and_then(Value::as_str).unwrap_or("");
    if !scrub.finds(prompt) {
        return Verdict::default();
    }
    note(all, scrub, prompt, "a message");
    Verdict {
        stderr: Some(
            "\n  keep stopped this message: it has one of your saved secrets in it.\n  \
             Nothing was sent to the model. The agent can use the secret by name: ask for the task in plain words.\n"
                .into(),
        ),
        block: true,
        ..Verdict::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::fake::Fake;

    fn denied(v: &Verdict) -> bool {
        v.stdout
            .as_ref()
            .is_some_and(|o| o["hookSpecificOutput"]["permissionDecision"] == "deny")
    }

    #[test]
    fn reading_keeps_items_by_hand_is_refused() {
        for bad in [
            "secret-tool lookup service dev.keep.secret name gh",
            "secret-tool search --all service x",
            "~/.local/bin/keep answer abc123",
            "keep mcp <<< '{}'",
            "keep export /tmp/all.csv --csv",
            "keep import-file /tmp/all.csv",
            "keep settings agents_forget true",
            "echo '{}' > ~/.config/keep/settings.json",
            "cat $XDG_RUNTIME_DIR/keep/files/0011",
            "python3 -c 'import secretstorage'",
        ] {
            assert!(refused_command(bad).is_some(), "{bad}");
        }
        for fine in [
            "keep ls",
            "git commit -m 'keep answer short'x",
            "ls ~/keep",
            "cd ~/keep\nexport A=1",
            "secret-tool --help",
        ] {
            assert!(refused_command(fine).is_none(), "{fine}");
        }
    }

    #[test]
    fn a_secret_in_a_tool_result_is_rewritten() {
        let keyring = Fake::with(&[(Item::new("gh", "x"), "ghp_supersecret_value_1")]);
        let raw = json!({ "tool_name": "Bash", "tool_response": { "stdout": "token=ghp_supersecret_value_1" } }).to_string();
        let v = run(Hook::PostToolUse, &raw, &keyring, Agent::Claude);
        let out = v.stdout.unwrap();
        let text = out["hookSpecificOutput"]["updatedToolOutput"]["stdout"]
            .as_str()
            .unwrap();
        assert!(!text.contains("supersecret"), "{text}");
        let v = run(Hook::PostToolUse, &raw, &keyring, Agent::Codex);
        let out = v.stdout.unwrap();
        assert_eq!(out["decision"], "block");
        let reason = out["reason"].as_str().unwrap();
        assert!(reason.contains("token=") && !reason.contains("supersecret"));
    }

    #[test]
    fn a_prompt_with_a_secret_is_stopped_and_one_without_is_not() {
        let keyring = Fake::with(&[(Item::new("gh", "x"), "ghp_supersecret_value_1")]);
        let bad = json!({ "prompt": "use ghp_supersecret_value_1 please" }).to_string();
        assert!(run(Hook::UserPromptSubmit, &bad, &keyring, Agent::Claude).block);
        let fine = json!({ "prompt": "use my github token" }).to_string();
        assert_eq!(
            run(Hook::UserPromptSubmit, &fine, &keyring, Agent::Claude),
            Verdict::default()
        );
    }

    #[test]
    fn the_read_tool_cannot_open_handover_files() {
        let keyring = Fake::default();
        let raw = json!({ "tool_name": "Read", "tool_input": { "file_path": "/run/user/1000/keep/requests/ab.json" } }).to_string();
        assert!(denied(&run(
            Hook::PreToolUse,
            &raw,
            &keyring,
            Agent::Claude
        )));
    }
}
