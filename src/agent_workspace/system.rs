//! The real [`Host`]: programs on the search path, the clock and `/proc`.

use super::{Call, Host, Ran};
use std::{
    env, fs, io,
    os::unix::{fs::PermissionsExt, process::ExitStatusExt},
    path::Path,
    process::{Command, ExitStatus, Stdio},
    time::Duration,
};

/// The most search path entries looked through.
const MAX_PATH_ENTRIES: usize = 256;

/// This machine.
pub struct System;

impl Host for System {
    fn run(&self, call: &Call) -> io::Result<Ran> {
        let output = Command::new(&call.program)
            .args(&call.args)
            .envs(call.env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::null())
            .stderr(if call.quiet {
                Stdio::null()
            } else {
                Stdio::inherit()
            })
            .output()?;
        Ok(Ran {
            code: code(output.status),
            stdout: output.stdout,
        })
    }

    fn has(&self, program: &str) -> bool {
        if program.contains('/') {
            return executable(Path::new(program));
        }
        env::var_os("PATH").is_some_and(|path| {
            env::split_paths(&path)
                .take(MAX_PATH_ENTRIES)
                .any(|dir| executable(&dir.join(program)))
        })
    }

    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }

    fn comm(&self, pid: &str) -> Option<String> {
        let text = fs::read_to_string(proc(pid)?.join("comm")).ok()?;
        Some(text.trim_end_matches('\n').to_owned())
    }

    fn cwd(&self, pid: &str) -> Option<String> {
        let target = fs::read_link(proc(pid)?.join("cwd")).ok()?;
        target.to_str().map(str::to_owned)
    }
}

/// A process's folder in `/proc`, for a pid that is only digits.
fn proc(pid: &str) -> Option<std::path::PathBuf> {
    let digits = !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| Path::new("/proc").join(pid))
}

/// The status a shell reports: the exit code, or 128 plus the signal.
fn code(status: ExitStatus) -> i32 {
    status
        .code()
        .or_else(|| status.signal().and_then(|signal| signal.checked_add(128)))
        .unwrap_or(1)
}

fn executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}
