//! keep: the command line over the keep library, and the only code that
//! writes to standard output or standard error.
#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the program's edge, where output belongs"
)]

use anyhow::{anyhow, bail, Context as _};
use keep::fill::AgentBrowser;
use keep::hooks::{self, Hook};
use keep::item::{self, Item};
use keep::person::Desktop;
use keep::store::{Keyring as _, SecretTool};
use keep::tools::Deps;
use keep::{app, audit, cli, export, import, mcp, request, settings};
use std::io::{BufRead as _, Read as _, Write as _};
use std::process::ExitCode;

const USAGE: &str = "keep: saved secrets that agents use without seeing

  keep ls                        what is saved
  keep add NAME [flags]          save a value you type (hidden)
  keep edit NAME [flags]         change what a secret allows
  keep rm NAME                   delete one
  keep log [N]                   the last uses
  keep import-file PATH [flags]  bring in a 1Password, Bitwarden or CSV export
  keep export PATH [NAME...]     write what is saved to a new file, sealed with
                                 a password, or readable by anyone with --csv
  keep settings [NAME VALUE]     what keep does by itself, and agents may do
  keep mcp                       the MCP server, for agents
  keep hook pre-tool-use|post-tool-use|user-prompt-submit

flags: --label TEXT --note TEXT --username NAME --domains a.com,b.com
       --programs gh,git --env VAR --uses run,type,fill --ask --trusted
       --hours N (temporary, 0 keeps it for good)
import-file flags: --taken skip|rename|replace --trusted --twofa";

fn main() -> ExitCode {
    let _gaps = boocode_sudo::harden::harden_process();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match dispatch(&args) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("keep: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn dispatch(args: &[String]) -> anyhow::Result<u8> {
    let (verb, rest) = args
        .split_first()
        .map_or(("help", &[][..]), |(v, r)| (v.as_str(), r));
    match verb {
        "mcp" => serve().map(|()| 0),
        "hook" => hook(rest),
        "app" => app_request().map(|()| 0),
        "answer" => answer(rest).map(|()| 0),
        "ls" | "list" => list().map(|()| 0),
        "add" => add(rest).map(|()| 0),
        "edit" => edit(rest).map(|()| 0),
        "rm" | "forget" => remove(rest).map(|()| 0),
        "import-file" => import_file(rest).map(|()| 0),
        "export" => export_file(rest).map(|()| 0),
        "settings" => set(rest).map(|()| 0),
        "log" => {
            log(rest);
            Ok(0)
        }
        "version" | "--version" => {
            println!("keep {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            Ok(0)
        }
        other => bail!("no command {other:?}\n\n{USAGE}"),
    }
}

fn serve() -> anyhow::Result<()> {
    let browser = AgentBrowser::default();
    let deps = Deps {
        keyring: &SecretTool,
        person: &Desktop,
        browser: &browser,
    };
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = mcp::answer_line(&deps, &line) {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}

fn hook(rest: &[String]) -> anyhow::Result<u8> {
    let name = rest.first().map_or("", String::as_str);
    let which = Hook::named(name).ok_or_else(|| anyhow!("no hook {name:?}"))?;
    let mut raw = String::new();
    std::io::stdin().take(16 << 20).read_to_string(&mut raw)?;
    let agent = if rest.iter().any(|word| word == "--codex") {
        hooks::Agent::Codex
    } else {
        hooks::Agent::Claude
    };
    let verdict = hooks::run(which, &raw, &SecretTool, agent);
    if let Some(json) = verdict.stdout {
        println!("{json}");
    }
    if let Some(message) = verdict.stderr {
        eprintln!("{message}");
    }
    Ok(if verdict.block { 2 } else { 0 })
}

/// One request from the desktop app, on standard input.
fn app_request() -> anyhow::Result<()> {
    let mut raw = zeroize::Zeroizing::new(String::new());
    std::io::stdin().take(64 << 20).read_to_string(&mut raw)?;
    let parent = nix::unistd::getppid();
    let person =
        std::fs::read_link(format!("/proc/{parent}/exe")).is_ok_and(|exe| app::is_app(&exe));
    let reply = match app::answer(&SecretTool, &raw, person) {
        Ok(answer) => serde_json::json!({ "ok": answer }),
        Err(error) => serde_json::json!({ "error": error.to_string() }),
    };
    println!("{reply}");
    Ok(())
}

fn require_person(what: &str) -> anyhow::Result<()> {
    if boocode_sudo::person::at_a_terminal() {
        Ok(())
    } else {
        bail!("{what} is the person's to do, at a terminal")
    }
}

/// Read a value with echo off, from the terminal and never from stdin.
fn read_value(prompt: &str) -> anyhow::Result<boocode_sudo::secret::Secret> {
    let typed = boocode_sudo::person::read_password(prompt)?;
    let mut bytes = typed.to_vec();
    keep::store::check_value(&bytes)?;
    Ok(boocode_sudo::secret::Secret::new(&mut bytes)?)
}

/// Read the password of a file, with echo off.
fn read_file_password(prompt: &str) -> anyhow::Result<zeroize::Zeroizing<String>> {
    let typed = boocode_sudo::person::read_password(prompt)?;
    let text = std::str::from_utf8(&typed).context("that is not text")?;
    Ok(zeroize::Zeroizing::new(text.to_string()))
}

fn yes(question: &str) -> anyhow::Result<bool> {
    yes_or(question, false)
}

/// As [`yes`], where only pressing Enter is `otherwise`.
fn yes_or(question: &str, otherwise: bool) -> anyhow::Result<bool> {
    print!("{question} {} ", if otherwise { "[Y/n]" } else { "[y/N]" });
    std::io::stdout().flush()?;
    let mut line = String::new();
    let read = std::io::stdin().lock().read_line(&mut line)?;
    Ok(match line.trim() {
        "y" | "Y" | "yes" => true,
        // The end of input is nobody pressing anything.
        "" => otherwise && read > 0,
        _ => false,
    })
}

/// The window a clicked notification opens.
fn answer(rest: &[String]) -> anyhow::Result<()> {
    require_person("answering a request")?;
    let id = rest.first().context("which request?")?;
    let pending = request::read(id)?;
    println!(
        "An agent asks you to save a secret.\n\n  {}\n",
        pending.reason
    );
    for line in cli::describe(&pending.item) {
        println!("{line}");
    }
    println!("\nPaste or type it below; nothing is shown. Leave it empty to cancel.");
    let value = match read_value("value: ") {
        Ok(v) => v,
        Err(e) => {
            request::cancel(id)?;
            bail!("cancelled ({e})");
        }
    };
    let free = !settings::current().ask_each_use;
    let trusted = yes_or("Let agents use it without asking you each time?", free)?;
    let choice = request::Choice {
        trusted,
        life: request::Life::AsAsked,
    };
    request::fulfil(&SecretTool, id, &value, &choice)?;
    println!("Saved as {}. You can close this window.", pending.item.name);
    std::thread::sleep(std::time::Duration::from_secs(2));
    Ok(())
}

fn list() -> anyhow::Result<()> {
    let items = SecretTool.list()?;
    if items.is_empty() {
        println!("nothing saved yet: keep add NAME, or let an agent ask with keep_ask");
    }
    for item in items {
        for line in cli::describe(&item) {
            println!("{line}");
        }
        println!();
    }
    Ok(())
}

fn add(rest: &[String]) -> anyhow::Result<()> {
    require_person("saving a secret")?;
    let (name, flags) = rest.split_first().context("keep add NAME [flags]")?;
    item::check_name(name)?;
    if SecretTool.load(name)?.is_some()
        && !yes(&format!("{name} is saved already. Replace its value?"))?
    {
        return Ok(());
    }
    let mut new = Item::new(name, name);
    new.confirm = settings::current().ask_each_use;
    cli::apply(&mut new, flags)?;
    new.created = audit::now();
    let value = read_value(&format!("value for {name}: "))?;
    SecretTool.save(&new, &value)?;
    println!("saved {name}");
    Ok(())
}

fn edit(rest: &[String]) -> anyhow::Result<()> {
    require_person("changing what a secret allows")?;
    let (name, flags) = rest.split_first().context("keep edit NAME [flags]")?;
    let (mut changed, value) = SecretTool
        .load(name)?
        .with_context(|| format!("nothing is saved as {name}"))?;
    cli::apply(&mut changed, flags)?;
    SecretTool.save(&changed, &value)?;
    for line in cli::describe(&changed) {
        println!("{line}");
    }
    Ok(())
}

fn remove(rest: &[String]) -> anyhow::Result<()> {
    require_person("deleting a secret")?;
    let name = rest.first().context("keep rm NAME")?;
    if SecretTool.load(name)?.is_none() {
        bail!("nothing is saved as {name}");
    }
    if yes(&format!("Delete {name} for good?"))? {
        SecretTool.forget(name)?;
        println!("deleted {name}");
    }
    Ok(())
}

/// Open an export, asking for its password when it has one.
fn open_file(path: &std::path::Path) -> anyhow::Result<import::Contents> {
    let mut opened = import::open(path, None)?;
    for _ in 0..3 {
        match opened {
            import::Opened::Read(contents) => return Ok(contents),
            import::Opened::Locked { wrong } => {
                if wrong {
                    println!("That is not its password.");
                }
                let password = read_file_password("the file's password: ")?;
                opened = import::open(path, Some(&password))?;
            }
        }
    }
    match opened {
        import::Opened::Read(contents) => Ok(contents),
        import::Opened::Locked { .. } => bail!("that is not the file's password"),
    }
}

fn import_file(rest: &[String]) -> anyhow::Result<()> {
    require_person("importing secrets")?;
    let (path, flags) = rest
        .split_first()
        .context("keep import-file PATH [flags]")?;
    let job = cli::import_job(flags)?;
    let contents = open_file(&std::path::absolute(path)?)?;
    let states = import::check(&SecretTool, &contents)?;
    for line in cli::found(&contents, &states) {
        println!("{line}");
    }
    if contents.entries.is_empty() || !yes("Save these?")? {
        return Ok(());
    }
    let done = import::apply(&SecretTool, contents, &job)?;
    for line in cli::imported(&done) {
        println!("{line}");
    }
    println!("Delete {path} now: whoever can read it has all of these.");
    Ok(())
}

fn export_file(rest: &[String]) -> anyhow::Result<()> {
    require_person("exporting secrets")?;
    let (path, rest) = rest
        .split_first()
        .context("keep export PATH [--csv] [NAME...]")?;
    let path = std::path::absolute(path)?;
    export::check_path(&path)?;
    let (flags, names): (Vec<_>, Vec<_>) =
        rest.iter().cloned().partition(|word| word.starts_with('-'));
    if let Some(other) = flags.iter().find(|flag| *flag != "--csv") {
        bail!("unknown flag {other}");
    }
    let mut password = None;
    if flags.is_empty() {
        let first = read_file_password("a password for the file: ")?;
        if *read_file_password("the same again: ")? != *first {
            bail!("those were not the same");
        }
        password = Some(first);
    } else if !yes("Anyone who can read a CSV has every password in it. Write one?")? {
        return Ok(());
    }
    let kind = if flags.is_empty() { "encrypted" } else { "csv" };
    let format = export::Format::named(kind, password.as_ref().map(|p| p.as_str()))?;
    let some = (!names.is_empty()).then_some(names.as_slice());
    let written = export::export(&SecretTool, &path, &format, some)?;
    println!("wrote {written} to {}", path.display());
    Ok(())
}

fn set(rest: &[String]) -> anyhow::Result<()> {
    require_person("changing what agents may do")?;
    let now = match rest {
        [] => settings::current(),
        [name, value] => settings::change(&cli::setting(name, value))?,
        _ => bail!("keep settings [NAME VALUE]"),
    };
    for line in cli::settings(&now) {
        println!("{line}");
    }
    Ok(())
}

fn log(rest: &[String]) {
    let limit = rest.first().and_then(|n| n.parse().ok()).unwrap_or(30);
    for entry in audit::tail(limit) {
        println!("{entry}");
    }
}
