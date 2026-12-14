//! Input and screenshots: the pointer, keys and text on a desk, a desk's
//! screen, and the user's own screen (they are told each time).

use super::{
    Call, Context, DESK_OUTPUT, Error, Host, Ran, Report, Result, desks, desks::Desk, die,
    hypr_list, hyprctl, need_hyprland, shown, truthy,
};
use std::fs;

/// Run a Wayland client on the desk; its status is the command's.
fn client(host: &dyn Host, desk: &Desk, program: &str, args: &[&str]) -> Result<Report> {
    let mut call = Call::new(program, args);
    call.env
        .push(("WAYLAND_DISPLAY".to_owned(), desk.socket.clone()));
    let ran = host
        .run(&call)
        .map_err(|error| Error::Die(format!("{program} did not run: {error}")))?
        .status()?;
    Ok(Report::out(ran.text()))
}

/// A whole number of at most five digits, maybe negative.
fn need_int(text: &str) -> Result<()> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if (1..=5).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(());
    }
    die(format!("not a whole number: {text}"))
}

/// Move the desk's pointer to X, Y.
fn pointer(host: &dyn Host, desk: &Desk, x: &str, y: &str) -> Result<()> {
    need_int(x)?;
    need_int(y)?;
    let lua = format!("hl.dsp.cursor.move({{ x = {x}, y = {y} }})");
    hyprctl(host, Some(&desk.instance), &["dispatch", &lua])?.status()?;
    Ok(())
}

/// An argument, or its default when it is missing or empty.
fn or<'a>(value: Option<&'a String>, default: &'a str) -> &'a str {
    value
        .map(String::as_str)
        .filter(|v| !v.is_empty())
        .unwrap_or(default)
}

pub(super) fn mouse(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    let [name, action, rest @ ..] = args else {
        return die("mouse needs a desk and move, click or scroll");
    };
    if !host.has("wlrctl") {
        return die("wlrctl is not installed (omarchy pkg aur add wlrctl)");
    }
    let desk = desks::load(host, ctx, name)?;
    match action.as_str() {
        "move" => {
            let [x, y] = rest else {
                return die("mouse DESK move X Y");
            };
            pointer(host, &desk, x, y)?;
            Ok(Report::default())
        }
        "click" => {
            let button = or(rest.first(), "left");
            if !matches!(button, "left" | "right" | "middle") {
                return die("a button is left, right or middle");
            }
            if let [_, x, y, ..] = rest {
                pointer(host, &desk, x, y)?;
            }
            client(host, &desk, "wlrctl", &["pointer", "click", button])
        }
        "scroll" => {
            let Some(dy) = rest.first() else {
                return die("mouse DESK scroll DY [DX]");
            };
            let dx = or(rest.get(1), "0");
            need_int(dy)?;
            need_int(dx)?;
            client(host, &desk, "wlrctl", &["pointer", "scroll", dy, dx])
        }
        _ => die("mouse does move, click or scroll"),
    }
}

fn need_wtype(host: &dyn Host) -> Result<()> {
    if host.has("wtype") {
        return Ok(());
    }
    die("wtype is not installed (omarchy pkg add wtype)")
}

pub(super) fn type_text(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    let [name, text, ..] = args else {
        return die("type needs a desk and text");
    };
    need_wtype(host)?;
    let desk = desks::load(host, ctx, name)?;
    client(host, &desk, "wtype", &["--", text])
}

/// One key or chord, such as Return or ctrl+shift+t, as wtype arguments:
/// hold the modifiers, press the key, let the modifiers go.
pub(super) fn key_args(chord: &str) -> Result<Vec<String>> {
    let mut parts = chord.split('+').collect::<Vec<_>>();
    // Bash's read drops the empty field after a final +.
    if chord.ends_with('+') && parts.len() > 1 {
        parts.pop();
    }
    let Some((key, held)) = parts.split_last().filter(|(key, _)| !key.is_empty()) else {
        return die(format!("not a key: {chord}"));
    };
    let mut mods = Vec::with_capacity(held.len());
    for part in held {
        mods.push(match part.to_lowercase().as_str() {
            "ctrl" | "control" => "ctrl",
            "shift" => "shift",
            "alt" => "alt",
            "super" | "logo" | "win" => "logo",
            _ => return die(format!("not a modifier: {part}")),
        });
    }
    let mut args = Vec::with_capacity(mods.len().saturating_mul(4).saturating_add(2));
    args.extend(mods.iter().flat_map(|m| ["-M".to_owned(), (*m).to_owned()]));
    args.extend(["-k".to_owned(), (*key).to_owned()]);
    args.extend(mods.iter().flat_map(|m| ["-m".to_owned(), (*m).to_owned()]));
    Ok(args)
}

pub(super) fn key(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    let [name, chords @ ..] = args else {
        return die("key needs a desk and keys");
    };
    if chords.is_empty() {
        return die("key needs a desk and keys");
    }
    need_wtype(host)?;
    let desk = desks::load(host, ctx, name)?;
    let mut report = Report::default();
    for chord in chords {
        let keys = key_args(chord)?;
        let keys = keys.iter().map(String::as_str).collect::<Vec<_>>();
        report
            .out
            .push_str(&client(host, &desk, "wtype", &keys)?.out);
    }
    Ok(report)
}

/// A time stamp for a screenshot's name, from `date`.
fn stamp(host: &dyn Host) -> String {
    host.run(&Call::new("date", &["+%Y%m%d-%H%M%S-%N"]))
        .map(|ran| ran.text().trim_end_matches('\n').to_owned())
        .unwrap_or_default()
}

fn need_grim(host: &dyn Host) -> Result<()> {
    if host.has("grim") {
        return Ok(());
    }
    die("grim is not installed")
}

/// A screenshot of the desk's screen. Prints the file.
pub(super) fn shot(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    let Some(name) = args.first() else {
        return die("shot needs a desk");
    };
    need_grim(host)?;
    let desk = desks::load(host, ctx, name)?;
    let file = match args.get(1).filter(|file| !file.is_empty()) {
        Some(file) => file.clone(),
        None => format!(
            "{}/shot-{}.png",
            ctx.desks.join(name).display(),
            stamp(host)
        ),
    };
    let mut call = Call::new("timeout", &["10", "grim", "-o", DESK_OUTPUT, &file]);
    call.env
        .push(("WAYLAND_DISPLAY".to_owned(), desk.socket.clone()));
    match host.run(&call) {
        Ok(ran) if ran.code == 0 => Ok(Report::out(format!("{}{file}\n", ran.text()))),
        _ => die("the screenshot failed"),
    }
}

/// Tell the user an agent looked at their screen. A warning when it failed.
fn tell(host: &dyn Host, file: &str) -> String {
    let title = "An agent looked at your screen";
    let call = if host.has("omarchy-notification-send") {
        let args = [
            "--app-name",
            "agent-ws",
            "-g",
            "\u{f0100}",
            "--image",
            file,
            title,
            file,
        ];
        Call::new("omarchy-notification-send", &args)
    } else {
        let mut call = Call::new("notify-send", &["-a", "agent-ws", title, file]);
        call.quiet = true;
        call
    };
    match host.run(&call) {
        Ok(Ran { code: 0, .. }) => String::new(),
        _ => "agent-ws: could not tell the user about the screenshot\n".to_owned(),
    }
}

/// A screenshot of the user's own focused screen. Prints the file.
pub(super) fn look(host: &dyn Host, ctx: &Context, args: &[String]) -> Result<Report> {
    need_hyprland(host, ctx)?;
    need_grim(host)?;
    fs::create_dir_all(&ctx.looks)
        .map_err(|error| Error::Die(format!("could not make {}: {error}", ctx.looks.display())))?;
    let file = match args.first().filter(|file| !file.is_empty()) {
        Some(file) => file.clone(),
        None => format!("{}/look-{}.png", ctx.looks.display(), stamp(host)),
    };
    let output = hypr_list(host, None, "monitors")?
        .iter()
        .filter(|monitor| truthy(monitor.get("focused")))
        .map(|monitor| shown(monitor.get("name")))
        .collect::<Vec<_>>()
        .join("\n");
    let mut grim = Vec::with_capacity(3);
    if !output.is_empty() {
        grim.extend(["-o", output.as_str()]);
    }
    grim.push(file.as_str());
    let shot = match host.run(&Call::new("grim", &grim)) {
        Ok(ran) if ran.code == 0 => ran.text(),
        _ => return die("the screenshot failed"),
    };
    Ok(Report {
        out: format!("{shot}{file}\n"),
        err: tell(host, &file),
    })
}
