//! Asks an agent for its own list. Neither request reaches a model.
use super::{Command, MAX, Origin, Skill, disk};
use crate::{Profile, Result, check, provider::configure_home, rpc::invalid};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process,
};

const LIMIT: Duration = Duration::from_secs(12);
const MOST: u64 = 8_388_608;

/// Claude's commands that only make sense inside its own screen, or that
/// `BooCode` answers itself.
const OWN: [&str; 40] = [
    "add-dir",
    "agents",
    "auto-mode-setup",
    "autocompact",
    "clear",
    "color",
    "compact",
    "config",
    "context",
    "debug",
    "doctor",
    "effort",
    "export",
    "extra-usage",
    "fast",
    "focus",
    "heapdump",
    "help",
    "hooks",
    "ide",
    "import",
    "keybindings-help",
    "list-agents",
    "login",
    "logout",
    "mcp",
    "model",
    "output-style",
    "permissions",
    "recap",
    "reload-plugins",
    "reload-skills",
    "rename",
    "resume",
    "status",
    "terminal-setup",
    "ultrareview",
    "usage",
    "usage-credits",
    "vim",
];

type Lists = (Vec<Skill>, Vec<Command>);

/// Writes `ask` one line at a time and reads until `answer` finds its reply.
fn exchange(
    mut cmd: process::Command,
    ask: &[Value],
    answer: impl Fn(&Value) -> bool,
) -> Result<Value> {
    let mut lines = String::new();
    for item in ask {
        lines.push_str(&item.to_string());
        lines.push('\n');
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let mut child = cmd
                .kill_on_drop(true)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|_| invalid("The agent is not installed"))?;
            let mut pipe = child.stdin.take().ok_or_else(|| invalid("No input"))?;
            let out = child.stdout.take().ok_or_else(|| invalid("No output"))?;
            let mut out = BufReader::new(out.take(MOST)).lines();
            let reply = tokio::time::timeout(LIMIT, async {
                pipe.write_all(lines.as_bytes()).await?;
                pipe.flush().await?;
                for _ in 0..4096 {
                    let Some(line) = out.next_line().await? else {
                        break;
                    };
                    if let Ok(value) = serde_json::from_str::<Value>(&line)
                        && answer(&value)
                    {
                        return Ok(value);
                    }
                }
                Err(invalid("The agent closed without its list"))
            })
            .await
            .map_err(|_| invalid("The agent did not list its skills in time"))?;
            let _stopped = child.kill().await;
            reply
        })
}

fn text(value: &Value, key: &str) -> String {
    let value = value.get(key).and_then(Value::as_str).unwrap_or_default();
    let line = value.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().filter(|c| !c.is_control()).take(400).collect()
}

fn named(value: &Value) -> Option<String> {
    let name = value.get("name")?.as_str()?;
    (!name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control))
        .then(|| name.to_owned())
}

pub(super) fn claude(profile: &Profile, folder: &Path) -> Result<Lists> {
    let mut cmd = process::Command::new("claude");
    configure_home(&mut cmd, profile)?;
    cmd.current_dir(folder).args([
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--strict-mcp-config",
    ]);
    let ask =
        json!({"type":"control_request","request_id":"list","request":{"subtype":"initialize"}});
    let reply = exchange(cmd, &[ask], |v| {
        v.get("type").and_then(Value::as_str) == Some("control_response")
    })?;
    let rows = reply
        .pointer("/response/response/commands")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("Claude Code did not list its commands"))?;
    Ok(split(rows, &disk::skills(profile, folder)))
}

/// Claude lists skills and commands together. A skill says where it is from.
pub(super) fn split(rows: &[Value], disk: &[Skill]) -> Lists {
    let known: BTreeMap<&str, &Skill> = disk.iter().map(|s| (s.name.as_str(), s)).collect();
    let (mut skills, mut commands) = (Vec::new(), Vec::new());
    for row in rows.iter().take(MAX) {
        let Some(name) = named(row).filter(|n| !n.starts_with("__")) else {
            continue;
        };
        let source = row.get("source").and_then(Value::as_str);
        let own = known.get(name.as_str());
        let detail = text(row, "description");
        let ending = row.get("descriptionEnding").and_then(Value::as_str);
        let detail = ending
            .and_then(|end| detail.strip_suffix(end.trim()))
            .map(|cut| cut.trim_end().to_owned())
            .unwrap_or(detail);
        let origin = match source {
            Some("user") => Some(Origin::Personal),
            Some("project" | "local") => Some(Origin::Project),
            Some("plugin" | "synced") => Some(Origin::App),
            Some("managed") => Some(Origin::System),
            _ if own.is_some() => own.map(|s| s.origin),
            // A plugin's skill is named after its plugin.
            _ if name.contains(':') && !name.ends_with("(MCP)") => Some(Origin::App),
            _ => None,
        };
        match origin {
            Some(origin) => skills.push(Skill {
                path: own.and_then(|s| s.path.clone()),
                name,
                detail,
                origin,
            }),
            None if OWN.contains(&name.as_str()) => (),
            None => commands.push(Command { name, detail }),
        }
    }
    (skills, commands)
}

pub(super) fn codex(profile: &Profile, folder: &Path) -> Result<Vec<Skill>> {
    check(folder.is_absolute(), "Expected a full folder path")?;
    let mut cmd = process::Command::new("codex");
    configure_home(&mut cmd, profile)?;
    cmd.current_dir(folder).arg("app-server");
    let ask = [
        json!({"id":1,"method":"initialize","params":{"clientInfo":{
            "name":"boocode","title":"BooCode","version":env!("CARGO_PKG_VERSION")}}}),
        json!({"method":"initialized"}),
        json!({"id":2,"method":"skills/list","params":{"cwds":[folder]}}),
    ];
    let reply = exchange(cmd, &ask, |v| {
        v.get("id").and_then(Value::as_u64) == Some(2) && v.get("method").is_none()
    })?;
    let rows = reply
        .pointer("/result/data/0/skills")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("Codex did not list its skills"))?;
    Ok(rows.iter().take(MAX).filter_map(codex_skill).collect())
}

pub(super) fn codex_skill(row: &Value) -> Option<Skill> {
    if row.get("enabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let path = row.get("path").and_then(Value::as_str);
    let plugin =
        path.is_some_and(|p| p.contains("/.codex/plugins/") || p.contains("/.agents/plugins/"));
    let origin = match row.get("scope").and_then(Value::as_str) {
        _ if plugin => Origin::App,
        Some("repo" | "project") => Origin::Project,
        Some("user") => Origin::Personal,
        Some("system" | "admin") => Origin::System,
        _ => Origin::Provider,
    };
    let short = row
        .pointer("/interface/shortDescription")
        .or_else(|| row.get("shortDescription"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    Some(Skill {
        name: named(row)?,
        detail: short
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| text(row, "description")),
        origin,
        path: path.map(Into::into),
    })
}
