//! The workspace commands: help, run, term, grab, list, agents, show and
//! watch, and the quoting they share.

use super::{failed, fake, ok, report, session, standard, stops, words};
use crate::agent_workspace::{
    Context, Error, Outcome, USAGE, agents::age, input::key_args, quote, run, screen,
};
use anyhow::Result;
use std::cell::Cell;

/// `term --title 'My T' --hold -- ls -la "it's"`, as the Bash script sent it.
const TERM_HOLD: &str = r#"hyprctl [eval] [hl.exec_cmd("cd @CWD@ && exec xdg-terminal-exec --app-id=agent.term --title=My\\ T bash -c ls\\ -la\\ it\\\\\\'s\\;\\ printf\\ \\'\\\\n\\[%s\\ exited\\ %s\\;\\ press\\ Enter\\ to\\ close\\]\\'\\ \\\"\\$0\\\"\\ \\\"\\$\\?\\\"\\;\\ read\\ -r ls", { workspace = "name:agents silent" })]"#;

#[test]
fn help_and_unknown_commands() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    for args in [&[][..], &[""], &["help"], &["-h"], &["--help"]] {
        assert_eq!(report(&host, &ctx, args)?.out, USAGE);
    }
    let unknown = stops(&host, &ctx, &["nope"]);
    assert_eq!(
        unknown.as_deref(),
        Some("unknown command nope (try: agent-ws help)")
    );
    assert_eq!(host.calls(), Vec::<String>::new());
    Ok(())
}

#[test]
fn run_starts_a_program_silently() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    let done = report(&host, &ctx, &["run", "firefox", "--new-window", "a b"])?;
    assert_eq!(done.out, "");
    assert_eq!(
        host.calls(),
        [
            r#"hyprctl [eval] [hl.exec_cmd("firefox --new-window a\\ b", { workspace = "name:agents silent" })]"#
        ]
    );
    let refused = fake(|_call: &crate::agent_workspace::Call| failed(1));
    let message = stops(&refused, &ctx, &["run", "x"]);
    assert_eq!(message.as_deref(), Some("Hyprland refused to start it"));
    assert_eq!(
        stops(&host, &ctx, &["run"]).as_deref(),
        Some("run needs a command")
    );
    let desk = stops(&host, &ctx, &["run", "--desk"]);
    assert_eq!(desk.as_deref(), Some("--desk needs a desk"));
    Ok(())
}

#[test]
fn commands_need_a_hyprland_session() -> Result<()> {
    let (_dir, ctx) = session()?;
    let away = Context {
        hyprland: false,
        ..ctx.clone()
    };
    let host = fake(standard);
    for args in [
        &["run", "x"][..],
        &["list"],
        &["grab", "x"],
        &["desks"],
        &["look"],
    ] {
        let message = stops(&host, &away, args);
        assert_eq!(
            message.as_deref(),
            Some("Hyprland is not running in this session")
        );
    }
    let mut bare = fake(standard);
    bare.missing = vec!["hyprctl"];
    assert_eq!(
        stops(&bare, &ctx, &["list"]).as_deref(),
        Some("hyprctl is not installed")
    );
    assert_eq!((host.calls(), bare.calls()), (Vec::new(), Vec::new()));
    Ok(())
}

#[test]
fn term_opens_a_terminal_like_the_script() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    report(&host, &ctx, &["term"])?;
    let args = [
        "term", "--title", "My T", "--hold", "--", "ls", "-la", "it's",
    ];
    report(&host, &ctx, &args)?;
    let plain = format!(
        r#"hyprctl [eval] [hl.exec_cmd("cd {} && exec xdg-terminal-exec --app-id=agent.term --title=agent ", {{ workspace = "name:agents silent" }})]"#,
        ctx.cwd
    );
    assert_eq!(host.calls(), [plain, TERM_HOLD.replace("@CWD@", &ctx.cwd)]);
    let missing = stops(&host, &ctx, &["term", "--cwd", "/nonexistent/folder"]);
    assert_eq!(missing.as_deref(), Some("no folder /nonexistent/folder"));
    let title = stops(&host, &ctx, &["term", "--title"]);
    assert_eq!(title.as_deref(), Some("--title needs a value"));
    Ok(())
}

#[test]
fn grab_moves_only_strays_of_the_class() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    let done = report(&host, &ctx, &["grab", "steam_app_.*"])?;
    assert_eq!(
        done.out,
        "moved 1 window(s) of steam_app_.* to the agents workspace\n"
    );
    assert_eq!(
        host.calls(),
        [
            "hyprctl [clients] [-j]",
            r#"hyprctl [dispatch] [hl.dsp.window.move({ workspace = "name:agents", follow = false, window = "address:0xa" })]"#,
        ]
    );
    // The window already on the agents' workspace is not a stray.
    let gone = stops(&host, &ctx, &["grab", "--wait", "0", "Alacritty"]);
    assert_eq!(
        gone.as_deref(),
        Some("no window of Alacritty came in 0 seconds")
    );
    assert_eq!(host.sleeps.get(), 0);
    Ok(())
}

#[test]
fn grab_waits_half_seconds_and_checks_its_arguments() -> Result<()> {
    let (_dir, ctx) = session()?;
    let looks = Cell::new(0_u32);
    let host = fake(|call: &crate::agent_workspace::Call| {
        looks.set(looks.get().saturating_add(1));
        if looks.get() < 3 {
            ok("[]")
        } else {
            standard(call)
        }
    });
    let done = report(&host, &ctx, &["grab", "--wait", "5", "firefox"])?;
    assert_eq!(
        done.out,
        "moved 1 window(s) of firefox to the agents workspace\n"
    );
    assert_eq!(host.sleeps.get(), 2);
    let empty = fake(|_call: &crate::agent_workspace::Call| ok("[]"));
    let gave_up = stops(&empty, &ctx, &["grab", "--wait", "1", "x"]);
    assert_eq!(gave_up.as_deref(), Some("no window of x came in 1 seconds"));
    assert_eq!((empty.calls().len(), empty.sleeps.get()), (3, 2));
    for args in [
        &["grab", "--wait", "x", "y"][..],
        &["grab", "--wait"],
        &["grab", "--wait", "+5", "y"],
    ] {
        assert_eq!(
            stops(&host, &ctx, args).as_deref(),
            Some("--wait needs whole seconds")
        );
    }
    let too_long = stops(&host, &ctx, &["grab", "--wait", "99999999", "y"]);
    assert_eq!(too_long.as_deref(), Some("--wait needs whole seconds"));
    let none = stops(&host, &ctx, &["grab"]);
    assert_eq!(none.as_deref(), Some("grab needs one class (a regex)"));
    assert_eq!(
        stops(&host, &ctx, &["grab", "("]).as_deref(),
        Some("not a regex: (")
    );
    Ok(())
}

#[test]
fn list_shows_the_workspace_windows() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    assert_eq!(
        report(&host, &ctx, &["list"])?.out,
        "Alacritty\tagent shell\n"
    );
    let json = report(&host, &ctx, &["list", "--json"])?.out;
    let expected = "[\n  {\n    \"address\": \"0xb\",\n    \"class\": \"Alacritty\",\n    \"title\": \"agent shell\",\n    \"pid\": 12\n  }\n]\n";
    assert_eq!(json, expected);
    let empty = fake(|_call: &crate::agent_workspace::Call| ok("[]"));
    let none = report(&empty, &ctx, &["list"])?.out;
    assert_eq!(none, "no windows on the agents workspace\n");
    assert_eq!(report(&empty, &ctx, &["list", "--json"])?.out, "[]\n");
    let broken = fake(|_call: &crate::agent_workspace::Call| failed(2));
    assert_eq!(run(&broken, &ctx, &words(&["list"])), Err(Error::Status(2)));
    Ok(())
}

#[test]
fn agents_lists_sessions_but_not_helpers() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    let table = report(&host, &ctx, &["agents"])?.out;
    let expected = "\
AGENT              PID  RUNNING  STARTED BY  FOLDER
claude             100       0m  terminal    ~/code
codex              101    2h01m  T3 Code     /home/meadow
grok               104    1d01h  BooCode     ?
";
    assert_eq!(table, expected);
    let json: serde_json::Value =
        serde_json::from_str(&report(&host, &ctx, &["agents", "--json"])?.out)?;
    let first = serde_json::json!({"tool":"claude","pid":100,"seconds":59,"folder":"~/code","started_by":"terminal"});
    assert_eq!(json.get(0), Some(&first));
    assert_eq!(json.as_array().map(Vec::len), Some(3));
    let none = fake(|_call: &crate::agent_workspace::Call| ok(""));
    let quiet = report(&none, &ctx, &["agents"])?.out;
    assert_eq!(quiet, "no coding agents are running\n");
    Ok(())
}

#[test]
fn ages_read_like_the_script() {
    let cases = [
        (0, "0m"),
        (59, "0m"),
        (3599, "59m"),
        (3600, "1h00m"),
        (86_399, "23h59m"),
        (86_400, "1d00h"),
        (90_061, "1d01h"),
    ];
    for (seconds, shown) in cases {
        assert_eq!(age(seconds), shown);
    }
}

#[test]
fn show_and_watch() -> Result<()> {
    let (_dir, ctx) = session()?;
    let host = fake(standard);
    report(&host, &ctx, &["show"])?;
    report(&host, &ctx, &["show", "alpha"])?;
    assert_eq!(
        host.calls(),
        [
            r#"hyprctl [dispatch] [hl.dsp.focus({ workspace = "name:agents" })]"#,
            "hyprctl [instances] [-j]",
            r#"hyprctl [dispatch] [hl.dsp.focus({ workspace = "name:agents-alpha" })]"#,
        ]
    );
    let broken = fake(|_call: &crate::agent_workspace::Call| failed(2));
    assert_eq!(run(&broken, &ctx, &words(&["show"])), Err(Error::Status(2)));
    assert_eq!(run(&host, &ctx, &words(&["watch"])), Ok(Outcome::Watch));
    let window = run(&host, &ctx, &words(&["watch-window"]))?;
    let expected = [
        "xdg-terminal-exec",
        "--app-id=agent.watch",
        "--title=Agents",
        "agent-ws",
        "watch",
    ];
    assert_eq!(window, Outcome::Exec(words(&expected)));
    Ok(())
}

#[test]
fn a_watch_frame_without_hyprland() -> Result<()> {
    let (_dir, ctx) = session()?;
    let away = Context {
        hyprland: false,
        ..ctx
    };
    let host = fake(|call: &crate::agent_workspace::Call| {
        if call.program == "date" {
            ok("10:11:12\n")
        } else {
            ok("")
        }
    });
    let frame = screen(&host, &away)?;
    let expected = "\x1b[H\x1b[2J\x1b[1mCoding agents running\x1b[0m   (10:11:12)\n\nno coding agents are running\n\n\x1b[1mWindows on this workspace\x1b[0m\n\n\nAgents open windows here with agent-ws run / agent-ws term. q quits.\n";
    assert_eq!(frame, expected);
    Ok(())
}

#[test]
fn quoting_matches_bash() {
    let cases = [
        ("abc", "abc"),
        ("a b", "a\\ b"),
        ("", "''"),
        ("~x", "\\~x"),
        ("a~b", "a~b"),
        ("a:~b", "a:\\~b"),
        ("x=~", "x=\\~"),
        ("#a", "\\#a"),
        ("a#b", "a#b"),
        ("it's", "it\\'s"),
        ("a,b", "a\\,b"),
        ("$HOME", "\\$HOME"),
        ("é", "é"),
        ("a\tb", "$'a\\tb'"),
        ("a\nb", "$'a\\nb'"),
        ("a\u{1}b", "$'a\\001b'"),
        ("\u{7f}", "$'\\177'"),
        ("it's\t", "$'it\\'s\\t'"),
        ("\x1b", "$'\\E'"),
        ("%^@+-_./", "%\\^@+-_./"),
        (
            "{}[]|&;<>()*?!`\"\\",
            "\\{\\}\\[\\]\\|\\&\\;\\<\\>\\(\\)\\*\\?\\!\\`\\\"\\\\",
        ),
    ];
    for (text, quoted) in cases {
        assert_eq!(quote::word(text), quoted, "quoting {text:?}");
    }
    assert_eq!(quote::words(&["a b", "c"]), "a\\ b c");
    assert_eq!(quote::lua("say \"hi\"\\\n"), "\"say \\\"hi\\\"\\\\\\n\"");
}

#[test]
fn chords_split_like_bash_read() -> Result<()> {
    assert_eq!(key_args("Return")?, words(&["-k", "Return"]));
    assert_eq!(key_args("a+")?, words(&["-k", "a"]));
    let chord = key_args("Ctrl+SHIFT+t")?;
    let held = [
        "-M", "ctrl", "-M", "shift", "-k", "t", "-m", "ctrl", "-m", "shift",
    ];
    assert_eq!(chord, words(&held));
    assert_eq!(
        key_args("win+q")?,
        words(&["-M", "logo", "-k", "q", "-m", "logo"])
    );
    for (chord, message) in [
        ("a++", "not a key: a++"),
        ("+", "not a key: +"),
        ("", "not a key: "),
        ("+a", "not a modifier: "),
        ("hyper+x", "not a modifier: hyper"),
    ] {
        assert_eq!(key_args(chord), Err(Error::Die(message.to_owned())));
    }
    Ok(())
}

#[test]
fn context_reads_the_session_like_the_script() {
    let bare = Context::new(|key| (key == "HOME").then(|| "/home/me".to_owned()), 1000);
    assert!(!bare.hyprland);
    assert_eq!(bare.desks.to_str(), Some("/run/user/1000/agent-ws/desks"));
    assert_eq!(bare.looks.to_str(), Some("/tmp/agent-ws/look"));
    let config = bare.desk_config.to_str();
    assert_eq!(
        config,
        Some("/home/me/.local/share/agent-workspace/desk.lua")
    );
    let set = Context::new(
        |key| match key {
            "XDG_RUNTIME_DIR" => Some("/run/x".to_owned()),
            "XDG_DATA_HOME" => Some("/data".to_owned()),
            "HYPRLAND_INSTANCE_SIGNATURE" => Some("sig".to_owned()),
            _ => None,
        },
        1000,
    );
    assert!(set.hyprland);
    assert_eq!(set.looks.to_str(), Some("/run/x/agent-ws/look"));
    assert_eq!(
        set.desk_config.to_str(),
        Some("/data/agent-workspace/desk.lua")
    );
}
