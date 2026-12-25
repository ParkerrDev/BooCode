use anyhow::{Context, Result, ensure};
use omarchycode::{
    Store,
    setup::{self, After, Choice, Step},
};
use std::{
    env,
    io::{self, Write},
    path::PathBuf,
};

fn home() -> Result<PathBuf> {
    env::var_os("HOME").map(PathBuf::from).context("Set HOME")
}

pub fn setup(args: &[String]) -> Result<()> {
    let moving = args == ["--move"];
    ensure!(moving || args.is_empty(), "Use setup [--move]");
    let choice = Choice {
        threads: true,
        after: if moving { After::Move } else { After::Both },
        ..Choice::default()
    };
    let done = Store::open()?.set_up(&home()?, &choice, &|step, n| {
        if n > 0 {
            return;
        }
        let line = match step {
            Step::Accounts => "Accounts",
            Step::Tools => "MCP servers and skills",
            Step::Close => "Closing T3 Code",
            Step::Threads => "Threads from T3 Code",
            Step::Chats => "Other conversations",
            Step::Space => "Emptying T3 Code",
        };
        let _shown = writeln!(io::stderr(), "{line}");
    })?;
    let mut out = io::stdout();
    writeln!(out, "{} threads, {} agents", done.threads, done.accounts)?;
    if let Some(bytes) = done.freed {
        writeln!(out, "Freed {} MB", bytes / 1_000_000)?;
    }
    if done.waiting {
        writeln!(out, "Close T3 Code, then run: boocode setup --move")?;
    }
    Ok(())
}

pub fn restore(args: &[String]) -> Result<()> {
    let moment = match args {
        [] => None,
        [date] => Some(
            date.parse()
                .context("Use restore [DATE], as in 20261224172930")?,
        ),
        _ => anyhow::bail!("Use restore [DATE]"),
    };
    setup::undo(moment)?;
    writeln!(io::stdout(), "Your setup from before the reset is back")?;
    Ok(())
}

pub fn reset(args: &[String]) -> Result<()> {
    ensure!(
        args == ["--yes"],
        "This puts BooCode back to a first start. Your threads go to backups. Use reset --yes"
    );
    let kept = setup::reset()?;
    let mut out = io::stdout();
    writeln!(out, "Ready for a first start")?;
    if let Some(folder) = kept {
        writeln!(
            out,
            "The old setup is in {}\nBring it back with: boocode restore",
            folder.display()
        )?;
    }
    Ok(())
}
