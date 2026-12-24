//! Small shared helpers.

use std::io::{BufRead, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct Output {
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Run a program, optionally writing `stdin_bytes` to its standard input, and
/// collect both output streams.
///
/// The stdin path is what lets the keystore backends move a credential to a
/// child process without it appearing in argv (`/proc/<pid>/cmdline`, `ps`) or
/// the environment (`/proc/<pid>/environ`). Pipes are visible only to the two
/// ends of the pipe.
///
/// # Errors
///
/// Fails when the program cannot be started, or its pipes cannot be written or
/// read.
pub fn run_capture(
    program: &str,
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
) -> std::io::Result<Output> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(if stdin_bytes.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    // The handle is there exactly when there are bytes for it: stdin was
    // piped above for that case and no other.
    if let (Some(bytes), Some(mut sink)) = (stdin_bytes, child.stdin.take()) {
        sink.write_all(bytes)?;
        sink.flush()?;
        // Dropped (and the pipe closed) before we wait; otherwise a child
        // that reads to EOF never finishes.
        drop(sink);
    }

    // Read both pipes before waiting. A child that fills the 64 KiB pipe
    // buffer while we sit in wait() would deadlock.
    // The keystore backends read a credential back over this pipe, so reserve
    // enough that the common case never reallocates and strands an un-zeroed
    // copy of the plaintext on the heap.
    let mut stdout = Vec::with_capacity(4096);
    let mut stderr = Vec::new();
    if let Some(mut h) = child.stdout.take() {
        h.read_to_end(&mut stdout)?;
    }
    if let Some(mut h) = child.stderr.take() {
        h.read_to_end(&mut stderr)?;
    }
    let status = child.wait()?;

    Ok(Output {
        status: status.code().unwrap_or(-1),
        stdout,
        stderr,
    })
}

/// Resolve a program name against `PATH`.
#[must_use]
pub fn which(program: &str) -> Option<String> {
    if program.contains('/') {
        return std::path::Path::new(program)
            .is_file()
            .then(|| program.to_string());
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|candidate| is_executable(candidate))
        .map(|p| p.to_string_lossy().into_owned())
}

/// The folders a program of the system's own is looked for in: root's to
/// write, and nobody else's.
const SYSTEM_DIRS: [&str; 3] = ["/usr/bin", "/bin", "/usr/local/bin"];

/// A program of the system's own, by name: found in the system's folders and
/// not through `PATH`, and only if it and its folder are root's and nobody
/// else can write either.
///
/// `PATH` is whatever the process was started with, and on many machines it
/// begins with folders the user can write to (`~/.local/bin`). A program
/// that is handed the credential must not be whichever file of that name
/// comes first there.
#[must_use]
pub fn system_program(program: &str) -> Option<String> {
    if program.is_empty() || program.contains('/') {
        return None;
    }
    SYSTEM_DIRS
        .iter()
        .map(|dir| Path::new(dir).join(program))
        .find(|candidate| is_executable(candidate) && is_roots_alone(candidate))
        .map(|found| found.to_string_lossy().into_owned())
}

/// Whether a file, and the folder it is in, belong to root and can be
/// written by root alone.
fn is_roots_alone(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let roots = |at: &Path| {
        std::fs::metadata(at).is_ok_and(|data| data.uid() == 0 && data.mode() & 0o022 == 0)
    };
    roots(path) && path.parent().is_some_and(roots)
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// What a process in the group actually is.
///
/// A name on its own is worthless for an authentication decision, because the
/// name is whatever the caller chose to call the file. `cp /bin/sh /tmp/sudo`
/// produces a process named `sudo`. So this carries the evidence needed to
/// check the *file*: where it lives, and whether the kernel gave it privilege.
pub struct ProcessIdentity {
    /// Lowercased basename, for matching against the allow-list.
    pub name: String,
    /// The executable's resolved path, when the kernel will tell us.
    ///
    /// `None` for a setuid binary on Linux: after a setuid exec the process is
    /// non-dumpable, so `/proc/<pid>/exe` and `/proc/<pid>/maps` become
    /// unreadable to the same uid. That covers `sudo`, `su`, `pkexec`,
    /// `passwd` and `mount`, precisely the programs that matter most here.
    pub exe: Option<PathBuf>,
    /// Effective uid. Readable from `/proc/<pid>/status` even when the
    /// dumpable-gated files are not.
    pub euid: Option<u32>,
}

/// More entries than `/proc` can hold: the kernel's ceiling on process ids is
/// 2^22, and the rest of the directory is a few hundred names. The scan below
/// stops here at the latest, and never does in practice.
const PROC_ENTRIES_MAX: usize = 1 << 23;

/// The processes currently running in process group `pgid`.
#[cfg(not(target_os = "linux"))]
#[must_use]
pub fn process_group_members(pgid: i32) -> Vec<ProcessIdentity> {
    // macOS has no /proc. `ps -o comm=` gives the full path of the executable,
    // which macOS shows for a setuid program too, and `uid=` the effective
    // uid. `comm=` rather than `args=`: a command line can hold a secret, and
    // reading one here would be no business of ours.
    let Ok(out) = run_capture("/bin/ps", &["-A", "-o", "pgid=,uid=,comm="], None) else {
        return Vec::new();
    };
    members_from_ps(&String::from_utf8_lossy(&out.stdout), pgid)
}

/// The members of process group `pgid` in what `ps -A -o pgid=,uid=,comm=`
/// printed: a group, a uid and a path to a line, the path last so that it
/// may hold spaces.
#[must_use]
pub fn members_from_ps(listing: &str, pgid: i32) -> Vec<ProcessIdentity> {
    listing
        .lines()
        .take(PROC_ENTRIES_MAX)
        .filter_map(|line| {
            let mut parts = line.trim_start().splitn(2, char::is_whitespace);
            let group = parts.next()?.parse::<i32>().ok()?;
            let rest = parts.next()?.trim_start();
            let mut parts = rest.splitn(2, char::is_whitespace);
            let euid = parts.next()?.parse::<u32>().ok();
            let path = parts.next()?.trim();
            if group != pgid || path.is_empty() {
                return None;
            }
            // A process of another user's (a setuid `sudo`, say) is shown
            // by its short name alone, sometimes in parentheses.
            let name = path.rsplit('/').next().unwrap_or(path);
            let name = name.trim_start_matches('(').trim_end_matches(')');
            Some(ProcessIdentity {
                name: name.to_lowercase(),
                exe: path.starts_with('/').then(|| PathBuf::from(path)),
                euid,
            })
        })
        .collect()
}

/// The processes currently running in process group `pgid`.
#[cfg(target_os = "linux")]
#[must_use]
pub fn process_group_members(pgid: i32) -> Vec<ProcessIdentity> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .take(PROC_ENTRIES_MAX)
        .filter_map(|entry| {
            let member = entry.file_name().to_string_lossy().parse::<i32>().ok()?;
            identity_in_group(member, pgid)
        })
        .collect()
}

/// What process `member` is, if it is in process group `pgid` and still there.
#[cfg(target_os = "linux")]
fn identity_in_group(member: i32, pgid: i32) -> Option<ProcessIdentity> {
    let stat = std::fs::read_to_string(format!("/proc/{member}/stat")).ok()?;
    // `pid (comm) state ppid pgrp ...`. The comm field is
    // parenthesised and may itself contain spaces or parentheses, so
    // split after the *last* ')' rather than tokenising from the left.
    let (_, rest) = stat.rsplit_once(')')?;
    // What follows: state, ppid, pgrp.
    let group = rest.split_whitespace().nth(2)?.parse::<i32>().ok()?;
    if group != pgid {
        return None;
    }

    let exe = std::fs::read_link(format!("/proc/{member}/exe")).ok();
    let comm = stat
        .split_once('(')
        .and_then(|(_, r)| r.rsplit_once(')'))
        .map(|(c, _)| c.to_string());
    let name = exe
        .as_ref()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .or(comm)?;

    // `Uid:` gives real, effective, saved and fs uids, tab separated.
    let euid = std::fs::read_to_string(format!("/proc/{member}/status"))
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(2).and_then(|v| v.parse().ok()))
        });

    Some(ProcessIdentity {
        name: name.to_lowercase(),
        exe,
        euid,
    })
}

/// Is this a binary the agent could not have created or replaced?
///
/// Root-owned and not writable by anyone else. That is the property that
/// matters: an unprivileged agent can copy `/bin/sh` anywhere and call it
/// `sudo`, but it cannot make a file owned by root.
///
/// The containing directory is checked too: a root-owned binary inside a
/// world-writable, non-sticky directory can be renamed out of the way and
/// replaced.
#[must_use]
pub fn is_system_binary(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;

    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if meta.uid() != 0 || meta.mode() & 0o022 != 0 {
        return false;
    }
    if let Some(parent) = path.parent() {
        if let Ok(dir) = std::fs::metadata(parent) {
            let world_writable = dir.mode() & 0o022 != 0;
            let sticky = dir.mode() & 0o1000 != 0;
            if world_writable && !sticky {
                return false;
            }
        }
    }
    true
}

/// Quote a string for a POSIX shell using single quotes.
#[must_use]
pub fn shell_quote(s: &str) -> String {
    if !s.is_empty()
        && s.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'_' | b'-' | b'.' | b'/' | b':' | b'@' | b'+' | b'=' | b','
                )
        })
    {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len().saturating_add(2));
    out.push('\'');
    for ch in s.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

/// Append formatted text to a string.
///
/// `write!` into a `String` reports an error only when a `Display`
/// implementation it was handed does, and there is no error to pass on from
/// text that is already in memory. This is the one place that says so.
pub fn append(out: &mut String, text: std::fmt::Arguments<'_>) {
    let _ = std::fmt::Write::write_fmt(out, text);
}

/// The word that follows `flag` on a command line, if both are there.
#[must_use]
pub fn flag_value(args: &[String], flag: &str) -> Option<String> {
    let at = args.iter().position(|a| a == flag)?;
    args.get(at.checked_add(1)?).cloned()
}

/// The most that is read from a pipe or a terminal in one go. Text this long
/// is not something a person or Claude Code sends; it is a mistake, or worse.
pub const INPUT_MAX: usize = 1 << 30;

/// How much is asked of the reader at a time.
const READ_CHUNK: usize = 64 * 1024;

/// What is said when the input will not end.
fn too_long() -> std::io::Error {
    std::io::Error::new(
        ErrorKind::InvalidInput,
        "the input is longer than BooCode will read",
    )
}

/// Everything the reader has, up to [`INPUT_MAX`] bytes, with the room for it
/// asked for rather than assumed.
///
/// What `Read::read_to_end` does, except that a stream too long to hold is an
/// error to report and not an abort, and one that never ends is cut off.
///
/// # Errors
///
/// Fails when the reader does, when there is not enough memory, and when the
/// input is longer than [`INPUT_MAX`].
pub fn read_all(reader: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut all: Vec<u8> = Vec::new();
    let mut chunk = vec![0u8; READ_CHUNK];
    // Every pass takes at least a byte from the reader or ends, and the loop
    // ends at the ceiling at the latest.
    while all.len() <= INPUT_MAX {
        match reader.read(&mut chunk) {
            Ok(0) => return Ok(all),
            Ok(n) => {
                let got = chunk.get(..n).unwrap_or(&chunk);
                all.try_reserve(got.len())?;
                all.extend_from_slice(got);
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Err(too_long())
}

/// Read one line without its ending, or `None` at the end of the input.
///
/// What `BufRead::lines` yields, with two differences: the line grows by
/// fallible allocation, and it stops at [`INPUT_MAX`] bytes. These lines come
/// from outside the program, and one larger than the memory there is, or one
/// that never ends, has to be an error to report and not an abort or a hang.
///
/// # Errors
///
/// Fails when the reader does, when the line is not UTF-8, when there is not
/// enough memory for it, and when it is longer than [`INPUT_MAX`].
pub fn read_line(reader: &mut impl BufRead) -> std::io::Result<Option<String>> {
    let mut line: Vec<u8> = Vec::new();
    let mut ended = false;
    let mut at_end = false;
    // Ends at a newline, at the end of the input, when there is no memory left
    // for the line, or at the ceiling: every pass takes at least one byte from
    // the reader or stops.
    while line.len() <= INPUT_MAX {
        let available = match reader.fill_buf() {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if available.is_empty() {
            at_end = true;
            break;
        }
        let newline = available.iter().position(|b| *b == b'\n');
        let take = newline.map_or(available.len(), |at| at.saturating_add(1));
        line.try_reserve(take)?;
        line.extend_from_slice(available.get(..take).unwrap_or(available));
        reader.consume(take);
        if newline.is_some() {
            ended = true;
            break;
        }
    }
    if !ended && !at_end {
        return Err(too_long());
    }
    if line.is_empty() && !ended {
        return Ok(None);
    }
    if line.last() == Some(&b'\n') {
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
    }
    String::from_utf8(line).map(Some).map_err(|_| {
        std::io::Error::new(ErrorKind::InvalidData, "stream did not contain valid UTF-8")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ps_listing_gives_the_group_its_members_and_no_one_else() {
        let listing = "  501   501 /bin/sh\n\
                       \x20 501     0 sudo\n\
                       \x20 501     0 (sudo)\n\
                       \x20 501   501 /Applications/My App.app/Contents/MacOS/My App\n\
                       \x20 777   501 /usr/bin/ssh\n\
                       garbage line\n";
        let found = members_from_ps(listing, 501);
        let names: Vec<&str> = found.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["sh", "sudo", "sudo", "my app"]);
        assert_eq!(found[0].exe.as_deref(), Some(Path::new("/bin/sh")));
        assert_eq!(found[0].euid, Some(501));
        assert!(found[1].exe.is_none());
        assert_eq!(found[1].euid, Some(0));
        assert_eq!(
            found[3].exe.as_deref(),
            Some(Path::new("/Applications/My App.app/Contents/MacOS/My App"))
        );
    }

    #[test]
    fn a_program_of_the_systems_own_is_found_in_the_systems_folders_only() {
        // A shell is in one of them on every machine these tests run on.
        let shell = system_program("sh").unwrap();
        assert!(
            SYSTEM_DIRS.iter().any(|dir| shell == format!("{dir}/sh")),
            "{shell}"
        );
        assert_eq!(system_program("no-such-program-of-the-system"), None);
        // Not by a path of the caller's choosing, and not by no name.
        assert_eq!(system_program("/tmp/sh"), None);
        assert_eq!(system_program("../bin/sh"), None);
        assert_eq!(system_program(""), None);
    }

    #[test]
    fn a_file_somebody_else_could_have_written_is_not_the_systems_own() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("elevate-own-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let planted = dir.join("secret-tool");
        std::fs::write(&planted, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&planted, std::fs::Permissions::from_mode(0o755)).unwrap();
        // It runs, and `which` would take it if its folder came first.
        assert!(is_executable(&planted));
        assert!(!is_roots_alone(&planted));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn quoting_survives_a_round_trip_through_sh() {
        for input in ["plain", "with space", "it's", "$(rm -rf /)", "a\nb", "«ü»"] {
            let script = format!("printf %s {}", shell_quote(input));
            let out = run_capture("/bin/sh", &["-c", &script], None).unwrap();
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                input,
                "quoting broke for {input:?}"
            );
        }
    }

    #[test]
    fn stdin_reaches_the_child() {
        let out = run_capture("/bin/cat", &[], Some(b"piped bytes")).unwrap();
        assert_eq!(out.stdout, b"piped bytes");
        assert_eq!(out.status, 0);
    }

    #[test]
    fn which_finds_a_real_binary_and_rejects_a_fake_one() {
        assert!(which("sh").is_some());
        assert!(which("definitely-not-a-real-binary-xyzzy").is_none());
    }

    #[test]
    fn flag_parsing() {
        let args: Vec<String> = ["--backend", "vault", "--no-verify"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        assert_eq!(flag_value(&args, "--backend").as_deref(), Some("vault"));
        assert_eq!(flag_value(&args, "--missing"), None);
        // a flag with nothing after it has no value
        assert_eq!(flag_value(&args, "--no-verify"), None);
    }

    #[test]
    fn appending_formats_in_place() {
        let mut out = String::from("a");
        append(&mut out, format_args!("{}{:>3}", "b", 7));
        assert_eq!(out, "ab  7");
    }

    /// Line by line, this has to agree with `BufRead::lines`, which it
    /// replaces in the server's loop.
    #[test]
    fn lines_are_read_the_way_the_standard_library_reads_them() {
        for input in [
            &b""[..],
            b"\n",
            b"one\n",
            b"one",
            b"one\ntwo\n",
            b"one\r\ntwo\r\n\r\nlast",
            b"\n\n",
            b"carriage\r",
            b"a\rb\n",
        ] {
            let expected: Vec<String> = input.lines().map(Result::unwrap).collect();
            // A reader that hands over two bytes at a time, so that a line and
            // its ending arrive in pieces.
            let mut reader = std::io::BufReader::with_capacity(2, input);
            let mut got = Vec::new();
            while let Some(line) = read_line(&mut reader).unwrap() {
                got.push(line);
            }
            assert_eq!(got, expected, "{:?}", String::from_utf8_lossy(input));
        }
    }

    #[test]
    fn a_line_that_is_not_text_is_an_error_and_the_next_one_is_still_there() {
        let mut reader = std::io::BufReader::new(&b"\xff\xfe\nfine\n"[..]);
        let error = read_line(&mut reader).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
        assert_eq!(error.to_string(), "stream did not contain valid UTF-8");
        assert_eq!(read_line(&mut reader).unwrap().as_deref(), Some("fine"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn this_process_is_found_in_its_own_group() {
        let me = nix::unistd::getpid().as_raw();
        let group = nix::unistd::getpgrp().as_raw();
        let found = identity_in_group(me, group).expect("this process exists");
        assert_eq!(found.euid, Some(nix::unistd::geteuid().as_raw()));
        assert_ne!(found.name, "");
        assert!(identity_in_group(me, group.wrapping_add(1)).is_none());
    }
}
