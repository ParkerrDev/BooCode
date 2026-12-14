//! `p3code tool workspace` end to end, with fake programs. The command runs
//! with a cleared environment whose search path holds only the fakes and
//! whose Hyprland signature and runtime folder are made up, so it can never
//! reach the real `hyprctl` or the user's Hyprland session.

use anyhow::{Context, Result};
use omarchycode::agent_workspace::USAGE;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

/// Each fake logs its name and arguments, one call a line.
const LOG: &str = r#"{ printf '%s' "${0##*/}"; for a in "$@"; do printf ' [%s]' "$a"; done; printf '\n'; } >> "$LOG""#;

const HYPRCTL: &str = r#"case "$*" in
  "clients -j") printf '%s\n' '[{"address":"0xb","class":"Alacritty","title":"agent shell","pid":12,"workspace":{"name":"agents"}}]' ;;
  "instances -j") printf '%s\n' '[{"instance":"inst-1","pid":700,"wl_socket":"wayland-7"}]' ;;
esac"#;

fn fake(dir: &Path, name: &str, body: &str) -> Result<()> {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{LOG}\n{body}\n"))?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

/// A temporary session: fakes in `bin`, a runtime folder with desk alpha.
fn session() -> Result<TempDir> {
    let dir = tempdir()?;
    let bin = dir.path().join("bin");
    fs::create_dir(&bin)?;
    fake(&bin, "hyprctl", HYPRCTL)?;
    fake(&bin, "wlrctl", "exit 3")?;
    fake(&bin, "xdg-terminal-exec", "")?;
    let alpha = dir.path().join("rt/agent-ws/desks/alpha");
    fs::create_dir_all(&alpha)?;
    fs::write(alpha.join("instance"), "inst-1\n")?;
    fs::write(alpha.join("socket"), "wayland-7\n")?;
    fs::create_dir(dir.path().join("home"))?;
    Ok(dir)
}

fn workspace(dir: &Path, hyprland: bool, args: &[&str]) -> Result<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_omarchycode"));
    command
        .args(["tool", "workspace"])
        .args(args)
        .env_clear()
        .env("PATH", dir.join("bin"))
        .env("LOG", dir.join("log"))
        .env("HOME", dir.join("home"))
        .env("XDG_RUNTIME_DIR", dir.join("rt"))
        .current_dir(dir);
    if hyprland {
        command.env("HYPRLAND_INSTANCE_SIGNATURE", "fake-p3-test");
    }
    command.output().context("run the CLI")
}

fn log(dir: &Path) -> String {
    fs::read_to_string(dir.join("log")).unwrap_or_default()
}

#[test]
fn help_list_and_run_through_the_cli() -> Result<()> {
    let dir = session()?;
    let help = workspace(dir.path(), true, &["help"])?;
    assert_eq!(
        (help.status.code(), help.stdout),
        (Some(0), USAGE.as_bytes().to_vec())
    );
    let list = workspace(dir.path(), true, &["list"])?;
    assert_eq!(String::from_utf8(list.stdout)?, "Alacritty\tagent shell\n");
    let run = workspace(dir.path(), true, &["run", "foot", "a b"])?;
    assert_eq!(run.status.code(), Some(0));
    let expected = "hyprctl [clients] [-j]\nhyprctl [eval] [hl.exec_cmd(\"foot a\\\\ b\", { workspace = \"name:agents silent\" })]\n";
    assert_eq!(log(dir.path()), expected);
    Ok(())
}

#[test]
fn errors_and_statuses_match_the_script() -> Result<()> {
    let dir = session()?;
    let unknown = workspace(dir.path(), true, &["nope"])?;
    assert_eq!(unknown.status.code(), Some(1));
    let message = "agent-ws: unknown command nope (try: agent-ws help)\n";
    assert_eq!(String::from_utf8(unknown.stderr)?, message);
    let away = workspace(dir.path(), false, &["list"])?;
    assert_eq!(away.status.code(), Some(1));
    let message = "agent-ws: Hyprland is not running in this session\n";
    assert_eq!(String::from_utf8(away.stderr)?, message);
    assert_eq!(log(dir.path()), "");
    // A failed program's status is the command's.
    let click = workspace(dir.path(), true, &["mouse", "alpha", "click"])?;
    assert_eq!(click.status.code(), Some(3));
    let calls = "hyprctl [instances] [-j]\nwlrctl [pointer] [click] [left]\n";
    assert_eq!(log(dir.path()), calls);
    Ok(())
}

#[test]
fn watch_window_starts_the_cli_again() -> Result<()> {
    let dir = session()?;
    let window = workspace(dir.path(), true, &["watch-window"])?;
    assert_eq!(window.status.code(), Some(0));
    let exe = env!("CARGO_BIN_EXE_omarchycode");
    let expected = format!(
        "xdg-terminal-exec [--app-id=agent.watch] [--title=Agents] [{exe}] [tool] [workspace] [watch]\n"
    );
    assert_eq!(log(dir.path()), expected);
    Ok(())
}
