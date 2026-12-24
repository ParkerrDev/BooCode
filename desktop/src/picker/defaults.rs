use omarchycode::Profile;
use std::{collections::BTreeMap, io::Read, path::PathBuf};

pub type Defaults = BTreeMap<String, (String, String)>;

fn settings(profile: &Profile) -> Option<String> {
    let (var, relative, file) = match profile.command.as_str() {
        "codex" => ("CODEX_HOME", ".codex", "config.toml"),
        "claude" => ("CLAUDE_CONFIG_DIR", ".claude", "settings.json"),
        "opencode" => ("XDG_CONFIG_HOME", ".config", "opencode/opencode.json"),
        _ => return None,
    };
    let path = profile
        .home
        .clone()
        .or_else(|| std::env::var_os(var).map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|s| PathBuf::from(s).join(relative)))?
        .join(file);
    let meta = path.symlink_metadata().ok()?;
    if !path.is_absolute() || !meta.is_file() || meta.len() > 1_048_576 {
        return None;
    }
    let mut body = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(1_048_576)
        .read_to_string(&mut body)
        .ok()?;
    Some(body)
}

fn resolve(profile: &Profile) -> (String, String) {
    let raw = settings(profile).unwrap_or_default();
    let mut pair = if profile.command == "codex" {
        toml_edit::Document::parse(raw.as_str()).ok().map(|doc| {
            let get = |k: &str| {
                doc.as_table()
                    .get(k)
                    .and_then(toml_edit::Item::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            (get("model"), get("model_reasoning_effort"))
        })
    } else {
        serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .map(|doc| {
                let get = |k: &str| {
                    doc.get(k)
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                };
                (get("model"), get("effortLevel"))
            })
    }
    .unwrap_or_default();
    apply_args(&profile.args, &mut pair);
    full_name(&profile.command, &mut pair);
    pair
}

/// Settings may hold a short name such as `opus`: the model it stands for is
/// what runs, so that is what is kept. With nothing set, Claude Code runs on
/// the model new conversations start on.
fn full_name(command: &str, pair: &mut (String, String)) {
    let list = omarchycode::manifest::current();
    if command == "claude"
        && pair.0.is_empty()
        && let Some(start) = list.start(command)
    {
        start.clone_into(&mut pair.0);
    } else if let Some(model) = list.find(command, &pair.0) {
        pair.0.clone_from(&model.id);
    }
}
fn apply_args(input: &[String], pair: &mut (String, String)) {
    let mut args = input.iter().take(128);
    for _ in 0..128 {
        let Some(arg) = args.next() else { break };
        if arg == "--" {
            break;
        }
        let (flag, value) = if let Some(pair) = arg.split_once('=') {
            pair
        } else if matches!(
            arg.as_str(),
            "--model" | "-m" | "--effort" | "--thinking" | "--reasoning-effort" | "-c" | "--config"
        ) {
            let Some(value) = args.next() else { break };
            (arg.as_str(), value.as_str())
        } else {
            continue;
        };
        match flag {
            "--model" | "-m" => value.clone_into(&mut pair.0),
            "--effort" | "--thinking" | "--reasoning-effort" => value.clone_into(&mut pair.1),
            "-c" | "--config" => {
                if let Some(v) = value.strip_prefix("model_reasoning_effort=") {
                    v.trim_matches('"').clone_into(&mut pair.1);
                }
                if let Some(v) = value.strip_prefix("model=") {
                    v.trim_matches('"').clone_into(&mut pair.0);
                }
            }
            _ => {}
        }
    }
}

pub fn read(profiles: &[Profile]) -> Defaults {
    let mut out = Defaults::new();
    for profile in profiles.iter().take(64) {
        if !matches!(
            profile.command.as_str(),
            "claude" | "codex" | "opencode" | "bs" | "grok" | "agy" | "pi" | "hermes"
        ) {
            continue;
        }
        let pair = resolve(profile);
        if pair.0.len() <= 256
            && pair.1.len() <= 32
            && !pair
                .0
                .chars()
                .chain(pair.1.chars())
                .any(char::is_whitespace)
        {
            out.insert(profile.name.clone(), pair);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_config_and_explicit_overrides_resolve_together() -> anyhow::Result<()> {
        let home = tempfile::tempdir()?;
        std::fs::write(
            home.path().join("config.toml"),
            "model='first'\nmodel_reasoning_effort='medium'\n[unrelated]\nmodel='other'\n",
        )?;
        let mut p = Profile {
            name: "Local".into(),
            command: "codex".into(),
            args: vec![],
            home: Some(home.path().into()),
            usage_file: None,
            usage_account: None,
        };
        assert_eq!(resolve(&p), ("first".into(), "medium".into()));
        p.args = ["--model", "next", "-c", "model_reasoning_effort=high"]
            .map(String::from)
            .to_vec();
        assert_eq!(resolve(&p), ("next".into(), "high".into()));
        p.args = [
            "--model=older",
            "--effort=medium",
            "-m",
            "latest",
            "--",
            "--model=ignored",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(resolve(&p), ("latest".into(), "medium".into()));
        Ok(())
    }
}
