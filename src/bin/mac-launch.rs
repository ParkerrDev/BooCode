//! Finder launches with a minimal PATH that omits most provider CLIs.
use anyhow::{Context, Result};
use std::{env, os::unix::process::CommandExt, path::PathBuf, process::Command};

fn main() -> Result<()> {
    let directory = env::current_exe()?
        .canonicalize()?
        .parent()
        .context("Application directory is missing")?
        .to_owned();
    let home = PathBuf::from(env::var_os("HOME").context("Missing home directory")?);
    let mut paths = vec![
        directory.clone(),
        home.join(".local/bin"),
        home.join(".cargo/bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ];
    paths.extend(
        env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .filter(|p| p.is_absolute())
            .take(256),
    );
    Err(Command::new(directory.join("omarchycode-desktop"))
        .args(env::args_os().skip(1))
        .env("PATH", env::join_paths(paths)?)
        .exec()
        .into())
}
