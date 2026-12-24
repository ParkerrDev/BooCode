//! The MCP servers in an agent's own settings. Only names, a program's name
//! and a web address's host leave this file: arguments, headers and
//! variables can hold keys.
use super::{MAX, Server, disk};
use crate::Profile;
use serde_json::Value;
use std::{collections::BTreeMap, ffi::OsStr, path::Path};

const MOST: u64 = 8_388_608;

fn json(path: &Path) -> Option<Value> {
    let size = path.metadata().ok()?.len();
    if size > MOST {
        return None;
    }
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// A program's file name, or an address up to its path.
fn shown(command: &str) -> String {
    let command = command.trim();
    if let Some((scheme, rest)) = command.split_once("://") {
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let host = host.rsplit('@').next().unwrap_or_default();
        return format!("{scheme}://{host}");
    }
    let program = command.split_whitespace().next().unwrap_or_default();
    Path::new(program)
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or_default()
        .to_owned()
}

/// `BooCode`'s own way to start a server only once it is used.
const LAZY: &str = "mcp-lazy";

/// The program a lazy start is for: the word after `--`.
fn behind(entry: &serde_json::Map<String, Value>) -> Option<&str> {
    let mut words = ["command", "args"]
        .into_iter()
        .filter_map(|key| entry.get(key)?.as_array())
        .flatten()
        .filter_map(Value::as_str)
        .skip_while(|word| *word != "--");
    words.nth(1)
}

fn server(name: &str, value: &Value, project: bool) -> Option<Server> {
    let entry = value.as_object()?;
    let first = |key: &str| {
        let value = entry.get(key)?;
        value
            .as_str()
            .or_else(|| value.as_array()?.first()?.as_str())
    };
    let runs = ["url", "serverUrl", "httpUrl", "command"]
        .into_iter()
        .find_map(first)
        .map(shown)?;
    let real = (runs == LAZY).then(|| behind(entry)).flatten();
    let flag = |key: &str| entry.get(key).and_then(Value::as_bool);
    Some(Server {
        name: name.to_owned(),
        runs: real.map_or(runs, shown),
        on: flag("enabled") != Some(false) && flag("disabled") != Some(true),
        project,
    })
}

pub(super) fn listed(map: Option<&Value>, project: bool) -> Vec<Server> {
    map.and_then(Value::as_object)
        .into_iter()
        .flatten()
        .take(MAX)
        .filter_map(|(name, value)| server(name, value, project))
        .collect()
}

/// The `[mcp_servers.NAME]` tables of a TOML file, with the keys used here.
pub(super) fn tables(text: &str) -> Vec<Server> {
    let mut found: BTreeMap<String, (String, bool)> = BTreeMap::new();
    let mut open: Option<String> = None;
    for line in text.lines().take(100_000) {
        let line = line.trim();
        if let Some(head) = line.strip_prefix('[') {
            let head = head.split(']').next().unwrap_or_default();
            open = head
                .strip_prefix("mcp_servers.")
                .map(|n| n.trim_matches('"').to_owned())
                .filter(|n| !n.is_empty() && !n.contains('.'));
            if let Some(name) = &open
                && found.len() < MAX
            {
                found.entry(name.clone()).or_insert((String::new(), true));
            }
            continue;
        }
        let (Some(name), Some((key, value))) = (&open, line.split_once('=')) else {
            continue;
        };
        let Some(entry) = found.get_mut(name) else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "command" | "url" => entry.0 = shown(value.trim_matches(['"', '\''])),
            "args" if entry.0 == LAZY => {
                let real = value
                    .split_once("\"--\"")
                    .and_then(|(_, r)| r.split('"').nth(1));
                entry.0 = real.map_or_else(|| LAZY.to_owned(), shown);
            }
            "enabled" => entry.1 = !value.starts_with("false"),
            _ => (),
        }
    }
    found
        .into_iter()
        .map(|(name, (runs, on))| Server {
            name,
            runs,
            on,
            project: false,
        })
        .collect()
}

fn toml(path: &Path) -> Vec<Server> {
    std::fs::read_to_string(path).map_or_default(|text| tables(&text))
}

fn claude(home: &Path, moved: Option<&Path>, folder: &Path) -> Vec<Server> {
    let file = moved.map_or_else(|| home.join(".claude.json"), |dir| dir.join(".claude.json"));
    let settings = json(&file).unwrap_or_default();
    let mut all = Vec::new();
    for at in disk::upward(folder) {
        if let Some(near) = json(&at.join(".mcp.json")) {
            all.extend(listed(near.get("mcpServers"), true));
        }
        let own = settings
            .get("projects")
            .and_then(|p| p.get(at.to_string_lossy().as_ref()));
        all.extend(listed(own.and_then(|p| p.get("mcpServers")), true));
    }
    all.extend(listed(settings.get("mcpServers"), false));
    all
}

/// The servers `profile` starts in `folder`, the project's first.
pub(super) fn read(profile: &Profile, folder: &Path) -> Vec<Server> {
    let Some(home) = disk::home() else {
        return Vec::new();
    };
    let moved = profile
        .account_variables()
        .unwrap_or_default()
        .into_iter()
        .next()
        .map(|(_, dir)| std::path::PathBuf::from(dir));
    let moved = moved.as_deref();
    let mut all = match profile.command.as_str() {
        "claude" => claude(&home, moved, folder),
        "codex" => toml(
            &moved
                .map_or_else(|| home.join(".codex"), Path::to_path_buf)
                .join("config.toml"),
        ),
        "grok" => toml(&home.join(".grok/config.toml")),
        "opencode" => {
            let file = json(&home.join(".config/opencode/opencode.json")).unwrap_or_default();
            let mcp = file.get("mcp");
            let mut all = listed(mcp, false);
            all.extend(listed(mcp.and_then(|m| m.get("servers")), false));
            all
        }
        "agy" => {
            let file = json(&home.join(".gemini/config/mcp_config.json")).unwrap_or_default();
            listed(file.get("mcpServers"), false)
        }
        _ => Vec::new(),
    };
    let mut seen = std::collections::BTreeSet::new();
    all.retain(|s| seen.insert(s.name.clone()));
    all
}
