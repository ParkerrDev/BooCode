//! Tests with a fake host: every program, `hyprctl` included, is answered
//! here, so nothing reaches a real Hyprland session. Expected command lines
//! were recorded from the Bash script with the same fakes.

use super::{Call, Context, Error, Host, Outcome, Ran, Report, run};
use anyhow::{Result, bail};
use std::{
    cell::{Cell, RefCell},
    fs, io,
    time::Duration,
};
use tempfile::{TempDir, tempdir};

const CLIENTS: &str = r#"[{"address":"0xa","class":"steam_app_1","title":"Game","pid":11,"workspace":{"name":"1"}},{"address":"0xb","class":"Alacritty","title":"agent shell","pid":12,"workspace":{"name":"agents"}},{"address":"0xc","class":"firefox","title":"Web","pid":13,"workspace":{"name":"2"}}]"#;
const INSTANCES: &str = r#"[{"instance":"main","pid":1,"wl_socket":"wayland-1"},{"instance":"inst-1","pid":700,"wl_socket":"wayland-7"}]"#;
const DESK_CLIENTS: &str = r#"[{"address":"0xd","class":"foot","title":"shell","pid":31,"at":[10,20],"size":[800,600],"workspace":{"id":1,"name":"1"}}]"#;
const MONITORS: &str = r#"[{"name":"DP-1","focused":false},{"name":"eDP-1","focused":true}]"#;
const STAMP: &str = "20261213-101010-123456789";
const PS: &str = "  100    10    59 claude claude --resume
  101    12  7300 codex codex app-server
  102    11     5 claude claude helper
  103    13 90000 grok grok --type=renderer
  104    13 90061 grok grok
  105     1    10 vim vim notes";

/// A host that records each call and answers it with RESPOND.
struct Fake<F: Fn(&Call) -> Ran> {
    calls: RefCell<Vec<String>>,
    respond: F,
    missing: Vec<&'static str>,
    sleeps: Cell<u32>,
}

fn fake<F: Fn(&Call) -> Ran>(respond: F) -> Fake<F> {
    Fake {
        calls: RefCell::new(Vec::new()),
        respond,
        missing: Vec::new(),
        sleeps: Cell::new(0),
    }
}

impl<F: Fn(&Call) -> Ran> Fake<F> {
    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

impl<F: Fn(&Call) -> Ran> Host for Fake<F> {
    fn run(&self, call: &Call) -> io::Result<Ran> {
        let env = call.env.iter().map(|(k, v)| format!("{k}={v} "));
        let args = call.args.iter().map(|arg| format!(" [{arg}]"));
        let line = format!(
            "{}{}{}",
            env.collect::<String>(),
            call.program,
            args.collect::<String>()
        );
        self.calls.borrow_mut().push(line);
        Ok((self.respond)(call))
    }

    fn has(&self, program: &str) -> bool {
        !self.missing.contains(&program)
    }

    fn sleep(&self, _time: Duration) {
        self.sleeps.set(self.sleeps.get().saturating_add(1));
    }

    fn comm(&self, pid: &str) -> Option<String> {
        let name = match pid {
            "10" => "bash",
            "11" => "claude",
            "12" => "t3code",
            "13" => "omarchycode",
            _ => return None,
        };
        Some(name.to_owned())
    }

    fn cwd(&self, pid: &str) -> Option<String> {
        match pid {
            "100" => Some("/home/me/code".to_owned()),
            "101" => Some("/home/meadow".to_owned()),
            _ => None,
        }
    }
}

fn ok(text: &str) -> Ran {
    Ran {
        code: 0,
        stdout: text.as_bytes().to_vec(),
    }
}

fn failed(code: i32) -> Ran {
    Ran {
        code,
        stdout: Vec::new(),
    }
}

/// The answers of a session with one desk, alpha, whose Hyprland is inst-1.
fn standard(call: &Call) -> Ran {
    let args = call.args.join(" ");
    match (call.program.as_str(), args.as_str()) {
        ("hyprctl", "clients -j") => ok(CLIENTS),
        ("hyprctl", "instances -j") => ok(INSTANCES),
        ("hyprctl", "-i inst-1 clients -j") => ok(DESK_CLIENTS),
        ("hyprctl", "-i inst-1 monitors -j") => ok(r#"[{"name":"AGENT","focused":true}]"#),
        ("hyprctl", "monitors -j") => ok(MONITORS),
        ("ps", "-o ppid= -p 700") => ok("   4242\n"),
        ("ps", _) => ok(PS),
        ("date", _) => ok(&format!("{STAMP}\n")),
        _ => ok(""),
    }
}

/// A session in a temporary runtime folder, with desks alpha (running) and
/// gone (shut down).
fn session() -> Result<(TempDir, Context)> {
    let dir = tempdir()?;
    let root = dir.path().display().to_string();
    let ctx = Context::new(
        |key| match key {
            "XDG_RUNTIME_DIR" | "PWD" => Some(root.clone()),
            "HYPRLAND_INSTANCE_SIGNATURE" => Some("fake".to_owned()),
            "HOME" => Some("/home/me".to_owned()),
            "AGENT_WS_DESK_CONFIG" => Some(format!("{root}/desk.lua")),
            _ => None,
        },
        1000,
    );
    for (name, instance, socket) in [
        ("alpha", "inst-1", "wayland-7"),
        ("gone", "inst-9", "wayland-9"),
    ] {
        let desk = ctx.desks.join(name);
        fs::create_dir_all(&desk)?;
        fs::write(desk.join("instance"), format!("{instance}\n"))?;
        fs::write(desk.join("socket"), format!("{socket}\n"))?;
    }
    fs::write(&ctx.desk_config, "-- desk\n")?;
    Ok((dir, ctx))
}

fn words(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

fn report(host: &dyn Host, ctx: &Context, args: &[&str]) -> Result<Report> {
    match run(host, ctx, &words(args))? {
        Outcome::Done(report) => Ok(report),
        other => bail!("expected a report, got {other:?}"),
    }
}

fn stops(host: &dyn Host, ctx: &Context, args: &[&str]) -> Option<String> {
    match run(host, ctx, &words(args)) {
        Err(Error::Die(message)) => Some(message),
        _ => None,
    }
}

mod commands;
mod desks;
