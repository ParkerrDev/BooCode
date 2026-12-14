//! Desks and what agents do on them: make, list, show windows, close, the
//! pointer and keys, and screenshots of a desk and of the user's screen.

use super::{STAMP, failed, fake, ok, report, session, standard, stops, words};
use crate::agent_workspace::{Call, Error, Ran, run};
use anyhow::Result;
use std::{fs, path::Path};

/// `new beta` as the Bash script asked Hyprland to start it.
const NEW_BETA: &str = r#"hyprctl [eval] [hl.exec_cmd("env -u HYPRLAND_INSTANCE_SIGNATURE sh -c echo\\ \\$\\$\\ \\>\\ @RT@/agent-ws/desks/beta/starter\\;\\ exec\\ start-hyprland\\ --\\ -c\\ @CFG@\\ \\>\\ @RT@/agent-ws/desks/beta/log\\ 2\\>\\&1", { workspace = "name:agents-beta silent" })]"#;

/// Answers like `standard`, and plays the desk's Hyprland writing its
/// starter's pid when the user's Hyprland is asked to start it.
fn starting(desks: &Path) -> impl Fn(&Call) -> Ran + '_ {
    move |call| {
        let lua = call.args.get(1).map_or("", String::as_str);
        if call.args.first().is_some_and(|arg| arg == "eval") && lua.contains("start-hyprland") {
            let name = lua
                .split("name:agents-")
                .nth(1)
                .and_then(|rest| rest.split(' ').next())
                .unwrap_or_default();
            let _written = fs::write(desks.join(name).join("starter"), "4242\n");
        }
        standard(call)
    }
}

#[test]
fn new_starts_a_desk_and_records_it() -> Result<()> {
    let (dir, ctx) = session()?;
    let host = fake(starting(&ctx.desks));
    assert_eq!(report(&host, &ctx, &["new", "beta"])?.out, "beta\n");
    let root = dir.path().display().to_string();
    let config = ctx.desk_config.display().to_string();
    let expected = NEW_BETA.replace("@RT@", &root).replace("@CFG@", &config);
    let calls = host.calls();
    assert_eq!(calls.first(), Some(&expected));
    assert_eq!(
        calls.get(1..),
        Some(
            &[
                "hyprctl [instances] [-j]",
                "ps [-o] [ppid=] [-p] [1]",
                "ps [-o] [ppid=] [-p] [700]",
                "hyprctl [instances] [-j]",
                "hyprctl [-i] [inst-1] [monitors] [-j]",
            ]
            .map(str::to_owned)[..]
        )
    );
    let beta = ctx.desks.join("beta");
    assert_eq!(fs::read_to_string(beta.join("instance"))?, "inst-1\n");
    assert_eq!(fs::read_to_string(beta.join("socket"))?, "wayland-7\n");
    assert_eq!(host.sleeps.get(), 1);
    // Unnamed desks take the first free number.
    assert_eq!(report(&host, &ctx, &["new"])?.out, "1\n");
    assert_eq!(report(&host, &ctx, &["new", ""])?.out, "2\n");
    Ok(())
}

#[test]
fn new_refuses_and_cleans_up() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    let exists = stops(&host, &ctx, &["new", "alpha"]);
    assert_eq!(exists.as_deref(), Some("desk alpha already exists"));
    let bad = stops(&host, &ctx, &["new", "Bad"]);
    let rule = "a desk name is 1 to 24 of a-z, 0-9 and -, starting with a letter or digit: Bad";
    assert_eq!(bad.as_deref(), Some(rule));
    let long = "a".repeat(25);
    assert!(stops(&host, &ctx, &["new", &long]).is_some());
    // The starter never appears: the record goes after ten seconds of tries.
    let silent = stops(&host, &ctx, &["new", "quiet"]);
    assert_eq!(
        silent.as_deref(),
        Some("the desk did not start (see its log)")
    );
    assert_eq!(host.sleeps.get(), 100);
    assert!(!ctx.desks.join("quiet").exists());
    let refused = fake(|call: &Call| {
        if call.args.first().is_some_and(|a| a == "eval") {
            failed(1)
        } else {
            standard(call)
        }
    });
    let message = stops(&refused, &ctx, &["new", "nope"]);
    assert_eq!(
        message.as_deref(),
        Some("Hyprland refused to start the desk")
    );
    assert!(!ctx.desks.join("nope").exists());
    let mut bare = fake(standard);
    bare.missing = vec!["start-hyprland"];
    let missing = stops(&bare, &ctx, &["new"]);
    assert_eq!(missing.as_deref(), Some("start-hyprland is not installed"));
    fs::remove_file(&ctx.desk_config)?;
    let config = stops(&host, &ctx, &["new"]);
    let expected = format!(
        "no desk config at {} (run install.sh)",
        ctx.desk_config.display()
    );
    assert_eq!(config, Some(expected));
    Ok(())
}

#[test]
fn a_desk_whose_screen_never_comes_up() -> Result<()> {
    let (_dir, ctx) = session()?;
    let starter = starting(&ctx.desks);
    let host = fake(|call: &Call| {
        if call.args.iter().any(|arg| arg == "monitors") {
            ok("[]")
        } else {
            starter(call)
        }
    });
    let message = stops(&host, &ctx, &["new", "dark"]);
    let expected = "desk dark started, but its screen did not come up";
    assert_eq!(message.as_deref(), Some(expected));
    Ok(())
}

#[test]
fn desks_lists_running_desks_and_forgets_the_rest() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    let table = report(&host, &ctx, &["desks"])?.out;
    let expected = "DESK                     WINDOWS  WAYLAND_DISPLAY\nalpha                          1  wayland-7\n";
    assert_eq!(table, expected);
    assert!(!ctx.desks.join("gone").exists());
    let json = report(&host, &ctx, &["desks", "--json"])?.out;
    let expected = "[\n  {\n    \"name\": \"alpha\",\n    \"windows\": 1,\n    \"wayland_display\": \"wayland-7\"\n  }\n]\n";
    assert_eq!(json, expected);
    fs::remove_dir_all(ctx.desks.join("alpha"))?;
    let none = report(&host, &ctx, &["desks"])?.out;
    assert_eq!(none, "no desks (agent-ws new makes one)\n");
    assert_eq!(report(&host, &ctx, &["desks", "--json"])?.out, "[]\n");
    Ok(())
}

#[test]
fn a_failing_hyprctl_keeps_desk_records() -> Result<()> {
    let (_dir, ctx) = session()?;
    let broken = fake(|_call: &Call| failed(2));
    assert_eq!(
        run(&broken, &ctx, &words(&["desks"])),
        Err(Error::Status(2))
    );
    assert_eq!(
        run(&broken, &ctx, &words(&["show", "alpha"])),
        Err(Error::Status(2))
    );
    assert!(ctx.desks.join("alpha").is_dir() && ctx.desks.join("gone").is_dir());
    Ok(())
}

#[test]
fn windows_on_a_desk_and_closing_it() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    let text = report(&host, &ctx, &["windows", "alpha"])?.out;
    assert_eq!(text, "foot\tshell\tat 10,20 size 800x600\n");
    let json: serde_json::Value =
        serde_json::from_str(&report(&host, &ctx, &["windows", "alpha", "--json"])?.out)?;
    let first = serde_json::json!({"address":"0xd","class":"foot","title":"shell","pid":31,"at":[10,20],"size":[800,600],"workspace":"1"});
    assert_eq!(json, serde_json::json!([first]));
    assert_eq!(
        stops(&host, &ctx, &["windows"]).as_deref(),
        Some("windows needs a desk")
    );
    let unknown = stops(&host, &ctx, &["windows", "zeta"]);
    assert_eq!(
        unknown.as_deref(),
        Some("no desk zeta (agent-ws desks lists them)")
    );
    let gone = stops(&host, &ctx, &["windows", "gone"]);
    assert_eq!(gone.as_deref(), Some("desk gone has shut down"));
    assert!(!ctx.desks.join("gone").exists());
    let before = host.calls().len();
    report(&host, &ctx, &["close", "alpha"])?;
    let closing = host.calls().get(before..).map(<[String]>::to_vec);
    let expected = [
        "hyprctl [instances] [-j]",
        "hyprctl [-i] [inst-1] [dispatch] [hl.dsp.exit()]",
    ];
    assert_eq!(closing, Some(words(&expected)));
    assert!(!ctx.desks.join("alpha").exists());
    Ok(())
}

#[test]
fn run_and_type_on_a_desk() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    report(
        &host,
        &ctx,
        &["run", "--desk", "alpha", "echo", "it's $HOME"],
    )?;
    report(&host, &ctx, &["type", "alpha", "hi there"])?;
    let expected = [
        "hyprctl [instances] [-j]",
        r#"hyprctl [-i] [inst-1] [dispatch] [hl.dsp.exec_cmd("echo it\\'s\\ \\$HOME")]"#,
        "hyprctl [instances] [-j]",
        "WAYLAND_DISPLAY=wayland-7 wtype [--] [hi there]",
    ];
    assert_eq!(host.calls(), words(&expected));
    let refused = fake(|call: &Call| {
        if call.args.contains(&"dispatch".to_owned()) {
            failed(1)
        } else {
            standard(call)
        }
    });
    let message = stops(&refused, &ctx, &["run", "--desk", "alpha", "x"]);
    assert_eq!(message.as_deref(), Some("desk alpha refused to start it"));
    let short = stops(&host, &ctx, &["type", "alpha"]);
    assert_eq!(short.as_deref(), Some("type needs a desk and text"));
    Ok(())
}

#[test]
fn the_pointer_on_a_desk() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    report(&host, &ctx, &["mouse", "alpha", "move", "10", "-20"])?;
    report(&host, &ctx, &["mouse", "alpha", "click", "right", "5", "6"])?;
    report(&host, &ctx, &["mouse", "alpha", "click"])?;
    report(&host, &ctx, &["mouse", "alpha", "scroll", "3"])?;
    let moves = |x: &str, y: &str| {
        format!("hyprctl [-i] [inst-1] [dispatch] [hl.dsp.cursor.move({{ x = {x}, y = {y} }})]")
    };
    let load = "hyprctl [instances] [-j]".to_owned();
    let click =
        |button: &str| format!("WAYLAND_DISPLAY=wayland-7 wlrctl [pointer] [click] [{button}]");
    let expected = [
        load.clone(),
        moves("10", "-20"),
        load.clone(),
        moves("5", "6"),
        click("right"),
        load.clone(),
        click("left"),
        load,
        "WAYLAND_DISPLAY=wayland-7 wlrctl [pointer] [scroll] [3] [0]".to_owned(),
    ];
    assert_eq!(host.calls(), expected);
    Ok(())
}

#[test]
fn the_pointer_checks_its_arguments() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    for (args, message) in [
        (
            &["mouse", "alpha"][..],
            "mouse needs a desk and move, click or scroll",
        ),
        (&["mouse", "alpha", "move", "1"], "mouse DESK move X Y"),
        (
            &["mouse", "alpha", "click", "up"],
            "a button is left, right or middle",
        ),
        (
            &["mouse", "alpha", "move", "x", "1"],
            "not a whole number: x",
        ),
        (
            &["mouse", "alpha", "move", "123456", "1"],
            "not a whole number: 123456",
        ),
        (&["mouse", "alpha", "scroll"], "mouse DESK scroll DY [DX]"),
        (
            &["mouse", "alpha", "jump"],
            "mouse does move, click or scroll",
        ),
    ] {
        assert_eq!(stops(&host, &ctx, args).as_deref(), Some(message));
    }
    let mut bare = fake(standard);
    bare.missing = vec!["wlrctl", "wtype"];
    let mouse = stops(&bare, &ctx, &["mouse", "alpha", "move", "1", "2"]);
    assert_eq!(
        mouse.as_deref(),
        Some("wlrctl is not installed (omarchy pkg aur add wlrctl)")
    );
    let keys = stops(&bare, &ctx, &["key", "alpha", "a"]);
    assert_eq!(
        keys.as_deref(),
        Some("wtype is not installed (omarchy pkg add wtype)")
    );
    assert_eq!(bare.calls(), Vec::<String>::new());
    Ok(())
}

#[test]
fn keys_and_a_failing_client() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    report(&host, &ctx, &["key", "alpha", "Return", "ctrl+shift+t"])?;
    let expected = [
        "hyprctl [instances] [-j]",
        "WAYLAND_DISPLAY=wayland-7 wtype [-k] [Return]",
        "WAYLAND_DISPLAY=wayland-7 wtype [-M] [ctrl] [-M] [shift] [-k] [t] [-m] [ctrl] [-m] [shift]",
    ];
    assert_eq!(host.calls(), words(&expected));
    assert_eq!(
        stops(&host, &ctx, &["key", "alpha"]).as_deref(),
        Some("key needs a desk and keys")
    );
    // A client's status is the command's, and later chords are not sent.
    let broken = fake(|call: &Call| {
        if call.program == "wtype" {
            failed(3)
        } else {
            standard(call)
        }
    });
    assert_eq!(
        run(&broken, &ctx, &words(&["key", "alpha", "a", "b"])),
        Err(Error::Status(3))
    );
    assert_eq!(broken.calls().len(), 2);
    Ok(())
}

#[test]
fn screenshots_of_a_desk() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    let shot = report(&host, &ctx, &["shot", "alpha"])?.out;
    let file = format!("{}/shot-{STAMP}.png", ctx.desks.join("alpha").display());
    assert_eq!(shot, format!("{file}\n"));
    let grim = format!("WAYLAND_DISPLAY=wayland-7 timeout [10] [grim] [-o] [AGENT] [{file}]");
    assert_eq!(host.calls().last(), Some(&grim));
    assert_eq!(
        report(&host, &ctx, &["shot", "alpha", "/x.png"])?.out,
        "/x.png\n"
    );
    let broken = fake(|call: &Call| {
        if call.program == "timeout" {
            failed(1)
        } else {
            standard(call)
        }
    });
    let failed_shot = stops(&broken, &ctx, &["shot", "alpha"]);
    assert_eq!(failed_shot.as_deref(), Some("the screenshot failed"));
    assert_eq!(
        stops(&host, &ctx, &["shot"]).as_deref(),
        Some("shot needs a desk")
    );
    Ok(())
}

#[test]
fn look_tells_the_user_each_time() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    let seen = report(&host, &ctx, &["look"])?;
    let file = format!("{}/look-{STAMP}.png", ctx.looks.display());
    assert_eq!((seen.out, seen.err), (format!("{file}\n"), String::new()));
    let calls = host.calls();
    assert_eq!(calls.get(2), Some(&format!("grim [-o] [eDP-1] [{file}]")));
    let told = format!(
        "omarchy-notification-send [--app-name] [agent-ws] [-g] [\u{f0100}] [--image] [{file}] [An agent looked at your screen] [{file}]"
    );
    assert_eq!(calls.get(3), Some(&told));
    let mut plain = fake(|call: &Call| {
        if call.program == "notify-send" {
            failed(1)
        } else {
            standard(call)
        }
    });
    plain.missing = vec!["omarchy-notification-send"];
    let warned = report(&plain, &ctx, &["look", "/x.png"])?;
    assert_eq!(warned.out, "/x.png\n");
    assert_eq!(
        warned.err,
        "agent-ws: could not tell the user about the screenshot\n"
    );
    let last = plain.calls().last().cloned();
    let notify = "notify-send [-a] [agent-ws] [An agent looked at your screen] [/x.png]";
    assert_eq!(last.as_deref(), Some(notify));
    Ok(())
}
