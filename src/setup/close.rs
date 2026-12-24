//! Closing T3 Code the way its own window does, so its agents stop and what
//! they wrote is saved. It is asked to end and is never killed.
use super::t3;
use crate::{Error, Result};
use rustix::process::{Pid, Signal, kill_process};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// T3 Code gives its agents 5 seconds, and saves after that.
const PATIENCE: Duration = Duration::from_secs(20);
#[cfg(target_os = "linux")]
const SERVICE: &str = "t3code.service";
#[cfg(target_os = "macos")]
const LAUNCHD: &str = "com.t3tools.t3code.service";

/// A process's parent and program.
#[cfg(target_os = "linux")]
fn process(pid: i32) -> Option<(i32, PathBuf)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let parent = stat.rsplit(')').next()?.split_whitespace().nth(1)?;
    let program = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    Some((parent.parse().ok()?, program))
}

#[cfg(not(target_os = "linux"))]
fn process(pid: i32) -> Option<(i32, PathBuf)> {
    let out = Command::new("ps")
        .args(["-o", "ppid=,comm=", "-p", &pid.to_string()])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let line = String::from_utf8(out.stdout).ok()?;
    let (parent, program) = line.trim().split_once(char::is_whitespace)?;
    Some((parent.parse().ok()?, PathBuf::from(program.trim())))
}

/// The window above a server has the same program, or on a Mac lives in the
/// same app.
fn related(server: &Path, above: &Path) -> bool {
    let bundle = |path: &Path| {
        path.ancestors()
            .filter(|p| p.extension().is_some_and(|e| e == "app"))
            .last()
            .map(Path::to_path_buf)
    };
    server == above || bundle(server).is_some_and(|app| bundle(above) == Some(app))
}

/// The process to ask: the app's own, or the server when it runs alone.
fn top(server: i32) -> i32 {
    let mut at = server;
    let Some((mut parent, program)) = process(server) else {
        return server;
    };
    for _ in 0..8 {
        let Some((next, above)) = process(parent).filter(|_| parent > 1) else {
            break;
        };
        if !related(&program, &above) {
            break;
        }
        at = parent;
        parent = next;
    }
    at
}

/// Whether this program was started from inside of it.
fn inside(app: i32) -> bool {
    let mut at = i32::try_from(std::process::id()).unwrap_or_default();
    for _ in 0..64 {
        if at == app {
            return true;
        }
        match process(at) {
            Some((parent, _)) if parent > 1 => at = parent,
            _ => return false,
        }
    }
    false
}

/// A server the system keeps running is stopped by the system, or it would be
/// back at once.
#[cfg(target_os = "linux")]
fn service(pid: i32) -> bool {
    let group = std::fs::read_to_string(format!("/proc/{pid}/cgroup")).unwrap_or_default();
    group.contains(SERVICE) && quiet(Command::new("systemctl").args(["--user", "stop", SERVICE]))
}

#[cfg(target_os = "macos")]
fn service(pid: i32) -> bool {
    let place = format!("gui/{}/{LAUNCHD}", rustix::process::getuid().as_raw());
    process(pid).is_some_and(|(parent, _)| parent == 1)
        && quiet(Command::new("launchctl").args(["bootout", &place]))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn service(_: i32) -> bool {
    false
}

fn quiet(cmd: &mut Command) -> bool {
    let cmd = cmd.stdin(Stdio::null()).stdout(Stdio::null());
    cmd.stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Close T3 Code and wait until it is gone. One that stays open is noticed by
/// what comes next.
/// # Errors
/// Refuses when this program runs inside of T3 Code and would end with it.
pub(super) fn close(home: &Path) -> Result<()> {
    close_with(home, &service)
}

/// `stop` has the system stop a server it keeps running, and says whether it
/// did. A test brings its own, so none can ever stop a person's T3 Code.
fn close_with(home: &Path, stop: &dyn Fn(i32) -> bool) -> Result<()> {
    if !t3::open(home) {
        return Ok(());
    }
    let Some(server) = t3::server(home) else {
        return Ok(());
    };
    let app = top(server);
    if inside(app) {
        return Err(Error::Invalid(
            "BooCode was started from T3 Code. Open it from your apps, then move".into(),
        ));
    }
    if !stop(server)
        && let Some(pid) = Pid::from_raw(app)
    {
        kill_process(pid, Signal::TERM).map_err(std::io::Error::from)?;
    }
    let began = Instant::now();
    while began.elapsed() < PATIENCE && (process(app).is_some() || t3::open(home)) {
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, net::TcpListener, process::Child};

    const ASKED: i32 = 3;

    /// A copy of a shell stands in for T3 Code: a window with its server
    /// below, both from the same file. Asked to end, the window ends its
    /// server and says so. When its input closes, both end by themselves.
    fn stand_in(home: &Path) -> anyhow::Result<(Child, i32, TcpListener)> {
        let program = home.join("t3code");
        // Copied by another process: a test that forks while this one still has
        // the file open for writing would keep it from starting.
        let copied = Command::new("cp").arg("/bin/sh").arg(&program).status()?;
        assert!(copied.success());
        let script = format!(
            "\"$0\" -c 'read x; true' <&0 & c=$!; trap 'kill $c; exit {ASKED}' TERM; echo $c; wait"
        );
        let mut app = Command::new(&program)
            .args(["-c", &script])
            .arg(&program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut line = String::new();
        if let Some(out) = app.stdout.take() {
            std::io::BufRead::read_line(&mut std::io::BufReader::new(out), &mut line)?;
        }
        let server: i32 = line.trim().parse()?;
        std::thread::sleep(Duration::from_millis(200));
        let port = TcpListener::bind(("127.0.0.1", 0))?;
        std::fs::create_dir_all(home.join(".t3/userdata"))?;
        std::fs::write(
            home.join(".t3/userdata/server-runtime.json"),
            format!(r#"{{"pid":{server},"port":{}}}"#, port.local_addr()?.port()),
        )?;
        assert!(t3::open(home));
        Ok((app, server, port))
    }

    #[test]
    fn the_window_is_asked_to_end_and_not_only_its_server() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        let (mut app, server, _port) = stand_in(home)?;
        let own = i32::try_from(app.id())?;
        assert_eq!(top(server), own);
        assert!(!inside(own), "this test is not below it");
        assert!(inside(i32::try_from(std::process::id())?));

        let asked = RefCell::new(Vec::new());
        let began = Instant::now();
        close_with(home, &|pid| {
            asked.borrow_mut().push(pid);
            false
        })?;
        assert!(began.elapsed() < PATIENCE / 2 && !t3::open(home));
        assert_eq!(app.wait()?.code(), Some(ASKED), "it could finish by itself");
        assert_eq!(*asked.borrow(), [server]);
        Ok(())
    }

    #[test]
    fn one_the_system_stops_gets_no_signal() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        let (mut app, server, _port) = stand_in(home)?;
        let input = RefCell::new(app.stdin.take());
        let asked = RefCell::new(Vec::new());
        close_with(home, &|pid| {
            asked.borrow_mut().push(pid);
            drop(input.borrow_mut().take());
            true
        })?;
        assert!(!t3::open(home));
        assert_eq!(app.wait()?.code(), Some(0), "nobody signalled it");
        assert_eq!(*asked.borrow(), [server]);
        Ok(())
    }
}
