//! Linux user services that run the installed CLI.
//!
//! An installer replaces `~/.local/bin/omarchycode` atomically, so a watcher
//! that was already running keeps executing the deleted copy. Restart it only
//! when systemd runs the unit this installer wrote, with no drop-ins, as
//! exactly `tasto KIND watch`, and while both of its work locks are free.
//! The locks are released the moment the old process exits, so the new one
//! can take its first poll before `systemctl` returns.

use crate::{Error, Result, lock::Lock};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fd::OwnedFd,
    fs::{Mode, OFlags},
    process::{Pid, PidfdFlags, getuid, pidfd_open},
};
use std::{
    collections::HashMap,
    ffi::OsStr,
    fs::{self, File, TryLockError},
    io::Read,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    time::Duration,
};

/// One watcher service and the locks it holds while it works.
pub struct Watcher {
    pub kind: &'static str,
    pub locks: [&'static str; 2],
}

/// Both installed watchers. The unit is `pbraincode-KIND.service`.
pub const WATCHERS: [Watcher; 2] = [
    Watcher {
        kind: "upstream",
        locks: ["upstream.lock", "ports.lock"],
    },
    Watcher {
        kind: "alerts",
        locks: ["actions.lock", "reviews.lock"],
    },
];

/// What happened to one unit.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The old process exited and systemd started the replaced binary.
    Refreshed,
    /// Not ours, not running, already current or changed while checking.
    Unchanged,
    /// Busy or unreadable. The reason is for the person running the installer.
    Deferred(String),
}

#[derive(Debug)]
pub struct Report {
    pub unit: String,
    pub outcome: Outcome,
}

/// The largest process environment read when finding the watcher's store.
const MAX_ENVIRON: u64 = 2 * 1024 * 1024;
/// `systemctl show` prints four short lines. Anything longer is not trusted.
const MAX_SHOW: u64 = 64 * 1024;
const SHOW_LIMIT: Duration = Duration::from_secs(8);
const EXIT_LIMIT: Duration = Duration::from_secs(30);
const RESTART_LIMIT: Duration = Duration::from_secs(10);
const STEP: Duration = Duration::from_millis(10);
/// The store overrides a watcher honors, in the order `Store::home` reads them.
const STORE_KEYS: [&[u8]; 3] = [b"TASTO_HOME", b"PBRAINCODE_HOME", b"OMARCHYCODE_HOME"];

/// A watcher process that matched every check.
#[derive(Debug, PartialEq, Eq)]
struct Worker {
    pid: Pid,
    proc: PathBuf,
}

/// The per-user installation under `HOME/.local`.
pub struct Install {
    root: PathBuf,
    systemctl: PathBuf,
}

impl Install {
    #[must_use]
    pub fn new(home: &Path) -> Self {
        Self::with_manager(home, Path::new("systemctl"))
    }

    /// Use another service manager program, for tests.
    #[must_use]
    pub fn with_manager(home: &Path, systemctl: &Path) -> Self {
        Self {
            root: home.join(".local"),
            systemctl: systemctl.to_path_buf(),
        }
    }

    fn cli(&self) -> PathBuf {
        self.root.join("bin/omarchycode")
    }

    /// The installer's layout: a real CLI with `tasto` linked to it by name.
    #[must_use]
    pub fn managed(&self) -> bool {
        let alias = self.root.join("bin/tasto");
        self.cli().is_file()
            && alias.is_symlink()
            && fs::read_link(alias).is_ok_and(|target| target == Path::new("omarchycode"))
    }

    /// Refresh every watcher still running a replaced binary.
    #[must_use]
    pub fn refresh_all(&self) -> Vec<Report> {
        WATCHERS
            .iter()
            .map(|watcher| {
                let unit = format!("pbraincode-{}.service", watcher.kind);
                let outcome = self
                    .refresh(&unit, watcher)
                    .unwrap_or_else(|error| Outcome::Deferred(error.to_string()));
                Report { unit, outcome }
            })
            .collect()
    }

    fn refresh(&self, unit: &str, watcher: &Watcher) -> Result<Outcome> {
        let Some(worker) = self.worker(unit, watcher.kind)? else {
            return Ok(Outcome::Unchanged);
        };
        let store = store_of(&worker.proc)?;
        let old = pidfd_open(worker.pid, PidfdFlags::empty()).map_err(std::io::Error::from)?;
        let held = hold(&store, &watcher.locks)?;
        // The process could have been replaced while the locks were taken.
        if self.worker(unit, watcher.kind)?.as_ref() != Some(&worker) {
            return Ok(Outcome::Unchanged);
        }
        restart(
            Command::new(&self.systemctl).args(["--user", "try-restart", unit]),
            &old,
            held,
        )?;
        Ok(Outcome::Refreshed)
    }

    fn worker(&self, unit: &str, kind: &str) -> Result<Option<Worker>> {
        let mut show = Command::new(&self.systemctl);
        show.args([
            "--user",
            "show",
            unit,
            "--property=ActiveState,FragmentPath,DropInPaths,MainPID",
        ]);
        let Some(text) = output(&mut show, SHOW_LIMIT)? else {
            return Ok(None);
        };
        let path = self.root.join("share/systemd/user").join(unit);
        let Some(pid) = accepted(&properties(&text), &path)? else {
            return Ok(None);
        };
        let proc = PathBuf::from(format!("/proc/{}", pid.as_raw_pid()));
        if !self.runs_replaced(&proc)? {
            return Ok(None);
        }
        let command = fs::read(proc.join("cmdline"))?;
        let expected = command_line(&self.root.join("bin/tasto"), kind);
        Ok((command == expected).then_some(Worker { pid, proc }))
    }

    /// The process runs a deleted copy of the CLI, not the current file.
    fn runs_replaced(&self, proc: &Path) -> Result<bool> {
        let exe = proc.join("exe");
        let running = fs::metadata(&exe)?;
        let current = fs::metadata(self.cli())?;
        if running.dev() == current.dev() && running.ino() == current.ino() {
            return Ok(false);
        }
        let mut deleted = self.cli().into_os_string();
        deleted.push(" (deleted)");
        Ok(fs::read_link(exe)? == Path::new(&deleted))
    }
}

/// Refresh both watchers for the user whose home is `home`. Nothing happens
/// unless `systemctl` is on the search path and the CLI is installed.
#[must_use]
pub fn refresh_watchers(home: &Path) -> Vec<Report> {
    let install = Install::new(home);
    if !on_path("systemctl") || !install.managed() {
        return Vec::new();
    }
    install.refresh_all()
}

fn on_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths)
            .take(256)
            .any(|dir| dir.join(name).is_file())
    })
}

/// Parse `KEY=VALUE` lines. The first `=` separates them.
fn properties(text: &str) -> HashMap<&str, &str> {
    text.lines()
        .take(64)
        .filter_map(|line| line.split_once('='))
        .collect()
}

/// Accept only an active unit at the installer's own path, owned by this user,
/// with no drop-ins and a real main process.
fn accepted(fields: &HashMap<&str, &str>, unit: &Path) -> Result<Option<Pid>> {
    if fields.get("ActiveState") != Some(&"active")
        || fields.get("DropInPaths") != Some(&"")
        || fields.get("FragmentPath").map(Path::new) != Some(unit)
    {
        return Ok(None);
    }
    let file = fs::symlink_metadata(unit)?;
    if file.file_type().is_symlink() || file.uid() != getuid().as_raw() {
        return Ok(None);
    }
    let main = fields.get("MainPID").copied().unwrap_or_default();
    if main.is_empty() || !main.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(None);
    }
    let pid = main.parse::<i32>().ok().filter(|pid| *pid > 1);
    Ok(pid.and_then(Pid::from_raw))
}

/// The exact argument vector systemd starts: `TASTO KIND watch`.
fn command_line(tasto: &Path, kind: &str) -> Vec<u8> {
    let mut line = Vec::new();
    for part in [tasto.as_os_str(), OsStr::new(kind), OsStr::new("watch")] {
        line.extend_from_slice(part.as_bytes());
        line.push(0);
    }
    line
}

/// Read the watcher's own environment to find the store it locks.
fn store_of(proc: &Path) -> Result<PathBuf> {
    let mut items = Vec::new();
    File::open(proc.join("environ"))?
        .take(MAX_ENVIRON.saturating_add(1))
        .read_to_end(&mut items)?;
    if !u64::try_from(items.len()).is_ok_and(|n| n <= MAX_ENVIRON) {
        return Err(Error::Invalid("Watcher environment too large".into()));
    }
    store_from_environ(&items)
}

/// Apply the store overrides in `Store::home` order, then `HOME`. The first
/// entry for a name wins, as it does for the watcher itself.
fn store_from_environ(items: &[u8]) -> Result<PathBuf> {
    let value = |key: &[u8]| {
        items.split(|b| *b == 0).find_map(|entry| {
            let (name, rest) = entry.split_at_checked(key.len())?;
            (name == key).then_some(rest.strip_prefix(b"=")?)
        })
    };
    let chosen = STORE_KEYS
        .iter()
        .find_map(|key| value(key).map(|v| (PathBuf::from(OsStr::from_bytes(v)), false)))
        .or_else(|| value(b"HOME").map(|v| (PathBuf::from(OsStr::from_bytes(v)), true)));
    let (path, home) = chosen.ok_or_else(|| Error::Invalid("Watcher store not found".into()))?;
    if !path.is_absolute() {
        return Err(Error::Invalid("Watcher store is not absolute".into()));
    }
    Ok(if home {
        path.join(".local/share/omarchycode")
    } else {
        path
    })
}

/// Take each lock without following links or blocking.
fn hold(store: &Path, names: &[&str]) -> Result<Vec<Lock>> {
    names
        .iter()
        .map(|name| {
            let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
            let fd = rustix::fs::open(store.join(name), flags, Mode::empty())
                .map_err(std::io::Error::from)?;
            let file = File::from(fd);
            let info = file.metadata()?;
            if !info.is_file() || info.uid() != getuid().as_raw() {
                return Err(Error::Invalid(format!("Unexpected lock {name}")));
            }
            Lock::acquire(file).map_err(|error| match error {
                TryLockError::WouldBlock => Error::Invalid(format!("{name} is busy")),
                TryLockError::Error(error) => Error::Io(error),
            })
        })
        .collect()
}

/// Ask the service manager to restart. Release the locks as soon as the old
/// process exits so its replacement can poll at once.
fn restart(command: &mut Command, old: &OwnedFd, held: Vec<Lock>) -> Result<()> {
    let mut change = command.stdin(Stdio::null()).spawn()?;
    let result = settle(&mut change, old, held);
    if result.is_err() {
        let _killed = change.kill();
        let _reaped = change.wait();
    }
    result
}

fn settle(change: &mut Child, old: &OwnedFd, held: Vec<Lock>) -> Result<()> {
    let control =
        pidfd_open(Pid::from_child(change), PidfdFlags::empty()).map_err(std::io::Error::from)?;
    let exited = first_exit(old, &control)?;
    if exited {
        drop(held);
    }
    let status = wait(change, RESTART_LIMIT)?;
    if !status.success() || !exited {
        return Err(Error::Invalid("The service did not restart".into()));
    }
    Ok(())
}

/// Wait for the old process or the service manager, whichever ends first.
/// True when the old process has exited.
fn first_exit(old: &OwnedFd, control: &OwnedFd) -> Result<bool> {
    let mut fds = [
        PollFd::new(old, PollFlags::IN),
        PollFd::new(control, PollFlags::IN),
    ];
    let limit = Timespec {
        tv_sec: i64::try_from(EXIT_LIMIT.as_secs()).unwrap_or(i64::MAX),
        tv_nsec: 0,
    };
    poll(&mut fds, Some(&limit)).map_err(std::io::Error::from)?;
    Ok(fds
        .first()
        .is_some_and(|fd| fd.revents().intersects(PollFlags::IN)))
}

/// Wait at most `limit` for a child. Stop it if it takes longer.
fn wait(child: &mut Child, limit: Duration) -> Result<ExitStatus> {
    let steps = limit.as_millis().checked_div(STEP.as_millis()).unwrap_or(0);
    for _ in 0..steps {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        std::thread::sleep(STEP);
    }
    let _killed = child.kill();
    let _reaped = child.wait();
    Err(Error::Invalid("The service manager timed out".into()))
}

/// Run a command for its standard output. `None` when it fails.
fn output(command: &mut Command, limit: Duration) -> Result<Option<String>> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| Error::Invalid("No service manager output".into()))?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        stdout
            .take(MAX_SHOW)
            .read_to_string(&mut text)
            .map(|_| text)
    });
    let status = wait(&mut child, limit);
    let text = reader
        .join()
        .map_err(|_| Error::Invalid("Service manager output was lost".into()))??;
    Ok(status?.success().then_some(text))
}

#[cfg(test)]
mod tests;
