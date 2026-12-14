//! Desks: a Hyprland of an agent's own, running as one window on a
//! workspace of its own. Each desk keeps its record in a folder of the
//! runtime directory: `instance` (its Hyprland) and `socket` (its Wayland).

use super::{
    Call, Context, DESK_OUTPUT, DESK_PREFIX, Error, Host, MAX_ITEMS, Report, Result, die,
    hypr_list, hyprctl, hyprctl_call, need_hyprland, pretty, quote, shown, truthy,
};
use serde::Serialize;
use serde_json::Value;
use std::{fmt::Write as _, fs, path::Path, time::Duration};

/// The most desks `new` names by itself.
const MAX_DESKS: u32 = 99;
/// How many times `new` looks, a tenth of a second apart, for the desk's
/// Hyprland and then for its screen.
const STARTUP_TRIES: u32 = 100;
const STARTUP_STEP: Duration = Duration::from_millis(100);

/// A running desk.
pub(super) struct Desk {
    pub instance: String,
    pub socket: String,
}

/// 1 to 24 of a-z, 0-9 and -, starting with a letter or digit.
fn name_ok(name: &str) -> Result<()> {
    let first = name
        .bytes()
        .next()
        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    let rest = name
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if first && rest && name.len() <= 24 {
        return Ok(());
    }
    die(format!(
        "a desk name is 1 to 24 of a-z, 0-9 and -, starting with a letter or digit: {name}"
    ))
}

/// A file's text without its trailing newlines, as `$(<file)` reads it.
fn read(path: &Path) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    Some(text.trim_end_matches('\n').to_owned())
}

/// Remove a desk's record. Its name was checked, so it stays in the folder.
fn forget(dir: &Path) {
    let _gone = fs::remove_dir_all(dir);
}

/// Whether the user's Hyprland lists INSTANCE among its instances.
fn alive(host: &dyn Host, instance: &str) -> Result<bool> {
    Ok(hypr_list(host, None, "instances")?
        .iter()
        .any(|item| item.get("instance").and_then(Value::as_str) == Some(instance)))
}

/// The desk called NAME, or why there is none. A desk whose Hyprland has
/// gone is forgotten.
pub(super) fn load(host: &dyn Host, ctx: &Context, name: &str) -> Result<Desk> {
    name_ok(name)?;
    let dir = ctx.desks.join(name);
    let (Some(instance), Some(socket)) = (read(&dir.join("instance")), read(&dir.join("socket")))
    else {
        return die(format!("no desk {name} (agent-ws desks lists them)"));
    };
    if !alive(host, &instance)? {
        forget(&dir);
        return die(format!("desk {name} has shut down"));
    }
    Ok(Desk { instance, socket })
}

/// Start the shell command LINE on desk NAME.
pub(super) fn spawn(host: &dyn Host, ctx: &Context, name: &str, line: &str) -> Result<()> {
    let desk = load(host, ctx, name)?;
    let lua = format!("hl.dsp.exec_cmd({})", quote::lua(line));
    if hyprctl(host, Some(&desk.instance), &["dispatch", &lua])?.code != 0 {
        return die(format!("desk {name} refused to start it"));
    }
    Ok(())
}

/// The instance whose Hyprland is a child of process STARTER, if it is up.
fn instance_of(host: &dyn Host, starter: &str) -> Option<String> {
    let instances = hypr_list(host, None, "instances").ok()?;
    instances.iter().find_map(|item| {
        let pid = shown(item.get("pid"));
        let mut call = Call::new("ps", &["-o", "ppid=", "-p", &pid]);
        call.quiet = true;
        let parent = host.run(&call).ok()?.text();
        (parent.trim() == starter).then(|| shown(item.get("instance")))
    })
}

/// The first free number for a desk that was given no name.
fn free_name(ctx: &Context) -> Result<String> {
    (1..=MAX_DESKS)
        .map(|n| n.to_string())
        .find(|name| !ctx.desks.join(name).exists())
        .ok_or_else(|| Error::Die("99 desks already".to_owned()))
}

/// Ask the user's Hyprland to start the desk's Hyprland on its workspace.
fn launch(host: &dyn Host, ctx: &Context, name: &str, dir: &Path) -> Result<()> {
    let file = |leaf: &str| quote::word(&dir.join(leaf).to_string_lossy());
    let start = format!(
        "echo $$ > {}; exec start-hyprland -- -c {} > {} 2>&1",
        file("starter"),
        quote::word(&ctx.desk_config.to_string_lossy()),
        file("log")
    );
    let command = format!(
        "env -u HYPRLAND_INSTANCE_SIGNATURE sh -c {}",
        quote::word(&start)
    );
    let lua = format!(
        "hl.exec_cmd({}, {{ workspace = \"name:{DESK_PREFIX}{name} silent\" }})",
        quote::lua(&command)
    );
    if hyprctl(host, None, &["eval", &lua])?.code != 0 {
        forget(dir);
        return die("Hyprland refused to start the desk");
    }
    Ok(())
}

/// Wait for the desk's Hyprland to come up and return its instance.
fn wait_instance(host: &dyn Host, dir: &Path) -> Option<String> {
    for _ in 0..STARTUP_TRIES {
        host.sleep(STARTUP_STEP);
        let Some(starter) = read(&dir.join("starter")) else {
            continue;
        };
        if let Some(instance) = instance_of(host, &starter) {
            return Some(instance);
        }
    }
    None
}

/// Whether the desk's own output is up and focused.
fn screen_up(host: &dyn Host, instance: &str) -> bool {
    let mut call = hyprctl_call(Some(instance), &["monitors", "-j"]);
    call.quiet = true;
    let Ok(ran) = host.run(&call) else {
        return false;
    };
    let Ok(Value::Array(monitors)) = serde_json::from_slice::<Value>(&ran.stdout) else {
        return false;
    };
    ran.code == 0
        && monitors.iter().take(MAX_ITEMS).any(|monitor| {
            monitor.get("name").and_then(Value::as_str) == Some(DESK_OUTPUT)
                && truthy(monitor.get("focused"))
        })
}

/// Record a desk that came up.
fn record(host: &dyn Host, dir: &Path, instance: &str) -> Result<()> {
    let socket = hypr_list(host, None, "instances")?
        .iter()
        .find(|item| item.get("instance").and_then(Value::as_str) == Some(instance))
        .map_or_else(|| "null".to_owned(), |item| shown(item.get("wl_socket")));
    for (leaf, text) in [("instance", instance), ("socket", socket.as_str())] {
        fs::write(dir.join(leaf), format!("{text}\n"))
            .map_err(|error| Error::Die(format!("could not write the desk's {leaf}: {error}")))?;
    }
    Ok(())
}

/// Make a desk and print its name.
pub(super) fn new(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    need_hyprland(host, ctx)?;
    if !host.has("start-hyprland") {
        return die("start-hyprland is not installed");
    }
    if !ctx.desk_config.is_file() {
        let config = ctx.desk_config.display();
        return die(format!("no desk config at {config} (run install.sh)"));
    }
    let name = match args.first().filter(|name| !name.is_empty()) {
        Some(name) => name.clone(),
        None => free_name(ctx)?,
    };
    name_ok(&name)?;
    let dir = ctx.desks.join(&name);
    if dir.exists() {
        return die(format!("desk {name} already exists"));
    }
    fs::create_dir_all(&dir)
        .map_err(|error| Error::Die(format!("could not make {}: {error}", dir.display())))?;
    launch(host, ctx, &name, &dir)?;
    let Some(instance) = wait_instance(host, &dir) else {
        forget(&dir);
        return die("the desk did not start (see its log)");
    };
    record(host, &dir, &instance)?;
    for _ in 0..STARTUP_TRIES {
        if screen_up(host, &instance) {
            return Ok(Report::out(format!("{name}\n")));
        }
        host.sleep(STARTUP_STEP);
    }
    die(format!(
        "desk {name} started, but its screen did not come up"
    ))
}

#[derive(Serialize)]
struct Row {
    name: String,
    windows: usize,
    wayland_display: String,
}

/// The names of the desk folders, in order.
fn folders(desks: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(desks) else {
        return Vec::new();
    };
    let mut names = entries
        .take(MAX_ITEMS)
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .collect::<Vec<_>>();
    names.sort();
    names
}

/// The desks there are. Records of desks that shut down are removed.
fn rows(host: &dyn Host, desks: &Path) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    for name in folders(desks) {
        let dir = desks.join(&name);
        let Some(instance) = read(&dir.join("instance")) else {
            continue;
        };
        if !alive(host, &instance)? {
            forget(&dir);
            continue;
        }
        let windows = hypr_list(host, Some(&instance), "clients")?.len();
        let wayland_display = read(&dir.join("socket")).unwrap_or_default();
        rows.push(Row {
            name,
            windows,
            wayland_display,
        });
    }
    Ok(rows)
}

pub(super) fn list(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    need_hyprland(host, ctx)?;
    let rows = rows(host, &ctx.desks)?;
    if args.first().is_some_and(|arg| arg == "--json") {
        return pretty(&rows).map(Report::out);
    }
    if rows.is_empty() {
        return Ok(Report::out("no desks (agent-ws new makes one)\n"));
    }
    let mut out = format!("{:<24} {:>7}  {}\n", "DESK", "WINDOWS", "WAYLAND_DISPLAY");
    for row in &rows {
        let (name, windows, socket) = (&row.name, row.windows, &row.wayland_display);
        let _written = writeln!(out, "{name:<24} {windows:>7}  {socket}");
    }
    Ok(Report::out(out))
}

#[derive(Serialize)]
struct Window {
    address: Value,
    class: Value,
    title: Value,
    pid: Value,
    at: Value,
    size: Value,
    workspace: Value,
}

fn window(client: &Value) -> Window {
    let field = |name: &str| client.get(name).cloned().unwrap_or(Value::Null);
    Window {
        address: field("address"),
        class: field("class"),
        title: field("title"),
        pid: field("pid"),
        at: field("at"),
        size: field("size"),
        workspace: client
            .get("workspace")
            .and_then(|space| space.get("name"))
            .cloned()
            .unwrap_or(Value::Null),
    }
}

fn line(w: &Window) -> String {
    let (class, title) = (shown(Some(&w.class)), shown(Some(&w.title)));
    let (x, y) = (shown(w.at.get(0)), shown(w.at.get(1)));
    let (width, height) = (shown(w.size.get(0)), shown(w.size.get(1)));
    format!("{class}\t{title}\tat {x},{y} size {width}x{height}\n")
}

/// The windows on a desk.
pub(super) fn windows(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    let Some(name) = args.first() else {
        return die("windows needs a desk");
    };
    let desk = load(host, ctx, name)?;
    let windows = hypr_list(host, Some(&desk.instance), "clients")?
        .iter()
        .map(window)
        .collect::<Vec<_>>();
    if args.get(1).is_some_and(|arg| arg == "--json") {
        return pretty(&windows).map(Report::out);
    }
    if windows.is_empty() {
        return Ok(Report::out("no windows on this desk\n"));
    }
    Ok(Report::out(windows.iter().map(line).collect::<String>()))
}

/// Shut a desk down and forget it.
pub(super) fn close(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    let Some(name) = args.first() else {
        return die("close needs a desk");
    };
    let desk = load(host, ctx, name)?;
    let _ended = hyprctl(host, Some(&desk.instance), &["dispatch", "hl.dsp.exit()"]);
    forget(&ctx.desks.join(name));
    Ok(Report::default())
}
