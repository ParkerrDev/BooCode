//! The coding agents running now, read from `ps` and `/proc`.

use super::{Call, Context, Host, MAX_ITEMS, Report, Result, pretty};
use serde::Serialize;

/// Command names of the coding agents.
const AGENTS: [&str; 15] = [
    "claude",
    "codex",
    "opencode",
    "grok",
    "cursor-agent",
    "gemini",
    "agy",
    "copilot",
    "qwen",
    "kimi",
    "aider",
    "crush",
    "amp",
    "pi",
    "hermes",
];

/// One running agent session.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Agent {
    pub tool: String,
    pub pid: u64,
    pub seconds: u64,
    pub folder: String,
    pub started_by: String,
}

/// The first word of TEXT and what follows it, as `read` splits a line.
fn word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    text.split_once(char::is_whitespace).unwrap_or((text, ""))
}

/// Who started an agent, from the parent's command name.
fn starter(parent: &str) -> String {
    match parent {
        "t3code" => "T3 Code",
        "boocode" | "p3code" | "tasto" | "pbraincode" | "omarchycode" => "BooCode",
        "bash" | "zsh" | "fish" | "sh" => "terminal",
        other => other,
    }
    .to_owned()
}

/// FOLDER with the home folder shown as `~`.
fn tilde(folder: String, home: Option<&str>) -> String {
    let Some(home) = home.filter(|home| !home.is_empty()) else {
        return folder;
    };
    match folder.strip_prefix(home) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("~{rest}"),
        _ => folder,
    }
}

/// One line of `ps -eo pid=,ppid=,etimes=,comm=,args=` as an agent session,
/// or nothing for other programs and for helpers agents run beside themselves.
fn agent(host: &dyn Host, ctx: &Context, line: &str) -> Option<Agent> {
    let (pid, rest) = word(line);
    let (parent_pid, rest) = word(rest);
    let (seconds, rest) = word(rest);
    let (comm, args) = word(rest);
    if !AGENTS.contains(&comm) || args.contains("--chrome-native-host") || args.contains("--type=")
    {
        return None;
    }
    let parent = host.comm(parent_pid).unwrap_or_else(|| "?".to_owned());
    if AGENTS.contains(&parent.as_str()) {
        return None;
    }
    let folder = host.cwd(pid).unwrap_or_else(|| "?".to_owned());
    Some(Agent {
        tool: comm.to_owned(),
        pid: pid.parse().ok()?,
        seconds: seconds.parse().ok()?,
        folder: tilde(folder, ctx.home.as_deref()),
        started_by: starter(&parent),
    })
}

pub(super) fn running(host: &dyn Host, ctx: &Context) -> Vec<Agent> {
    let mut call = Call::new("ps", &["-eo", "pid=,ppid=,etimes=,comm=,args="]);
    call.quiet = true;
    let Ok(ran) = host.run(&call) else {
        return Vec::new();
    };
    ran.text()
        .lines()
        .take(MAX_ITEMS)
        .filter_map(|line| agent(host, ctx, line))
        .collect()
}

/// Seconds as minutes, hours and minutes, or days and hours.
pub(super) fn age(seconds: u64) -> String {
    let (minutes, hours, days) = (seconds / 60, seconds / 3600, seconds / 86_400);
    if seconds < 3600 {
        format!("{minutes}m")
    } else if seconds < 86_400 {
        format!("{hours}h{:02}m", seconds % 3600 / 60)
    } else {
        format!("{days}d{:02}h", seconds % 86_400 / 3600)
    }
}

fn row(tool: &str, pid: &str, running: &str, by: &str, folder: &str) -> String {
    format!("{tool:<13} {pid:>8} {running:>8}  {by:<11} {folder}\n")
}

pub(super) fn command(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    let agents = running(host, ctx);
    if args.first().is_some_and(|arg| arg == "--json") {
        return pretty(&agents).map(Report::out);
    }
    if agents.is_empty() {
        return Ok(Report::out("no coding agents are running\n"));
    }
    let mut out = row("AGENT", "PID", "RUNNING", "STARTED BY", "FOLDER");
    for agent in &agents {
        out.push_str(&row(
            &agent.tool,
            &agent.pid.to_string(),
            &age(agent.seconds),
            &agent.started_by,
            &agent.folder,
        ));
    }
    Ok(Report::out(out))
}
