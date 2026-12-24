//! `boocode sudo`: the saved password that agents use without seeing it.
//!
//! This is the command line over the `boocode-sudo` library, which never
//! prints. `elevate`, the name it had as a program of its own, still works:
//! hooks and settings outside `BooCode` call it that.

use anyhow::{anyhow, bail};
use boocode_sudo::report::Say;
use boocode_sudo::{
    audit, claude, doctor, filter, harden, hooks, mcp, person, policy_cli, setup, transcript,
    usage, util,
};
use serde_json::{Value, json};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

/// The exit status a hook gives to stop what Claude Code was about to do.
const EXIT_BLOCK: u8 = 2;

/// The exit status `boocode sudo scrub` gives when it found the credential.
const EXIT_FOUND: u8 = 10;

/// Answer for `boocode sudo`, for `elevate`, and for the `sudo` that agents
/// find first. Any other command line is not for here.
pub fn asked() -> Option<ExitCode> {
    let mut args = std::env::args_os();
    let program = args.next()?;
    let called = std::path::Path::new(&program).file_name()? == "elevate";
    let first = if called { None } else { args.next() };
    let shim = first.as_deref().is_some_and(|name| name == "sudo-run");
    if !called && !shim && first.is_none_or(|name| name != "sudo") {
        return None;
    }
    // Before any credential is read: make this process undumpable and
    // unattachable.
    let gaps = harden::harden_process();
    let mut terminal = Terminal::default();
    let outcome = words(args).and_then(|args| {
        if shim {
            sudo(&args)
        } else {
            dispatch(&args, &gaps, &mut terminal)
        }
    });
    let status = match outcome {
        Ok(status) => status,
        Err(error) => {
            let name = if shim { "sudo" } else { "BooCode" };
            terminal.err_line(format!("{name}: {error}"));
            1
        }
    };
    Some(terminal.finish(status))
}

/// The command line, as text. An argument that is not text is turned away
/// rather than guessed at.
fn words(args: std::env::ArgsOs) -> anyhow::Result<Vec<String>> {
    args.map(|arg| {
        arg.into_string()
            .map_err(|_| anyhow!("an argument is not valid UTF-8"))
    })
    .collect()
}

/// `sudo`, typed by an agent. The command's own exit status is ours.
fn sudo(args: &[String]) -> anyhow::Result<u8> {
    let thread = std::env::var("OMARCHYCODE_THREAD")
        .ok()
        .and_then(|id| id.parse().ok());
    let store = omarchycode::Store::open()?;
    let root = omarchycode::access::Root::new(&store, thread);
    let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
    root.sudo(args, &mut out, &mut err)
        .map(exit_status)
        .map_err(|why| anyhow!(why))
}

/// Run the command the arguments name, and return its exit status.
fn dispatch(args: &[String], gaps: &[String], term: &mut Terminal) -> anyhow::Result<u8> {
    let (cmd, rest) = match args.split_first() {
        Some((c, r)) => (c.as_str(), r),
        None => ("help", &[][..]),
    };

    match cmd {
        "mcp" | "serve" => serve(term),
        "setup" | "init" => done(setup::run(rest, term)),
        "status" => done(setup::status(term)),
        "doctor" => done(doctor::run(gaps, term)),
        "revoke" | "panic" => {
            setup::revoke(rest, term);
            Ok(0)
        }
        "run" => run(rest, term),
        "scrub" => scrub(rest, term),
        "scrub-transcript" => done(transcript::cli(rest, term)),
        "hook" => hook(rest, term),
        "policy" => done(policy_cli::run(rest, person::at_a_terminal(), term)),
        "audit" => {
            audit::listing(rest, term);
            Ok(0)
        }
        "install-claude" => done(claude::install(term)),
        "uninstall-claude" => done(claude::uninstall(term)),
        "version" | "--version" | "-V" => {
            term.line(format!("boocode sudo {}", env!("CARGO_PKG_VERSION")));
            Ok(0)
        }
        "help" | "--help" | "-h" => {
            term.out(&usage::help());
            Ok(0)
        }
        other => bail!("unknown command {other:?}. Run `boocode sudo help` for the list."),
    }
}

/// The exit status of a command that either worked or said why not.
fn done<E>(result: Result<(), E>) -> anyhow::Result<u8>
where
    E: std::error::Error + Send + Sync + 'static,
{
    result?;
    Ok(0)
}

/// `boocode sudo mcp`: speak MCP on standard input and output. An agent's own
/// settings may start this one too. In a thread of ours it then goes as far
/// as that thread may, and asks where the thread asks.
fn serve(term: &mut Terminal) -> anyhow::Result<u8> {
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    let Some((thread, home)) = thread() else {
        mcp::serve(&mut input, &mut output, term)?;
        return Ok(0);
    };
    let store = match home {
        Some(home) => omarchycode::Store::at(&home)?,
        None => omarchycode::Store::open()?,
    };
    let root = omarchycode::access::Root::new(&store, Some(thread));
    mcp::serve_with(&mut input, &mut output, term, &|params| {
        let name = params.get("name").and_then(Value::as_str);
        let arguments = params.get("arguments").cloned().unwrap_or(json!({}));
        root.call(name.unwrap_or_default(), &arguments)
            .unwrap_or_else(
                |e| json!({"content": [{"type": "text", "text": e.to_string()}], "isError": true}),
            )
    })?;
    Ok(0)
}

/// The thread this process works for, and its workspace where that is known.
/// Some agents start their servers without the environment they were given
/// themselves, so the processes above this one are looked at too.
fn thread() -> Option<(i64, Option<PathBuf>)> {
    if let Some(id) = std::env::var_os("OMARCHYCODE_THREAD") {
        return Some((id.to_str()?.parse().ok()?, None));
    }
    let mut pid = std::os::unix::process::parent_id();
    // Bounded: nothing sits this deep, and process 1 has no parent.
    for _ in 0..32 {
        if pid <= 1 {
            return None;
        }
        let place = PathBuf::from(format!("/proc/{pid}"));
        let environment = std::fs::read(place.join("environ")).unwrap_or_default();
        if let Some(found) = named(&environment) {
            return Some(found);
        }
        let status = std::fs::read_to_string(place.join("status")).ok()?;
        pid = status
            .lines()
            .find_map(|line| line.strip_prefix("PPid:"))?
            .trim()
            .parse()
            .ok()?;
    }
    None
}

/// The thread and the workspace a process was given, from its environment.
fn named(environment: &[u8]) -> Option<(i64, Option<PathBuf>)> {
    let value = |name: &str| {
        environment
            .split(|byte| *byte == 0)
            .filter_map(|entry| std::str::from_utf8(entry).ok())
            .find_map(|entry| entry.strip_prefix(name)?.strip_prefix('='))
    };
    let thread = value("OMARCHYCODE_THREAD")?.parse().ok()?;
    Some((thread, value("PBRAINCODE_HOME").map(PathBuf::from)))
}

/// `boocode sudo run -- <command>`: the command's own exit status is ours.
fn run(args: &[String], term: &mut Terminal) -> anyhow::Result<u8> {
    let code = setup::run_command(args, person::at_a_terminal(), term)?;
    Ok(exit_status(code))
}

/// What the operating system makes of the status a program exits with: its low
/// eight bits.
fn exit_status(code: i32) -> u8 {
    u8::try_from(code & 0xff).unwrap_or(1)
}

/// `boocode sudo scrub`: standard input to standard output, without the credential.
fn scrub(args: &[String], term: &mut Terminal) -> anyhow::Result<u8> {
    let input = util::read_all(&mut std::io::stdin().lock())
        .map_err(|e| anyhow!("cannot read stdin: {e}"))?;
    let filtered = filter::run(args, input)?;
    term.write_stdout(&filtered.output);
    for note in &filtered.notes {
        term.err_line(note);
    }
    Ok(if filtered.found { EXIT_FOUND } else { 0 })
}

/// `boocode sudo hook <name>`: what Claude Code asks of a hook, answered.
fn hook(args: &[String], term: &mut Terminal) -> anyhow::Result<u8> {
    let hook = hooks::Hook::named(args)?;
    // What Claude Code sends, if it sends anything readable. `SessionStart`
    // sends nothing that is wanted and is not waited for.
    let payload = if hook.reads_payload() {
        util::read_all(&mut std::io::stdin().lock())
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
    } else {
        None
    };

    let verdict = hook.run(payload.as_deref())?;
    if let Some(json) = &verdict.stdout {
        term.line(json.to_string());
    }
    if let Some(message) = &verdict.stderr {
        term.err_line(message);
    }
    Ok(if verdict.block { EXIT_BLOCK } else { 0 })
}

/// Refuse what only a person may do, from anything that is not one.
pub fn person(what: &str) -> anyhow::Result<()> {
    if person::at_a_terminal() && std::env::var_os("OMARCHYCODE_THREAD").is_none() {
        return Ok(());
    }
    bail!("Only a person at a terminal can {what}")
}

/// The terminal: standard output and standard error, written as things are
/// said.
#[derive(Default)]
struct Terminal {
    /// The first write to standard output that did not go through, if any.
    /// Reported once, at the end, in place of the panic a `println!` would
    /// have made of it.
    failed: Option<std::io::Error>,
}

impl Terminal {
    /// Bytes for standard output, which need not be text.
    fn write_stdout(&mut self, bytes: &[u8]) {
        if self.failed.is_some() {
            return;
        }
        let mut stdout = std::io::stdout().lock();
        if let Err(e) = stdout.write_all(bytes).and_then(|()| stdout.flush()) {
            self.failed = Some(e);
        }
    }

    /// Leave with `status`, or with 1 and a word on it if standard output
    /// could not be written.
    fn finish(self, status: u8) -> ExitCode {
        match self.failed {
            None => ExitCode::from(status),
            Some(e) => {
                let mut stderr = std::io::stderr().lock();
                // Nowhere left to say it if this fails too.
                let _ = writeln!(stderr, "BooCode: cannot write to stdout: {e}");
                ExitCode::FAILURE
            }
        }
    }
}

impl Say for Terminal {
    fn out(&mut self, text: &str) {
        self.write_stdout(text.as_bytes());
    }

    fn err(&mut self, text: &str) {
        let mut stderr = std::io::stderr().lock();
        // A standard error that cannot be written has no one to tell.
        let _ = stderr
            .write_all(text.as_bytes())
            .and_then(|()| stderr.flush());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_is_read_from_the_environment_of_its_agent() {
        let agent = b"HOME=/h\0OMARCHYCODE_THREAD=12\0PBRAINCODE_HOME=/data\0";
        assert_eq!(named(agent), Some((12, Some("/data".into()))));
        assert_eq!(named(b"OMARCHYCODE_THREAD=3\0"), Some((3, None)));
        assert_eq!(named(b"OMARCHYCODE_THREADS=3\0HOME=/h\0"), None);
    }
}
