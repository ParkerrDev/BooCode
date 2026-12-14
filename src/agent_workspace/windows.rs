//! Windows on the agents' workspace: start programs and terminals there,
//! move windows of other programs there, list them and go there.

use super::{
    CLASS_PREFIX, Call, Context, DESK_PREFIX, Error, Host, Report, Result, WS, agents, desks, die,
    hypr_list, hyprctl, need_hyprland, pretty, quote, shown,
};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::{fmt::Write as _, path::Path, time::Duration};

/// The longest `grab --wait`, a day.
const MAX_WAIT: u64 = 86_400;

/// Start the shell command LINE on the agents' workspace, silently.
fn spawn(host: &dyn Host, ctx: &Context, line: &str) -> Result<()> {
    need_hyprland(host, ctx)?;
    let lua = format!(
        "hl.exec_cmd({}, {{ workspace = \"name:{WS} silent\" }})",
        quote::lua(line)
    );
    if hyprctl(host, None, &["eval", &lua])?.code != 0 {
        return die("Hyprland refused to start it");
    }
    Ok(())
}

/// Start LINE on the workspace, or on DESK when there is one.
fn start(host: &dyn Host, ctx: &Context, desk: Option<&str>, line: &str) -> Result<Report> {
    match desk {
        Some(desk) => desks::spawn(host, ctx, desk, line)?,
        None => spawn(host, ctx, line)?,
    }
    Ok(Report::default())
}

pub(super) fn run(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    let (desk, command) = match args {
        [flag, desk, command @ ..] if flag == "--desk" => (Some(desk.as_str()), command),
        [flag] if flag == "--desk" => return die("--desk needs a desk"),
        _ => (None, args),
    };
    if command.is_empty() {
        return die("run needs a command");
    }
    start(host, ctx, desk, &quote::words(command))
}

struct Terminal<'a> {
    title: &'a str,
    cwd: &'a str,
    hold: bool,
    desk: Option<&'a str>,
    command: &'a [String],
}

fn terminal<'a>(ctx: &'a Context, args: &'a [String]) -> Result<Terminal<'a>> {
    let mut options = Terminal {
        title: "agent",
        cwd: &ctx.cwd,
        hold: false,
        desk: None,
        command: args,
    };
    // Every turn takes at least one argument or stops.
    for _ in 0..=args.len() {
        match options.command {
            [flag, value, rest @ ..] if flag == "--desk" => {
                options.desk = Some(value.as_str());
                options.command = rest;
            }
            [flag, value, rest @ ..] if flag == "--title" => {
                options.title = value.as_str();
                options.command = rest;
            }
            [flag, value, rest @ ..] if flag == "--cwd" => {
                options.cwd = value.as_str();
                options.command = rest;
            }
            [flag] if flag == "--desk" => return die("--desk needs a desk"),
            [flag] if flag == "--title" => return die("--title needs a value"),
            [flag] if flag == "--cwd" => return die("--cwd needs a value"),
            [flag, rest @ ..] if flag == "--hold" => {
                options.hold = true;
                options.command = rest;
            }
            [flag, rest @ ..] if flag == "--" => {
                options.command = rest;
                break;
            }
            _ => break,
        }
    }
    Ok(options)
}

pub(super) fn term(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    let options = terminal(ctx, args)?;
    if !Path::new(options.cwd).is_dir() {
        return die(format!("no folder {}", options.cwd));
    }
    let inner = match (options.command.first(), options.hold) {
        (Some(first), true) => vec![
            "bash".to_owned(),
            "-c".to_owned(),
            format!(
                "{}; printf '\\n[%s exited %s; press Enter to close]' \"$0\" \"$?\"; read -r",
                quote::words(options.command)
            ),
            first.clone(),
        ],
        _ => options.command.to_vec(),
    };
    let line = format!(
        "cd {} && exec xdg-terminal-exec --app-id={CLASS_PREFIX}term --title={} {}",
        quote::word(options.cwd),
        quote::word(options.title),
        quote::words(&inner)
    );
    start(host, ctx, options.desk, &line)
}

/// Whole seconds for `grab --wait`.
fn seconds(text: &str) -> Result<u64> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    match text.parse::<u64>() {
        Ok(wait) if digits && wait <= MAX_WAIT => Ok(wait),
        _ => die("--wait needs whole seconds"),
    }
}

/// Windows of CLASS that are not on the agents' workspace yet.
fn strays(host: &dyn Host, class: &Regex) -> Result<Vec<String>> {
    let clients = hypr_list(host, None, "clients")?;
    Ok(clients
        .iter()
        .filter(|client| workspace(client) != Some(WS))
        .filter(|client| {
            client
                .get("class")
                .and_then(Value::as_str)
                .is_some_and(|name| class.is_match(name))
        })
        .filter_map(|client| client.get("address").and_then(Value::as_str))
        .map(str::to_owned)
        .collect())
}

/// Move the windows whose class matches a regex to the workspace, once. For
/// a program that a running instance starts (a Steam game, a browser
/// window), which `run` cannot place: Hyprland only places what it started.
pub(super) fn grab(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    let (wait, rest) = match args {
        [flag, value, rest @ ..] if flag == "--wait" => ((value.as_str(), seconds(value)?), rest),
        [flag, ..] if flag == "--wait" => return die("--wait needs whole seconds"),
        _ => (("60", 60), args),
    };
    let [class] = rest else {
        return die("grab needs one class (a regex)");
    };
    need_hyprland(host, ctx)?;
    let pattern = Regex::new(class).map_err(|_| Error::Die(format!("not a regex: {class}")))?;
    let tries = wait.1.saturating_mul(2);
    for attempt in 0..=tries {
        let addresses = strays(host, &pattern)?;
        if !addresses.is_empty() {
            for address in &addresses {
                let target = quote::lua(&format!("address:{address}"));
                let lua = format!(
                    "hl.dsp.window.move({{ workspace = \"name:{WS}\", follow = false, window = {target} }})"
                );
                if hyprctl(host, None, &["dispatch", &lua])?.code != 0 {
                    return die(format!("Hyprland refused to move {address}"));
                }
            }
            let moved = addresses.len();
            return Ok(Report::out(format!(
                "moved {moved} window(s) of {class} to the agents workspace\n"
            )));
        }
        if attempt < tries {
            host.sleep(Duration::from_millis(500));
        }
    }
    die(format!("no window of {class} came in {} seconds", wait.0))
}

fn workspace(client: &Value) -> Option<&str> {
    client.get("workspace")?.get("name")?.as_str()
}

#[derive(Serialize)]
struct Listed {
    address: Value,
    class: Value,
    title: Value,
    pid: Value,
}

fn field(client: &Value, name: &str) -> Value {
    client.get(name).cloned().unwrap_or(Value::Null)
}

pub(super) fn list(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    need_hyprland(host, ctx)?;
    let windows = hypr_list(host, None, "clients")?
        .iter()
        .filter(|client| workspace(client) == Some(WS))
        .map(|client| Listed {
            address: field(client, "address"),
            class: field(client, "class"),
            title: field(client, "title"),
            pid: field(client, "pid"),
        })
        .collect::<Vec<_>>();
    if args.first().is_some_and(|arg| arg == "--json") {
        return pretty(&windows).map(Report::out);
    }
    if windows.is_empty() {
        return Ok(Report::out("no windows on the agents workspace\n"));
    }
    let mut out = String::new();
    for w in &windows {
        let (class, title) = (shown(Some(&w.class)), shown(Some(&w.title)));
        let _written = writeln!(out, "{class}\t{title}");
    }
    Ok(Report::out(out))
}

/// Go to the workspace, or to a desk.
pub(super) fn show(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    need_hyprland(host, ctx)?;
    let target = match args.first() {
        Some(name) => {
            desks::load(host, ctx, name)?;
            format!("{DESK_PREFIX}{name}")
        }
        None => WS.to_owned(),
    };
    let lua = format!("hl.dsp.focus({{ workspace = \"name:{target}\" }})");
    hyprctl(host, None, &["dispatch", &lua])?.status()?;
    Ok(Report::default())
}

/// The live view in a terminal window of its own on the workspace.
pub(super) fn watch_window(ctx: &Context) -> Vec<String> {
    let mut argv = vec![
        "xdg-terminal-exec".to_owned(),
        format!("--app-id={CLASS_PREFIX}watch"),
        "--title=Agents".to_owned(),
    ];
    argv.extend(ctx.relaunch.iter().cloned());
    argv.push("watch".to_owned());
    argv
}

/// One frame of `watch`: the agents, the windows and the desks, drawn from
/// the top of a cleared terminal.
///
/// # Errors
///
/// When Hyprland cannot list the windows or the desks, as the script stopped.
pub fn screen(host: &dyn Host, ctx: &Context) -> Result<String> {
    let clock = host
        .run(&Call::new("date", &["+%H:%M:%S"]))
        .map(|ran| ran.text().trim_end_matches('\n').to_owned())
        .unwrap_or_default();
    let mut text = format!("\x1b[1mCoding agents running\x1b[0m   ({clock})\n\n");
    text.push_str(&agents::command(host, ctx, &[])?.out);
    text.push_str("\n\x1b[1mWindows on this workspace\x1b[0m\n\n");
    if ctx.hyprland {
        text.push_str(&list(host, ctx, &[])?.out);
        text.push_str(
            "\n\x1b[1mDesks\x1b[0m (each on its own workspace, in the bar after the robot)\n\n",
        );
        text.push_str(&desks::list(host, ctx, &[])?.out);
    }
    text.push_str("\nAgents open windows here with agent-ws run / agent-ws term. q quits.\n");
    Ok(format!("\x1b[H\x1b[2J{}\n", text.trim_end_matches('\n')))
}
