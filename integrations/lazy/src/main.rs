//! The thin binary over the lazy start of MCP servers.

use std::io::Write;
use std::process::ExitCode;

use anyhow::Context;
use mcp_lazy::{Cli, Log, USAGE};

fn stderr_line(line: &str) {
    writeln!(std::io::stderr().lock(), "{line}").ok();
}

fn stdout_line(line: &str) -> anyhow::Result<()> {
    writeln!(std::io::stdout().lock(), "{line}").context("writing to stdout")
}

fn real_main() -> anyhow::Result<()> {
    let cli = mcp_lazy::parse(std::env::args_os().skip(1), &|key| std::env::var_os(key))?;
    let config = match cli {
        Cli::Help => return stdout_line(USAGE),
        Cli::Version => return stdout_line(concat!("mcp-lazy ", env!("CARGO_PKG_VERSION"))),
        Cli::Run(config) => config,
    };
    let log = Log::new(config.verbose, Box::new(stderr_line));
    let name = config.name.clone();
    mcp_lazy::run(config, std::io::stdin(), std::io::stdout().lock(), log)
        .with_context(|| format!("server '{name}'"))
}

fn main() -> ExitCode {
    match real_main() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            stderr_line(&format!("boocode lazy: {e:#}"));
            ExitCode::from(2)
        }
    }
}
