//! Turns `$name` in a prompt into the form each agent acts on.
use super::{Skill, disk};
use crate::Profile;
use regex::Regex;
use std::{path::Path, sync::LazyLock};

/// A prompt as the agent should read it. Claude runs a skill only from the
/// start of a message's last part, so that part travels on its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Spoken {
    pub(crate) text: String,
    pub(crate) command: Option<String>,
}

static MENTION: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(^|[\s(\[{*~（])\p{Sc}([\p{L}\p{N}_][\p{L}\p{N}_:.-]*)").ok());
static COMMAND: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^/[\p{L}\p{N}_][\p{L}\p{N}_:.-]*(\s|$)").ok());

struct Mention<'a> {
    start: usize,
    end: usize,
    skill: &'a Skill,
}

fn mentions<'a>(prompt: &str, skills: &'a [Skill]) -> Vec<Mention<'a>> {
    let Some(pattern) = MENTION.as_ref() else {
        return Vec::new();
    };
    pattern
        .captures_iter(prompt)
        .take(64)
        .filter_map(|found| {
            let (all, mut name) = (found.get(0)?, found.get(2)?.as_str());
            let start = found.get(1)?.end();
            // A full stop after a name ends the sentence, not the name.
            for _ in 0..3 {
                if let Some(skill) = skills.iter().find(|s| s.name == name) {
                    let cut = found.get(2)?.as_str().len().saturating_sub(name.len());
                    return Some(Mention {
                        start,
                        end: all.end().saturating_sub(cut),
                        skill,
                    });
                }
                name = name.strip_suffix(['.', ':', '-'])?;
            }
            None
        })
        .collect()
}

/// Follows T3 Code's `planClaudeSkillDispatch`: the last skill starts the
/// last part, and what follows it becomes its arguments.
fn claude(prompt: &str, found: &[Mention<'_>]) -> Spoken {
    let Some(last) = found.last() else {
        return Spoken {
            text: prompt.to_owned(),
            command: None,
        };
    };
    let mut leading = String::new();
    let mut at = 0;
    for mention in found {
        leading.push_str(prompt.get(at..mention.start).unwrap_or_default());
        leading.push('/');
        leading.push_str(&mention.skill.name);
        at = mention.end;
    }
    leading.push_str(prompt.get(at..).unwrap_or_default());
    let opens = prompt
        .get(..last.start)
        .is_none_or(|before| before.trim().is_empty());
    let after = prompt.get(last.end..).unwrap_or_default();
    let gap = if after.is_empty() || after.starts_with(char::is_whitespace) {
        ""
    } else {
        " "
    };
    Spoken {
        text: if opens {
            String::new()
        } else {
            leading.trim_end().to_owned()
        },
        command: Some(
            format!("/{}{gap}{after}", last.skill.name)
                .trim_end()
                .to_owned(),
        ),
    }
}

/// Agents without a form of their own are told where the instructions are.
fn pointed(prompt: &str, found: &[Mention<'_>]) -> String {
    let mut text = prompt.to_owned();
    let mut named = Vec::new();
    for mention in found {
        let Some(path) = &mention.skill.path else {
            continue;
        };
        if !named.contains(&path) {
            text.push_str(if named.is_empty() { "\n\n" } else { "\n" });
            text.push_str("[The user invoked the skill ");
            text.push_str(&mention.skill.name);
            text.push_str(". Follow the instructions at: ");
            text.push_str(&path.to_string_lossy());
            text.push(']');
            named.push(path);
        }
    }
    text
}

/// `prompt` for `profile`, with the skills it names in `folder` called.
pub(crate) fn speak(profile: &Profile, folder: &Path, prompt: &str) -> Spoken {
    let plain = Spoken {
        text: prompt.to_owned(),
        command: None,
    };
    let claude_here = profile.command == "claude";
    if claude_here && COMMAND.as_ref().is_some_and(|c| c.is_match(prompt)) {
        return Spoken {
            text: String::new(),
            command: Some(prompt.trim_end().to_owned()),
        };
    }
    // Codex reads `$name` itself.
    if profile.command == "codex" || !MENTION.as_ref().is_some_and(|m| m.is_match(prompt)) {
        return plain;
    }
    let mut skills = disk::skills(profile, folder);
    skills.extend(super::listed(profile));
    let found = mentions(prompt, &skills);
    if claude_here {
        claude(prompt, &found)
    } else {
        Spoken {
            text: pointed(prompt, &found),
            command: None,
        }
    }
}

#[cfg(test)]
pub(super) fn said(command: &str, prompt: &str, skills: &[Skill]) -> Spoken {
    let found = mentions(prompt, skills);
    if command == "claude" {
        claude(prompt, &found)
    } else {
        Spoken {
            text: pointed(prompt, &found),
            command: None,
        }
    }
}
