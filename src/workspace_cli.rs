//! `p3code tool workspace`: the agents' workspace. A thin frontend over
//! `omarchycode::agent_workspace`, which holds every rule. This reads the
//! session, prints what a command returns and exits with its status:
//! `agent-ws: MESSAGE` and 1 when it stops, or a failed program's status.

use super::tools;
use anyhow::{Context as _, Result};
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEvent, KeyModifiers},
    execute, terminal,
};
use omarchycode::agent_workspace::{self as ws, Context, Error, Outcome, Report, System};
use std::{
    env,
    io::{self, Write},
    os::unix::process::CommandExt,
    process::Command,
    thread,
    time::Duration,
};

/// How long `watch` shows a frame before it draws the next.
const FRAME: Duration = Duration::from_secs(2);
/// `watch` runs until q. It stops by itself after a week of frames.
const MAX_FRAMES: u32 = 302_400;

pub fn run(args: &[String]) -> Result<()> {
    let ctx = context()?;
    let host = System;
    match ws::run(&host, &ctx, args) {
        Ok(Outcome::Done(report)) => show(&report),
        Ok(Outcome::Watch) => {
            let result = watch(&host, &ctx);
            finish(result)
        }
        Ok(Outcome::Exec(line)) => {
            let (program, arguments) = line.split_first().context("Nothing to start")?;
            let error = Command::new(program).args(arguments).exec();
            finish(Err(Error::Die(format!(
                "could not start {program}: {error}"
            ))))
        }
        Err(error) => finish(Err(error)),
    }
}

/// The session: the environment, this user, the bundled desk configuration
/// and how to start this command again.
fn context() -> Result<Context> {
    let var = |key: &str| env::var(key).ok().filter(|value| !value.is_empty());
    let mut ctx = Context::new(var, rustix::process::getuid().as_raw());
    if var("PWD").is_none() {
        ctx.cwd = env::current_dir()?.to_string_lossy().into_owned();
    }
    let bundled = tools().ok().and_then(|run| {
        let config = run.parent()?.join("workspace/hypr/desk.lua").canonicalize();
        config.ok().filter(|config| config.is_file())
    });
    if let Some(config) = bundled {
        ctx.desk_config = config;
    }
    let exe = env::current_exe()?.to_string_lossy().into_owned();
    ctx.relaunch = vec![exe, "tool".to_owned(), "workspace".to_owned()];
    Ok(ctx)
}

fn show(report: &Report) -> Result<()> {
    io::stderr().write_all(report.err.as_bytes())?;
    let mut out = io::stdout().lock();
    out.write_all(report.out.as_bytes())?;
    out.flush()?;
    Ok(())
}

/// Exit as the script did when a command stops.
fn finish(result: ws::Result<()>) -> Result<()> {
    let code = match result {
        Ok(()) => return Ok(()),
        Err(Error::Die(message)) => {
            let _shown = writeln!(io::stderr(), "agent-ws: {message}");
            1
        }
        Err(Error::Status(code)) => code,
    };
    let _flushed = io::stdout().flush();
    std::process::exit(code)
}

/// A live view of the agents, the windows and the desks, until q.
fn watch(host: &System, ctx: &Context) -> ws::Result<()> {
    let mut out = io::stdout();
    let _hidden = execute!(out, cursor::Hide);
    let result = frames(host, ctx, &mut out);
    let _shown = execute!(out, cursor::Show);
    result
}

fn frames(host: &System, ctx: &Context, out: &mut io::Stdout) -> ws::Result<()> {
    for _ in 0..MAX_FRAMES {
        let screen = ws::screen(host, ctx)?;
        let drawn = out.write_all(screen.as_bytes()).and_then(|()| out.flush());
        if drawn.is_err() || quit(FRAME) {
            break;
        }
    }
    Ok(())
}

/// Wait up to WAIT for a key. True when it was q or Ctrl+C.
fn quit(wait: Duration) -> bool {
    if terminal::enable_raw_mode().is_err() {
        thread::sleep(wait);
        return false;
    }
    let pressed = match event::poll(wait).and_then(|ready| ready.then(event::read).transpose()) {
        Ok(Some(Event::Key(KeyEvent {
            code, modifiers, ..
        }))) => {
            code == KeyCode::Char('q')
                || (code == KeyCode::Char('c') && modifiers.contains(KeyModifiers::CONTROL))
        }
        _ => false,
    };
    let _restored = terminal::disable_raw_mode();
    pressed
}
