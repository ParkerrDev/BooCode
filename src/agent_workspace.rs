//! The agents' workspace in Hyprland. Coding agents open their windows there,
//! silently and without taking focus, and the user goes there to watch them.
//! An agent that needs a screen of its own makes a desk: a Hyprland of its
//! own, as one window on a workspace of its own (agents-NAME), where it can
//! click, type and take screenshots without touching the user's session.
//!
//! This is the Rust port of the bundled `agent-ws` script, with the same
//! commands, output and exit statuses. Every program it runs goes through
//! [`Host`], and every `hyprctl` call through one function, so tests drive it
//! with a fake and never reach a real Hyprland session. Nothing here prints:
//! a command returns an [`Outcome`] and the frontend shows it.

mod agents;
mod desks;
mod input;
mod quote;
mod system;
#[cfg(test)]
mod tests;
mod windows;

use serde::Serialize;
use serde_json::Value;
use std::{io, path::PathBuf, time::Duration};
pub use system::System;
pub use windows::screen;

/// The agents' workspace.
const WS: &str = "agents";
/// Windows whose app id or class starts with this go there by themselves.
const CLASS_PREFIX: &str = "agent.";
/// A desk's workspace is this and its name.
const DESK_PREFIX: &str = "agents-";
/// The headless output inside every desk.
const DESK_OUTPUT: &str = "AGENT";
/// The most entries read from any list that Hyprland or ps returns.
const MAX_ITEMS: usize = 4096;

pub const USAGE: &str = r#"agent-ws: the agents' workspace

  agent-ws run CMD [ARGS...]        start a program there, silently
  agent-ws term [--title T] [--cwd DIR] [--hold] [CMD [ARGS...]]
                                    open a terminal there, silently
  agent-ws grab [--wait S] CLASS    move windows of CLASS (a regex) there once,
                                    waiting up to S seconds (60) for them; for
                                    apps a running instance starts (Steam, a
                                    browser), which `run` cannot place
  agent-ws list [--json]            the windows on it
  agent-ws agents [--json]          the coding agents running now
  agent-ws watch                    a live view of the agents and the windows
  agent-ws show [DESK]              go to the workspace, or to a desk
  agent-ws help

Desks: a Hyprland of the agent's own, each on a workspace of its own
  agent-ws new [NAME]               make one (prints its name)
  agent-ws desks [--json]           the desks there are
  agent-ws run --desk DESK CMD...   start a program on a desk
  agent-ws term --desk DESK [...]   open a terminal on a desk
  agent-ws windows DESK [--json]    the windows on a desk
  agent-ws mouse DESK move X Y      move its pointer (pixels, 0 0 top left)
  agent-ws mouse DESK click [left|right|middle] [X Y]
  agent-ws mouse DESK scroll DY [DX]
  agent-ws type DESK TEXT           type text
  agent-ws key DESK KEY...          press keys: Return, ctrl+c, super+shift+q
  agent-ws shot DESK [FILE]         screenshot it (prints the file)
  agent-ws close DESK               shut it down

  agent-ws look [FILE]              screenshot YOUR screen (you are told each time)

Windows whose app id or class starts with "agent." go there by themselves.
"#;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// Stop with `agent-ws: MESSAGE` and exit status 1.
    #[error("{0}")]
    Die(String),
    /// A program it ran failed. Exit with that status, as the script did.
    #[error("a program it ran exited with status {0}")]
    Status(i32),
}

pub type Result<T> = std::result::Result<T, Error>;

fn die<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::Die(message.into()))
}

/// The session around a command, read once by the frontend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// `HYPRLAND_INSTANCE_SIGNATURE` is set.
    pub hyprland: bool,
    /// Where desks keep their records.
    pub desks: PathBuf,
    /// Where `look` keeps screenshots of the user's screen.
    pub looks: PathBuf,
    /// The Hyprland configuration a new desk starts with.
    pub desk_config: PathBuf,
    /// The folder a terminal opens in by default.
    pub cwd: String,
    /// The home folder, shown as `~` in agent folders.
    pub home: Option<String>,
    /// How this program starts itself again, for `watch-window`.
    pub relaunch: Vec<String>,
}

impl Context {
    /// The session as the script saw it. VAR reads one environment variable,
    /// with an empty value read as unset, and UID is the user's id.
    pub fn new(var: impl Fn(&str) -> Option<String>, uid: u32) -> Self {
        let runtime = var("XDG_RUNTIME_DIR");
        let desks = runtime
            .clone()
            .unwrap_or_else(|| format!("/run/user/{uid}"));
        let looks = runtime.unwrap_or_else(|| "/tmp".to_owned());
        let data = var("XDG_DATA_HOME")
            .or_else(|| var("HOME").map(|home| format!("{home}/.local/share")))
            .unwrap_or_default();
        let desk_config = var("AGENT_WS_DESK_CONFIG")
            .unwrap_or_else(|| format!("{data}/agent-workspace/desk.lua"));
        Self {
            hyprland: var("HYPRLAND_INSTANCE_SIGNATURE").is_some(),
            desks: PathBuf::from(format!("{desks}/agent-ws/desks")),
            looks: PathBuf::from(format!("{looks}/agent-ws/look")),
            desk_config: PathBuf::from(desk_config),
            cwd: var("PWD").unwrap_or_else(|| ".".to_owned()),
            home: var("HOME"),
            relaunch: vec!["agent-ws".to_owned()],
        }
    }
}

/// What a command printed: standard output and standard error.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub out: String,
    pub err: String,
}

impl Report {
    fn out(text: impl Into<String>) -> Self {
        Self {
            out: text.into(),
            err: String::new(),
        }
    }
}

/// What the frontend does after a command.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Print the report.
    Done(Report),
    /// Show [`screen`] every two seconds until the user presses q.
    Watch,
    /// Replace this process with the program and its arguments.
    Exec(Vec<String>),
}

/// One program to run, with its arguments and extra environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// Throw its standard error away, as `2>/dev/null` did.
    pub quiet: bool,
}

impl Call {
    fn new(program: &str, args: &[&str]) -> Self {
        Self {
            program: program.to_owned(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            env: Vec::new(),
            quiet: false,
        }
    }
}

/// How a program ended: its status (128 plus the signal when one killed it)
/// and its standard output.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ran {
    pub code: i32,
    pub stdout: Vec<u8>,
}

impl Ran {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /// Ok when it succeeded, or its status to exit with.
    fn status(self) -> Result<Self> {
        if self.code == 0 {
            Ok(self)
        } else {
            Err(Error::Status(self.code))
        }
    }
}

/// Everything outside the process: programs, the search path, time and
/// `/proc`. [`System`] is the real one; tests use a fake.
pub trait Host {
    /// Run a program to its end. Its standard error goes to ours unless quiet.
    ///
    /// # Errors
    ///
    /// When the program cannot be started.
    fn run(&self, call: &Call) -> io::Result<Ran>;
    /// Whether a program of that name is on the search path.
    fn has(&self, program: &str) -> bool;
    fn sleep(&self, time: Duration);
    /// The command name of a process, from `/proc/PID/comm`.
    fn comm(&self, pid: &str) -> Option<String>;
    /// The working folder of a process, from `/proc/PID/cwd`.
    fn cwd(&self, pid: &str) -> Option<String>;
}

/// A hyprctl command for the user's Hyprland, or with an instance for a
/// desk's. Every hyprctl call is made here.
fn hyprctl_call(instance: Option<&str>, args: &[&str]) -> Call {
    let mut call = Call::new("hyprctl", args);
    if let Some(instance) = instance {
        call.args
            .splice(0..0, ["-i".to_owned(), instance.to_owned()]);
    }
    call
}

/// Run hyprctl, its errors shown.
fn hyprctl(host: &dyn Host, instance: Option<&str>, args: &[&str]) -> Result<Ran> {
    host.run(&hyprctl_call(instance, args))
        .map_err(|error| Error::Die(format!("hyprctl did not run: {error}")))
}

/// A JSON list from hyprctl, such as `clients -j`.
fn hypr_list(host: &dyn Host, instance: Option<&str>, what: &str) -> Result<Vec<Value>> {
    let ran = hyprctl(host, instance, &[what, "-j"])?.status()?;
    match serde_json::from_slice::<Value>(&ran.stdout) {
        Ok(Value::Array(items)) => Ok(items.into_iter().take(MAX_ITEMS).collect()),
        _ => die(format!("hyprctl {what} did not return a list")),
    }
}

fn need_hyprland(host: &dyn Host, ctx: &Context) -> Result<()> {
    if !ctx.hyprland {
        return die("Hyprland is not running in this session");
    }
    if !host.has("hyprctl") {
        return die("hyprctl is not installed");
    }
    Ok(())
}

/// A value as jq's string interpolation shows it: strings bare, the rest JSON.
fn shown(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => "null".to_owned(),
    }
}

/// jq's truth: anything but null and false.
fn truthy(value: Option<&Value>) -> bool {
    !matches!(value, None | Some(Value::Null | Value::Bool(false)))
}

/// A list as jq prints it.
fn pretty<T: Serialize>(items: &[T]) -> Result<String> {
    serde_json::to_string_pretty(items)
        .map(|json| format!("{json}\n"))
        .map_err(|error| Error::Die(error.to_string()))
}

/// Run one command of agent-ws. ARGS are what follows `agent-ws`.
///
/// # Errors
///
/// [`Error::Die`] with the script's message when a command stops, or
/// [`Error::Status`] when a program it ran failed.
pub fn run(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Outcome> {
    let (command, rest) = match args.split_first() {
        Some((command, rest)) if !command.is_empty() => (command.as_str(), rest),
        Some((_, rest)) => ("help", rest),
        None => ("help", args),
    };
    let report = match command {
        "run" => windows::run(host, ctx, rest)?,
        "term" => windows::term(host, ctx, rest)?,
        "grab" => windows::grab(host, ctx, rest)?,
        "list" => windows::list(host, ctx, rest)?,
        "agents" => agents::command(host, ctx, rest)?,
        "watch" => return Ok(Outcome::Watch),
        "watch-window" => return Ok(Outcome::Exec(windows::watch_window(ctx))),
        "show" => windows::show(host, ctx, rest)?,
        "new" => desks::new(host, ctx, rest)?,
        "desks" => desks::list(host, ctx, rest)?,
        "windows" => desks::windows(host, ctx, rest)?,
        "close" => desks::close(host, ctx, rest)?,
        "mouse" => input::mouse(host, ctx, rest)?,
        "type" => input::type_text(host, ctx, rest)?,
        "key" => input::key(host, ctx, rest)?,
        "shot" => input::shot(host, ctx, rest)?,
        "look" => input::look(host, ctx, rest)?,
        "help" | "-h" | "--help" => Report::out(USAGE),
        _ => return die(format!("unknown command {command} (try: agent-ws help)")),
    };
    Ok(Outcome::Done(report))
}
