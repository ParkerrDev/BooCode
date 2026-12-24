//! Process hardening applied before any credential is loaded.
//!
//! The threat this addresses is narrow but real: another process running as
//! *the same user* (which on a developer box includes every shell command the
//! agent runs) trying to read the credential out of this process instead of
//! out of the keystore.
//!
//! `PR_SET_DUMPABLE = 0` is the load-bearing call. It flips the
//! ownership of `/proc/self/{mem,environ,maps,cwd,fd}` to root:root, so a
//! same-uid reader gets EACCES, and it makes the process non-attachable by a
//! same-uid `ptrace` even when `yama/ptrace_scope` is `0`. Combined with
//! `RLIMIT_CORE = 0` it also means a crash cannot spill the credential into
//! `systemd-coredump`.
//!
//! macOS has no such call that a program can make without `unsafe`. There the
//! same guard is the hardened runtime, which the binary carries in its code
//! signature (`codesign -s - -o runtime`, as the install does): without the
//! `get-task-allow` entitlement no debugger may attach to it and no process
//! of the same user may read its memory. [`memory_guarded`] reads which of
//! the two is in force.

#[cfg(target_os = "linux")]
use nix::sys::prctl::{get_dumpable, set_dumpable};
use nix::sys::resource::{setrlimit, Resource};

/// Called once, at the top of `main`, before anything reads a credential.
///
/// Returns the list of protections that could *not* be applied, so
/// `boocode sudo doctor` can report an honest posture instead of claiming
/// guarantees the kernel declined to give us.
#[must_use]
pub fn harden_process() -> Vec<String> {
    let mut gaps = Vec::new();

    // A core dump of this process would contain the plaintext credential.
    // Refuse to produce one, regardless of the inherited soft limit.
    if setrlimit(Resource::RLIMIT_CORE, 0, 0).is_err() {
        gaps.push("RLIMIT_CORE could not be set to 0 (a crash could dump plaintext)".into());
    }

    #[cfg(target_os = "linux")]
    if set_dumpable(false).is_err() {
        gaps.push(
            "PR_SET_DUMPABLE could not be cleared (/proc/<pid>/mem stays same-uid readable)".into(),
        );
    }

    gaps
}

/// Whether this process is currently protected from same-uid memory reads.
///
/// Read back from the kernel rather than remembered from the `set` call, so
/// `doctor` reports what is actually true right now. An answer the kernel
/// will not give counts as the unprotected one.
#[cfg(target_os = "linux")]
#[must_use]
pub fn is_dumpable() -> bool {
    get_dumpable().unwrap_or(true)
}

/// Whether this process's memory is out of reach of other processes running
/// as the same user, and what does that here.
#[must_use]
pub fn memory_guarded() -> (bool, &'static str) {
    #[cfg(target_os = "linux")]
    {
        (
            !is_dumpable(),
            "PR_SET_DUMPABLE=0 makes /proc/<pid>/mem root-owned and blocks same-uid ptrace",
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        (
            hardened_runtime(),
            "the hardened runtime in the code signature keeps debuggers and same-uid readers \
             out (install signs it with: codesign -f -s - -o runtime)",
        )
    }
}

/// Whether this program's own code signature asks for the hardened runtime,
/// as `codesign` reads it. No answer counts as no.
#[cfg(not(target_os = "linux"))]
fn hardened_runtime() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe = exe.to_string_lossy();
    crate::util::run_capture("/usr/bin/codesign", &["-dv", &exe], None)
        .is_ok_and(|out| out.status == 0 && signed_with_runtime(&out.stderr))
}

/// Whether `codesign -dv` output names the `runtime` flag.
#[must_use]
pub fn signed_with_runtime(codesign_says: &[u8]) -> bool {
    String::from_utf8_lossy(codesign_says).lines().any(|line| {
        line.starts_with("CodeDirectory")
            && line
                .split_whitespace()
                .any(|word| word.starts_with("flags=") && word.contains("runtime"))
    })
}

/// Environment variables a command started by the broker must not inherit:
/// known ways for a credential to leak, since the environment of that
/// command (`/proc/<pid>/environ`) can be read by the agent.
///
/// They are taken out of the command's environment where it is started, and
/// the broker's own environment is left as it was: changing that from a
/// running program is a thing done to every thread of it at once.
pub const NOT_FOR_A_CHILD: [&str; 7] = [
    // Our own plumbing.
    "ELEVATE_SECRET",
    "ELEVATE_VAULT_KEY",
    "SUDO_ASKPASS",
    // Common accidental carriers.
    "SSHPASS",
    "PGPASSWORD",
    "MYSQL_PWD",
    "HISTFILE",
];

/// What a command started by the broker is given in their place: nothing it
/// runs is appended to the user's shell history.
pub const FOR_A_CHILD: [(&str, &str); 2] = [("HISTFILE", "/dev/null"), ("HISTSIZE", "0")];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runtime_flag_is_read_from_the_code_directory_line() {
        let hardened = b"Executable=/Users/me/.local/bin/elevate\n\
            CodeDirectory v=20500 size=1 flags=0x10002(adhoc,runtime) hashes=1+2 location=embedded\n";
        let plain = b"CodeDirectory v=20400 size=1 flags=0x20002(adhoc,linker-signed) hashes=1+2\n";
        assert!(signed_with_runtime(hardened));
        assert!(!signed_with_runtime(plain));
        assert!(!signed_with_runtime(b"code object is not signed at all\n"));
    }
}
