//! The `agent-browser` program: a thin frontend over the library.

use std::io::{self, BufReader, Write};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use agent_browser::audit::Audit;
use agent_browser::install::{self, Layout};
use agent_browser::mcp::Server;
use agent_browser::{client, host, paths, status};

const USAGE: &str = "agent-browser: Brave and Omarchy web apps

  agent-browser mcp                       the MCP server, on stdin and stdout
  agent-browser install [--extension DIR] [--program PATH]
                                        the extension, host manifest and brave-flags.conf entry
  agent-browser uninstall                 take all of that back
  agent-browser status                    what is installed and connected (also: doctor)
  agent-browser call CMD [JSON] [--browser NAME]
                                        send one command to the extension, print the answer
  agent-browser host                      the native messaging host (the browser runs this)
  agent-browser version";

fn out(text: &str) -> Result<()> {
    let mut o = io::stdout().lock();
    o.write_all(text.as_bytes())?;
    o.write_all(b"\n")?;
    Ok(())
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i.saturating_add(1)))
        .cloned()
}

fn layout() -> Result<Layout> {
    Ok(Layout { home: paths::home()? })
}

fn do_install(args: &[String]) -> Result<()> {
    let exe = match flag(args, "--program") {
        Some(p) => PathBuf::from(p),
        None => std::env::current_exe().context("finding this program")?,
    };
    let src = match flag(args, "--extension") {
        Some(d) => PathBuf::from(d),
        None => exe
            .parent()
            .map(|d| d.join("../share/agent-browser/extension-build"))
            .context("no folder")?,
    };
    for line in install::install(&layout()?, &exe, &src)? {
        out(&line)?;
    }
    Ok(())
}

fn do_status() -> Result<()> {
    for c in status::report(&layout()?) {
        out(&format!(
            "{} {:<22} {}",
            if c.ok { "ok  " } else { "MISS" },
            c.what,
            c.detail
        ))?;
    }
    Ok(())
}

fn do_call(args: &[String]) -> Result<()> {
    let cmd = args.first().context("call needs a command")?;
    let params: Value = match args.get(1).filter(|a| !a.starts_with("--")) {
        Some(j) => serde_json::from_str(j).context("the parameters are not JSON")?,
        None => Value::Object(serde_json::Map::new()),
    };
    let server = Server {
        socket_dir: paths::socket_dir(),
        audit: Audit::new(paths::state_dir()?.join("audit.log")),
    };
    let target = server
        .choose(flag(args, "--browser").as_deref())
        .map_err(anyhow::Error::msg)?;
    let reply = client::call(&target.socket, cmd, &params, Duration::from_secs(120))?;
    out(&serde_json::to_string_pretty(&reply)?)
}

fn mcp() -> Result<()> {
    let server = Server {
        socket_dir: paths::socket_dir(),
        audit: Audit::new(paths::state_dir()?.join("audit.log")),
    };
    server.serve(BufReader::new(io::stdin().lock()), io::stdout().lock())?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first().map_or("", String::as_str);
    let rest = args.get(1..).unwrap_or(&[]);
    // The browser runs the host with the extension's origin as its argument.
    if first.starts_with("chrome-extension://") || first == "host" {
        return host::run(io::stdin(), io::stdout()).context("agent-browser host");
    }
    match first {
        "mcp" => mcp(),
        "install" => do_install(rest),
        "uninstall" => install::uninstall(&layout()?)?.iter().try_for_each(|l| out(l)),
        "status" | "doctor" => do_status(),
        "call" => do_call(rest),
        "version" | "--version" => out(env!("CARGO_PKG_VERSION")),
        "" | "help" | "--help" | "-h" => out(USAGE),
        other => bail!("unknown command {other}\n\n{USAGE}"),
    }
}
