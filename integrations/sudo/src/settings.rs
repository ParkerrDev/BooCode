//! Claude Code's settings file, and the hooks BooCode keeps in it.
//!
//! The file is the user's, not ours. It is read as JSON, changed in the one
//! place that concerns BooCode, and written back through a sibling file and
//! one rename, with a copy kept first, so that a crash or a full disk part-way
//! through cannot leave Claude Code with unparseable settings and no hooks.

use crate::config;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// One hook BooCode registers with Claude Code.
#[derive(Debug, Clone, Copy)]
pub struct HookEvent {
    pub event: &'static str,
    /// Which tools it applies to; none for events that have no tool.
    pub matcher: Option<&'static str>,
    /// What follows `boocode sudo hook` on the command line.
    pub subcommand: &'static str,
    /// Seconds Claude Code waits for it.
    pub timeout: u64,
}

/// Hook events BooCode registers, with the matcher and timeout for each.
///
/// `matcher: "*"` matches every tool including MCP tools. Note that a matcher
/// made only of `[A-Za-z0-9_|, -]` is an *exact* string match, not a prefix,
/// so `"mcp__elevate__"` would match nothing. `"*"` is the documented
/// match-everything form.
pub const HOOK_EVENTS: &[HookEvent] = &[
    HookEvent {
        event: "UserPromptSubmit",
        matcher: None,
        subcommand: "user-prompt-submit",
        timeout: 10,
    },
    HookEvent {
        event: "PreToolUse",
        matcher: Some("*"),
        subcommand: "pre-tool-use",
        timeout: 15,
    },
    HookEvent {
        event: "PostToolUse",
        matcher: Some("*"),
        subcommand: "post-tool-use",
        timeout: 15,
    },
    HookEvent {
        event: "SessionStart",
        matcher: None,
        subcommand: "session-start",
        timeout: 10,
    },
    HookEvent {
        event: "SessionEnd",
        matcher: None,
        subcommand: "session-end",
        timeout: 30,
    },
];

/// Why the settings could not be read, changed or written.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("settings.json is not a JSON object")]
    NotAnObject,
    #[error("settings.json has a `hooks` key that is not an object")]
    HooksNotAnObject,
    /// Carries the name of the event.
    #[error("settings.json `hooks.{0}` is not an array")]
    EventNotAnArray(&'static str),
    #[error("{} is not valid JSON: {why}", .path.display())]
    Invalid {
        path: PathBuf,
        why: serde_json::Error,
    },
    #[error("cannot read {}: {why}", .path.display())]
    Read { path: PathBuf, why: std::io::Error },
    /// The directory for the file could not be made.
    #[error("{0}")]
    CreateDir(std::io::Error),
    /// The settings could not be written out as JSON.
    #[error("{0}")]
    Encode(serde_json::Error),
    #[error("cannot write {}: {why}", .path.display())]
    Write { path: PathBuf, why: std::io::Error },
    #[error("cannot replace {}: {why}", .path.display())]
    Replace { path: PathBuf, why: std::io::Error },
}

/// Where Claude Code keeps the user's settings.
#[must_use]
pub fn path() -> PathBuf {
    config::home().join(".claude/settings.json")
}

/// Where the skill that teaches the agent about BooCode is installed.
#[must_use]
pub fn skill_dir() -> PathBuf {
    config::home().join(".claude/skills/elevate")
}

/// The settings in `path`, or an empty object where there is no such file.
///
/// # Errors
///
/// Fails when the file exists and cannot be read, or is not valid JSON.
pub fn read(path: &Path) -> Result<Value, Error> {
    match std::fs::read(path) {
        Ok(raw) => serde_json::from_slice(&raw).map_err(|why| Error::Invalid {
            path: path.to_path_buf(),
            why,
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(why) => Err(Error::Read {
            path: path.to_path_buf(),
            why,
        }),
    }
}

/// Write the settings to `path`, through a sibling file and one rename.
///
/// Write and rename rather than truncate in place: this is the user's
/// settings file, and a crash or a full disk part-way through a direct write
/// would leave Claude Code with unparseable JSON and no hooks.
///
/// # Errors
///
/// Fails when the directory cannot be made, or the file cannot be written or
/// put in place.
pub fn write(path: &Path, value: &Value) -> Result<(), Error> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(Error::CreateDir)?;
    }
    let mut body = serde_json::to_vec_pretty(value).map_err(Error::Encode)?;
    body.push(b'\n');

    let tmp = path.with_extension("json.elevate-tmp");
    std::fs::write(&tmp, &body).map_err(|why| Error::Write {
        path: tmp.clone(),
        why,
    })?;
    std::fs::rename(&tmp, path).map_err(|why| {
        // The replacement did not happen, so the sibling is only litter; the
        // reason it did not is what gets reported.
        let _ = std::fs::remove_file(&tmp);
        Error::Replace {
            path: path.to_path_buf(),
            why,
        }
    })
}

/// Keep a copy before editing, because this file is the user's, not ours.
///
/// # Errors
///
/// Fails when the copy cannot be written.
pub fn backup(path: &Path, current: &Value) -> Result<(), Error> {
    if !path.exists() {
        return Ok(());
    }
    let copy = path.with_extension("json.elevate-backup");
    let body = serde_json::to_vec_pretty(current).map_err(Error::Encode)?;
    std::fs::write(&copy, body).map_err(|why| Error::Write { path: copy, why })
}

/// Does this hook group run `bin`'s hooks?
pub fn is_ours(group: &Value, bin: &str) -> bool {
    group
        .get("hooks")
        .and_then(Value::as_array)
        .is_some_and(|hooks| {
            hooks.iter().any(|h| {
                h.get("command")
                    .and_then(Value::as_str)
                    // Match the binary path exactly, with its trailing
                    // space, in either the quoted or bare form. A loose
                    // `starts_with(bin)` would also claim an unrelated hook
                    // belonging to a program called `elevate-something`.
                    .is_some_and(|c| {
                        (c.starts_with(&format!("{bin} ")) || c.starts_with(&format!("\"{bin}\" ")))
                            && c.contains(" hook ")
                    })
            })
        })
}

/// The hook group for one event: what Claude Code runs, and for which tools.
fn group_for(spec: &HookEvent, bin: &str) -> Value {
    let mut group = json!({
        "hooks": [{
            "type": "command",
            // Quoted: this is a shell-form hook, so an install prefix
            // containing a space would otherwise split into two words.
            "command": format!("\"{bin}\" hook {}", spec.subcommand),
            "timeout": spec.timeout,
            "statusMessage": "BooCode: checking for credential exposure",
        }]
    });
    if let (Some(matcher), Some(fields)) = (spec.matcher, group.as_object_mut()) {
        fields.insert("matcher".to_string(), json!(matcher));
    }
    group
}

/// Register `bin`'s hooks in `settings`, once each however often this runs.
///
/// # Errors
///
/// Fails when `settings`, or its `hooks`, are not objects, or the hooks of an
/// event are not an array.
pub fn add_hooks(settings: &mut Value, bin: &str) -> Result<(), Error> {
    let hooks = settings
        .as_object_mut()
        .ok_or(Error::NotAnObject)?
        .entry("hooks")
        .or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().ok_or(Error::HooksNotAnObject)?;

    for spec in HOOK_EVENTS {
        let list = hooks
            .entry(spec.event.to_string())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or(Error::EventNotAnArray(spec.event))?;

        // Idempotent: drop any previous BooCode group before adding ours, so
        // re-running the installer does not stack duplicates.
        list.retain(|group| !is_ours(group, bin));
        list.push(group_for(spec, bin));
    }
    Ok(())
}

/// Take `bin`'s hooks out of `settings`, and the events that leaves empty.
pub fn remove_hooks(settings: &mut Value, bin: &str) {
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else {
        return;
    };
    for groups in hooks.values_mut() {
        if let Some(list) = groups.as_array_mut() {
            list.retain(|group| !is_ours(group, bin));
        }
    }
    // Drop events we emptied out.
    hooks.retain(|_, v| v.as_array().is_none_or(|a| !a.is_empty()));
}

/// The events in `settings` that run `bin`'s hooks.
///
/// Counted through the same predicate the installer and uninstaller use.
/// Substring-matching the serialised settings was how this went wrong before:
/// the installed command is quoted (`"…/elevate" hook x`) and the check looked
/// for the bare form, so `doctor` reported the hooks missing while they were
/// demonstrably running. A posture command that gets its own posture wrong is
/// worse than no check at all.
pub fn registered_events<'a>(settings: &'a Value, bin: &str) -> Vec<&'a str> {
    settings
        .get("hooks")
        .and_then(Value::as_object)
        .map(|events| {
            events
                .iter()
                .filter(|(_, groups)| {
                    groups
                        .as_array()
                        .is_some_and(|list| list.iter().any(|g| is_ours(g, bin)))
                })
                .map(|(event, _)| event.as_str())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_groups_are_recognised_as_ours_only_when_they_are() {
        let bare = json!({"hooks":[{"type":"command","command":"/usr/local/bin/elevate hook post-tool-use"}]});
        let quoted = json!({"hooks":[{"type":"command","command":"\"/usr/local/bin/elevate\" hook post-tool-use"}]});
        // A different program whose name merely starts the same way.
        let neighbour =
            json!({"hooks":[{"type":"command","command":"/usr/local/bin/elevate-other hook x"}]});
        let unrelated = json!({"hooks":[{"type":"command","command":"jq -r .x"}]});

        assert!(is_ours(&bare, "/usr/local/bin/elevate"));
        assert!(is_ours(&quoted, "/usr/local/bin/elevate"));
        assert!(!is_ours(&neighbour, "/usr/local/bin/elevate"));
        assert!(!is_ours(&unrelated, "/usr/local/bin/elevate"));
    }

    const BIN: &str = "/opt/my tools/elevate";

    #[test]
    fn all_five_hooks_go_in_once_each_however_often_it_runs() {
        let mut settings = json!({"theme": "dark", "hooks": {"Stop": [{"hooks": []}]}});
        add_hooks(&mut settings, BIN).unwrap();
        add_hooks(&mut settings, BIN).unwrap();

        assert_eq!(settings["theme"], "dark");
        assert_eq!(settings["hooks"]["Stop"], json!([{"hooks": []}]));
        for spec in HOOK_EVENTS {
            let list = settings["hooks"][spec.event].as_array().unwrap();
            assert_eq!(list.len(), 1, "{}", spec.event);
            let hook = &list[0]["hooks"][0];
            assert_eq!(
                hook["command"],
                format!("\"{BIN}\" hook {}", spec.subcommand)
            );
            assert_eq!(hook["timeout"], spec.timeout);
            assert_eq!(hook["type"], "command");
            assert_eq!(
                hook["statusMessage"],
                "BooCode: checking for credential exposure"
            );
            match spec.matcher {
                Some(m) => assert_eq!(list[0]["matcher"], m),
                None => assert!(list[0].get("matcher").is_none()),
            }
        }
        assert_eq!(registered_events(&settings, BIN).len(), HOOK_EVENTS.len());
    }

    #[test]
    fn another_programs_hooks_are_left_where_they_are() {
        let theirs = json!({"hooks": [{"type": "command", "command": "jq -r .x"}]});
        let mut settings = json!({"hooks": {"PreToolUse": [theirs.clone()]}});
        add_hooks(&mut settings, BIN).unwrap();
        assert_eq!(settings["hooks"]["PreToolUse"][0], theirs);
        assert_eq!(settings["hooks"]["PreToolUse"].as_array().unwrap().len(), 2);

        remove_hooks(&mut settings, BIN);
        assert_eq!(settings, json!({"hooks": {"PreToolUse": [theirs]}}));
    }

    #[test]
    fn removing_the_hooks_drops_the_events_it_empties() {
        let mut settings = json!({"model": "x"});
        add_hooks(&mut settings, BIN).unwrap();
        remove_hooks(&mut settings, BIN);
        assert_eq!(settings, json!({"model": "x", "hooks": {}}));
        // and there is nothing to remove from settings with no hooks at all
        let mut bare = json!({"model": "x"});
        remove_hooks(&mut bare, BIN);
        assert_eq!(bare, json!({"model": "x"}));
    }

    #[test]
    fn settings_that_are_not_shaped_like_settings_are_refused_in_so_many_words() {
        assert_eq!(
            add_hooks(&mut json!([1]), BIN).unwrap_err().to_string(),
            "settings.json is not a JSON object"
        );
        assert_eq!(
            add_hooks(&mut json!({"hooks": 3}), BIN)
                .unwrap_err()
                .to_string(),
            "settings.json has a `hooks` key that is not an object"
        );
        assert_eq!(
            add_hooks(&mut json!({"hooks": {"PreToolUse": {}}}), BIN)
                .unwrap_err()
                .to_string(),
            "settings.json `hooks.PreToolUse` is not an array"
        );
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("elevate-settings-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_file_is_written_whole_with_a_copy_of_what_it_replaced() {
        let dir = scratch("write");
        let file = dir.join(".claude/settings.json");
        assert_eq!(read(&file).unwrap(), json!({}), "no file is no settings");

        write(&file, &json!({"b": 1, "a": [true]})).unwrap();
        // Keys come out in order, two spaces in, and the file ends in a newline.
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "{\n  \"a\": [\n    true\n  ],\n  \"b\": 1\n}\n"
        );
        assert!(!file.with_extension("json.elevate-tmp").exists());

        let before = read(&file).unwrap();
        backup(&file, &before).unwrap();
        write(&file, &json!({"changed": true})).unwrap();
        let kept: Value = serde_json::from_slice(
            &std::fs::read(file.with_extension("json.elevate-backup")).unwrap(),
        )
        .unwrap();
        assert_eq!(kept, before);

        std::fs::write(&file, "{ not json").unwrap();
        let message = read(&file).unwrap_err().to_string();
        assert!(
            message.contains("settings.json is not valid JSON: "),
            "{message}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_is_kept_of_a_file_that_was_not_there() {
        let dir = scratch("nobackup");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        backup(&file, &json!({})).unwrap();
        assert!(!file.with_extension("json.elevate-backup").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
