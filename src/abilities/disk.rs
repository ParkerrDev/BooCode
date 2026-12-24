//! Skills in folders: one folder each, with a `SKILL.md` that opens on its
//! name and description.
use super::{MAX, Origin, Skill};
use crate::Profile;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

/// Enough for any header, and the most read of one file.
const HEADER: u64 = 65_536;
const DEPTH: usize = 12;

/// The header of a `SKILL.md`.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Header {
    pub(super) name: Option<String>,
    pub(super) detail: String,
    /// The agent uses it on its own, and people do not call it.
    pub(super) hidden: bool,
}

pub(super) fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn unquoted(value: &str) -> String {
    let value = value.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|v| v.strip_suffix(quote))
        {
            return inner.replace("\\\"", "\"").replace("''", "'");
        }
    }
    value.to_owned()
}

/// Reads the few plain YAML keys used here, with folded and literal blocks.
pub(super) fn header(text: &str) -> Option<Header> {
    let body = text.trim_start_matches('\u{feff}').strip_prefix("---")?;
    let (top, _) = body.split_once("\n---")?;
    let mut keys: BTreeMap<&str, String> = BTreeMap::new();
    let mut open: Option<&str> = None;
    for line in top.lines() {
        if line.starts_with([' ', '\t']) {
            if let Some(value) = open.and_then(|key| keys.get_mut(key)) {
                if !value.is_empty() {
                    value.push(' ');
                }
                value.push_str(line.trim());
            }
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            open = None;
            continue;
        };
        let value = value.trim();
        let block = matches!(value.trim_end_matches(['-', '+']), ">" | "|");
        open = Some(key.trim());
        keys.insert(
            key.trim(),
            if block {
                String::new()
            } else {
                value.to_owned()
            },
        );
    }
    let read = |key: &str| keys.get(key).map(|v| unquoted(v)).filter(|v| !v.is_empty());
    let hidden = read("user-invocable").is_some_and(|v| {
        matches!(
            v.to_ascii_lowercase().as_str(),
            "false" | "no" | "off" | "0"
        )
    });
    Some(Header {
        name: read("name"),
        detail: read("description").unwrap_or_default(),
        hidden,
    })
}

fn read(path: &Path) -> Option<Header> {
    let mut text = String::new();
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(HEADER)
        .read_to_end(&mut bytes)
        .ok()?;
    text.push_str(&String::from_utf8_lossy(&bytes));
    header(&text)
}

/// The skills directly inside `folder`, by name.
pub(super) fn folder(folder: &Path, origin: Origin, prefix: Option<&str>) -> Vec<Skill> {
    let Ok(entries) = folder.read_dir() else {
        return Vec::new();
    };
    let mut names: Vec<PathBuf> = entries
        .take(4096)
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    names.sort_unstable();
    names
        .into_iter()
        .filter_map(|dir| {
            let path = dir.join("SKILL.md");
            let head = read(&path)?;
            if head.hidden {
                return None;
            }
            let file = dir.file_name().and_then(OsStr::to_str)?;
            let name = head.name.unwrap_or_else(|| file.to_owned());
            Some(Skill {
                name: prefix.map_or_else(|| name.clone(), |p| format!("{p}:{name}")),
                detail: head.detail,
                origin,
                path: Some(path),
            })
        })
        .take(MAX)
        .collect()
}

/// `folder` and the folders above it, up to the repository's top.
pub(super) fn upward(folder: &Path) -> Vec<&Path> {
    let mut found = Vec::new();
    for at in folder.ancestors().take(DEPTH) {
        found.push(at);
        if at.join(".git").exists() {
            return found;
        }
    }
    found.truncate(1);
    found
}

/// Where each agent looks, nearest first. A name found twice counts once.
fn places(profile: &Profile, project: &Path) -> Vec<(PathBuf, Origin)> {
    let Some(home) = home() else {
        return Vec::new();
    };
    let (near, far): (&[&str], &[&str]) = match profile.command.as_str() {
        "claude" => (&[".claude/skills"], &[".claude/skills"]),
        "codex" => (
            &[".codex/skills", ".agents/skills"],
            &[".codex/skills", ".agents/skills"],
        ),
        "opencode" => (
            &[".opencode/skills", ".claude/skills", ".agents/skills"],
            &[
                ".config/opencode/skills",
                ".claude/skills",
                ".agents/skills",
            ],
        ),
        "agy" => (
            &[".gemini/skills", ".agents/skills", ".agent/skills"],
            &[".gemini/config/skills", ".gemini/antigravity-cli/skills"],
        ),
        "grok" => (
            &[".grok/skills", ".agents/skills", ".claude/skills"],
            &[".grok/skills", ".agents/skills", ".claude/skills"],
        ),
        _ => (&[], &[]),
    };
    let mut all = Vec::new();
    for at in upward(project) {
        for name in near {
            all.push((at.join(name), Origin::Project));
        }
    }
    let own = profile
        .account_variables()
        .unwrap_or_default()
        .into_iter()
        .find(|(key, _)| matches!(*key, "CLAUDE_CONFIG_DIR" | "CODEX_HOME"));
    if let Some((_, dir)) = own {
        all.push((PathBuf::from(dir).join("skills"), Origin::Personal));
    }
    for name in far {
        all.push((home.join(name), Origin::Personal));
    }
    all
}

pub(super) fn skills(profile: &Profile, project: &Path) -> Vec<Skill> {
    let mut seen = BTreeSet::new();
    let mut done = BTreeSet::new();
    let mut all = Vec::new();
    for (place, origin) in places(profile, project) {
        let real = place.canonicalize().unwrap_or_else(|_| place.clone());
        if !done.insert(real) {
            continue;
        }
        for skill in folder(&place, origin, None) {
            if seen.insert(skill.name.to_lowercase()) {
                all.push(skill);
            }
        }
    }
    all.sort_by_cached_key(|s| s.name.to_lowercase());
    all
}
