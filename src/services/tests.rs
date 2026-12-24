use super::{
    Install, Outcome, Pid, accepted, command_line, hold, output, properties, restart,
    store_from_environ, store_of,
};
use anyhow::{Context, Result};
use rustix::process::{PidfdFlags, pidfd_open};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::Duration,
};

fn script(path: &Path, body: &str) -> Result<()> {
    fs::write(path, format!("#!/bin/sh\nset -eu\n{body}"))?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

fn fields<'a>(unit: &'a str, pid: &'a str) -> HashMap<&'a str, &'a str> {
    HashMap::from([
        ("ActiveState", "active"),
        ("DropInPaths", ""),
        ("FragmentPath", unit),
        ("MainPID", pid),
    ])
}

#[test]
fn properties_split_at_the_first_equals() {
    let parsed = properties("ActiveState=active\nDropInPaths=\nFragmentPath=/a=b\nnoise\n");
    assert_eq!(parsed.get("ActiveState"), Some(&"active"));
    assert_eq!(parsed.get("DropInPaths"), Some(&""));
    assert_eq!(parsed.get("FragmentPath"), Some(&"/a=b"));
    assert_eq!(parsed.len(), 3);
}

#[test]
fn only_the_installed_active_unit_is_accepted() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let unit = dir.path().join("pbraincode-alerts.service");
    fs::write(&unit, "[Service]\n")?;
    let path = unit.to_str().context("UTF-8 temp path")?;
    assert_eq!(accepted(&fields(path, "4242"), &unit)?, Pid::from_raw(4242));
    for (key, value) in [
        ("ActiveState", "inactive"),
        ("DropInPaths", "/etc/custom.conf"),
        ("FragmentPath", "/usr/lib/systemd/user/other.service"),
        ("MainPID", "0"),
        ("MainPID", "1"),
        ("MainPID", ""),
        ("MainPID", "12a"),
        ("MainPID", "-5"),
        ("MainPID", "99999999999"),
    ] {
        let mut changed = fields(path, "4242");
        changed.insert(key, value);
        assert_eq!(accepted(&changed, &unit)?, None, "{key}={value}");
    }
    let mut missing = fields(path, "4242");
    missing.remove("DropInPaths");
    assert_eq!(
        accepted(&missing, &unit)?,
        None,
        "drop-ins must be reported"
    );
    let linked = dir.path().join("linked.service");
    symlink(&unit, &linked)?;
    let linked_path = linked.to_str().context("UTF-8 temp path")?;
    assert_eq!(accepted(&fields(linked_path, "4242"), &linked)?, None);
    let gone = dir.path().join("gone.service");
    let gone_path = gone.to_str().context("UTF-8 temp path")?;
    assert!(accepted(&fields(gone_path, "4242"), &gone).is_err());
    Ok(())
}

#[test]
fn the_store_follows_the_watchers_own_overrides() -> Result<()> {
    let environ = |entries: &[&str]| entries.join("\0").into_bytes();
    let all = environ(&[
        "HOME=/home/a",
        "OMARCHYCODE_HOME=/o",
        "PBRAINCODE_HOME=/p",
        "TASTO_HOME=/t",
    ]);
    assert_eq!(store_from_environ(&all)?, PathBuf::from("/t"));
    let older = environ(&["HOME=/home/a", "OMARCHYCODE_HOME=/o", "PBRAINCODE_HOME=/p"]);
    assert_eq!(store_from_environ(&older)?, PathBuf::from("/p"));
    let oldest = environ(&["OMARCHYCODE_HOME=/o", "HOME=/home/a"]);
    assert_eq!(store_from_environ(&oldest)?, PathBuf::from("/o"));
    let home = environ(&["XTASTO_HOME=/x", "HOME=/home/a", "HOME=/second"]);
    assert_eq!(
        store_from_environ(&home)?,
        PathBuf::from("/home/a/.local/share/omarchycode")
    );
    assert!(store_from_environ(&environ(&["TASTO_HOME=relative", "HOME=/h"])).is_err());
    assert!(store_from_environ(&environ(&["TASTO_HOME=", "HOME=/h"])).is_err());
    assert!(store_from_environ(&environ(&["PATH=/usr/bin"])).is_err());
    Ok(())
}

#[test]
fn an_oversized_environment_is_refused() -> Result<()> {
    let proc = tempfile::tempdir()?;
    let mut big = vec![b'x'; 2 * 1024 * 1024];
    big.extend_from_slice(b"\0TASTO_HOME=/t");
    fs::write(proc.path().join("environ"), &big)?;
    assert!(store_of(proc.path()).is_err());
    fs::write(proc.path().join("environ"), b"TASTO_HOME=/t\0")?;
    assert_eq!(store_of(proc.path())?, PathBuf::from("/t"));
    Ok(())
}

#[test]
fn the_command_line_is_the_units_exec_start() {
    assert_eq!(
        command_line(Path::new("/home/u/.local/bin/tasto"), "alerts"),
        b"/home/u/.local/bin/tasto\0alerts\0watch\0".to_vec()
    );
}

#[test]
fn locks_refuse_links_directories_and_busy_files() -> Result<()> {
    let store = tempfile::tempdir()?;
    fs::write(store.path().join("a.lock"), "")?;
    fs::write(store.path().join("b.lock"), "")?;
    let held = hold(store.path(), &["a.lock", "b.lock"])?;
    assert!(
        hold(store.path(), &["b.lock"]).is_err(),
        "a busy lock defers"
    );
    drop(held);
    assert!(hold(store.path(), &["a.lock", "b.lock"]).is_ok());
    symlink(
        store.path().join("a.lock"),
        store.path().join("linked.lock"),
    )?;
    assert!(hold(store.path(), &["linked.lock"]).is_err());
    fs::create_dir(store.path().join("dir.lock"))?;
    assert!(hold(store.path(), &["dir.lock"]).is_err());
    assert!(hold(store.path(), &["missing.lock"]).is_err());
    Ok(())
}

#[test]
fn only_the_installers_layout_is_managed() -> Result<()> {
    let home = tempfile::tempdir()?;
    let install = Install::with_manager(home.path(), Path::new("/nonexistent"));
    assert!(!install.managed());
    let bin = home.path().join(".local/bin");
    fs::create_dir_all(&bin)?;
    fs::write(bin.join("omarchycode"), "")?;
    assert!(!install.managed(), "tasto must link to the CLI");
    symlink("elsewhere", bin.join("tasto"))?;
    assert!(!install.managed());
    fs::remove_file(bin.join("tasto"))?;
    symlink("omarchycode", bin.join("tasto"))?;
    assert!(install.managed());
    Ok(())
}

#[test]
fn a_slow_service_manager_is_stopped() -> Result<()> {
    let mut slow = Command::new("sleep");
    slow.arg("5");
    assert!(output(&mut slow, Duration::from_millis(50)).is_err());
    let mut failed = Command::new("false");
    assert_eq!(output(&mut failed, Duration::from_secs(5))?, None);
    Ok(())
}

#[test]
fn units_systemd_does_not_report_stay_put() -> Result<()> {
    let home = tempfile::tempdir()?;
    let manager = home.path().join("systemctl");
    script(&manager, "exit 1\n")?;
    let reports = Install::with_manager(home.path(), &manager).refresh_all();
    assert_eq!(reports.len(), 2);
    assert!(reports.iter().all(|r| r.outcome == Outcome::Unchanged));
    Ok(())
}

/// A stand-in for systemd's restart: stop the old process, then wait until
/// the helper lets go of the lock, as the replacement's first poll would.
const RESTART: &str = r#"kill -9 "$OLD"
i=0
while [ "$i" -lt 300 ]; do
  if flock -n -x "$LOCK" true; then echo "$@" >> "$LOG"; exit 0; fi
  sleep 0.01
  i=$((i + 1))
done
exit 1
"#;

#[test]
fn the_locks_are_released_when_the_old_process_exits() -> Result<()> {
    let store = tempfile::tempdir()?;
    let lock = store.path().join("upstream.lock");
    fs::write(&lock, "")?;
    let mut old = Command::new("sleep").arg("30").spawn()?;
    let pidfd = pidfd_open(Pid::from_child(&old), PidfdFlags::empty())?;
    let manager = store.path().join("systemctl");
    script(&manager, RESTART)?;
    let held = hold(store.path(), &["upstream.lock"])?;
    let mut command = Command::new(&manager);
    command
        .args(["--user", "try-restart", "pbraincode-upstream.service"])
        .env("OLD", old.id().to_string())
        .env("LOCK", &lock)
        .env("LOG", store.path().join("calls"));
    let result = restart(&mut command, &pidfd, held);
    let _reaped = old.wait();
    result?;
    let calls = fs::read_to_string(store.path().join("calls"))?;
    assert_eq!(calls, "--user try-restart pbraincode-upstream.service\n");
    assert!(hold(store.path(), &["upstream.lock"]).is_ok());
    Ok(())
}

#[test]
fn a_restart_that_leaves_the_old_process_running_is_deferred() -> Result<()> {
    let store = tempfile::tempdir()?;
    fs::write(store.path().join("ports.lock"), "")?;
    let mut old = Command::new("sleep").arg("30").spawn()?;
    let pidfd = pidfd_open(Pid::from_child(&old), PidfdFlags::empty())?;
    let held = hold(store.path(), &["ports.lock"])?;
    let result = restart(&mut Command::new("true"), &pidfd, held);
    let _killed = old.kill();
    let _reaped = old.wait();
    assert!(result.is_err());
    assert!(
        hold(store.path(), &["ports.lock"]).is_ok(),
        "locks are let go"
    );
    Ok(())
}

/// A watcher the way systemd starts it: `~/.local/bin/tasto upstream watch`,
/// where the CLI is a copy of the shell and `upstream` waits on its input.
fn spawn_watcher(home: &Path, store: &Path) -> Result<Child> {
    let bin = home.join(".local/bin");
    fs::create_dir_all(&bin)?;
    fs::copy("/bin/sh", bin.join("omarchycode"))?;
    symlink("omarchycode", bin.join("tasto"))?;
    fs::write(home.join("upstream"), "read -r line\n")?;
    Ok(Command::new(bin.join("tasto"))
        .args(["upstream", "watch"])
        .current_dir(home)
        .env_clear()
        .env("HOME", home)
        .env("TASTO_HOME", store)
        .stdin(Stdio::piped())
        .spawn()?)
}

/// Wait until the watcher has replaced the test process image.
fn started(home: &Path, watcher: &Child) -> Result<()> {
    let exe = PathBuf::from(format!("/proc/{}/exe", watcher.id()));
    let cli = home.join(".local/bin/omarchycode");
    for _ in 0..500 {
        if fs::read_link(&exe).is_ok_and(|target| target == cli) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    anyhow::bail!("the watcher did not start")
}

fn show(home: &Path, pid: u32) -> Result<PathBuf> {
    let unit = home.join(".local/share/systemd/user/pbraincode-upstream.service");
    fs::create_dir_all(unit.parent().context("unit directory")?)?;
    fs::write(&unit, "[Service]\n")?;
    let properties = home.join("properties");
    let mut file = fs::File::create(&properties)?;
    write!(
        file,
        "ActiveState=active\nFragmentPath={}\nDropInPaths=\nMainPID={pid}\n",
        unit.display()
    )?;
    Ok(properties)
}

#[test]
fn an_idle_watcher_on_a_replaced_binary_is_refreshed() -> Result<()> {
    let home = tempfile::tempdir()?;
    let store = home.path().join("store");
    fs::create_dir(&store)?;
    for name in ["upstream.lock", "ports.lock"] {
        fs::write(store.join(name), "")?;
    }
    let mut watcher = spawn_watcher(home.path(), &store)?;
    let started = started(home.path(), &watcher);
    if started.is_err() {
        let _killed = watcher.kill();
        let _reaped = watcher.wait();
    }
    started?;
    let properties = show(home.path(), watcher.id())?;
    let manager = home.path().join("systemctl");
    script(
        &manager,
        &format!(
            "if [ \"$2\" = show ]; then\n  [ \"$3\" = pbraincode-upstream.service ] || exit 1\n  cat '{}'\n  exit 0\nfi\n{RESTART}",
            properties.display()
        ),
    )?;
    let current = refresh_with_env(home.path(), &manager, &watcher, &store);
    let cli = home.path().join(".local/bin/omarchycode");
    fs::remove_file(&cli)?;
    fs::copy("/bin/sh", &cli)?;
    let reports = refresh_with_env(home.path(), &manager, &watcher, &store);
    let _killed = watcher.kill();
    let _reaped = watcher.wait();
    assert!(current.iter().all(|r| r.outcome == Outcome::Unchanged));
    let first = reports.first().context("upstream report")?;
    assert_eq!(first.unit, "pbraincode-upstream.service");
    assert_eq!(first.outcome, Outcome::Refreshed);
    assert!(
        reports
            .get(1)
            .is_some_and(|r| r.outcome == Outcome::Unchanged)
    );
    Ok(())
}

/// The restart script reads which process to stop from its environment.
fn refresh_with_env(
    home: &Path,
    manager: &Path,
    watcher: &Child,
    store: &Path,
) -> Vec<super::Report> {
    let wrapper = home.join("manager");
    let body = format!(
        "OLD={} LOCK='{}' LOG='{}' exec '{}' \"$@\"\n",
        watcher.id(),
        store.join("ports.lock").display(),
        home.join("calls").display(),
        manager.display()
    );
    if script(&wrapper, &body).is_err() {
        return Vec::new();
    }
    Install::with_manager(home, &wrapper).refresh_all()
}
