mod implement;
use super::{Store, sibling};
use anyhow::{Context, Result, bail};
use std::{
    io::{self, Write},
    os::unix::process::CommandExt,
    process::Command,
};

pub fn run(store: &Store, args: &[String]) -> Result<()> {
    match args {
        [op] if op == "check" => writeln!(
            io::stdout(),
            "{}",
            serde_json::to_string(&store.poll_upstream()?)?
        )?,
        [op, rest @ ..] if op == "list" && rest.len() <= 1 => {
            let before = rest.first().map(|n| n.parse()).transpose()?;
            writeln!(
                io::stdout(),
                "{}",
                serde_json::to_string_pretty(&store.upstream(before)?)?
            )?;
        }
        [op, repo, sha] if op == "include" => {
            writeln!(io::stdout(), "{}", store.include_upstream(repo, sha)?)?;
        }
        [op] if op == "open" => {
            return Err(Command::new(sibling("omarchycode-desktop")?)
                .env("PBRAINCODE_UPSTREAM", "1")
                .exec())
            .context("Could not open upstream reviews");
        }
        [op] if op == "watch" => watch(store)?,
        _ => bail!("Use upstream check, include REPO SHA, list [BEFORE], open or watch"),
    }
    Ok(())
}

fn watch(store: &Store) -> Result<()> {
    let runner = store.clone();
    let (stop, stopped) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        for _ in 0..u32::MAX {
            let result = runner.run_port(|job| {
                implement::execute(runner.directory(), job).map_err(|e| e.to_string())
            });
            if let Ok(Some(id)) = result {
                notify(&format!(
                    "Port {id} finished. Check upstream reviews for the result."
                ));
            }
            if let Err(omarchycode::Error::Incompatible) = result {
                let _sent = stop.send(());
                return;
            }
            if let Err(e) = result {
                let _logged = writeln!(io::stderr(), "Port check failed. {e}");
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
    for _ in 0..u32::MAX {
        match store.poll_upstream() {
            Ok(result) => {
                if !result.ready.is_empty() {
                    notify(&format!("{} upstream reviews ready", result.ready.len()));
                }
                for message in result.failed {
                    writeln!(io::stderr(), "{message}")?;
                }
            }
            Err(error @ omarchycode::Error::Incompatible) => return Err(error.into()),
            Err(error) => writeln!(io::stderr(), "Review check deferred. {error}")?,
        }
        match stopped.recv_timeout(std::time::Duration::from_secs(120)) {
            Ok(()) => return Err(omarchycode::Error::Incompatible.into()),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => (),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => bail!("Port worker stopped"),
        }
    }
    Ok(())
}

fn notify(message: &str) {
    if let Ok(app) = std::env::current_exe() {
        let _status = Command::new("omarchy-notification-send")
            .args(["--app-name", "BooCode", "BooCode", message, "--exec"])
            .arg(app)
            .args(["upstream", "open"])
            .status();
    }
}
