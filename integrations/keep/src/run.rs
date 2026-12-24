//! Running a command with secrets in its environment.
//!
//! Each secret goes in its item's variable (`GITHUB_TOKEN`), or, asked for
//! as a file, in a 0600 file under the runtime directory whose path is in
//! `GITHUB_TOKEN_FILE`, removed when the command ends. What the command
//! prints comes back scrubbed of every secret keep holds.

use crate::item::Item;
use crate::paths;
use crate::scrub::Scrubbers;
use boocode_sudo::secret::Secret;
use nix::sys::signal::{killpg, Signal};
use nix::unistd::Pid;
use std::io::Read as _;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The most output kept from a command; the rest is cut and said to be.
pub const MAX_OUTPUT: usize = 256 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the command is empty")]
    Empty,
    #[error("the command line cannot be read: {0}")]
    Words(String),
    #[error(
        "{name} may only be given to {allowed}, and this command runs {program}. \
         Only the person can widen that, with `keep edit {name}`."
    )]
    Program {
        name: String,
        allowed: String,
        program: String,
    },
    #[error("cannot start the command: {0}")]
    Spawn(std::io::Error),
    #[error("cannot write the secret's file: {0}")]
    File(std::io::Error),
}

/// How the secrets are handed over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    Env,
    File,
}

pub struct Job<'a> {
    pub command: &'a str,
    pub cwd: Option<&'a str>,
    pub timeout: Duration,
    pub hand: Hand,
}

#[derive(Debug)]
pub struct Outcome {
    pub exit_code: Option<i32>,
    pub output: String,
    pub timed_out: bool,
    pub truncated: bool,
    pub redactions: usize,
}

/// What actually runs: through bash, or, for a secret held to a list of
/// programs, the program itself with no shell in between.
fn command_for(job: &Job, items: &[&Item]) -> Result<Command, Error> {
    if job.command.trim().is_empty() {
        return Err(Error::Empty);
    }
    let held: Vec<&&Item> = items.iter().filter(|i| !i.programs.is_empty()).collect();
    if held.is_empty() {
        let mut cmd = Command::new("bash");
        cmd.arg("-c").arg(job.command);
        return Ok(cmd);
    }
    let words = shell_words::split(job.command).map_err(|e| Error::Words(e.to_string()))?;
    let (first, rest) = words.split_first().ok_or(Error::Empty)?;
    let program = std::path::Path::new(first)
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    for item in held {
        if !item.programs.contains(&program) {
            return Err(Error::Program {
                name: item.name.clone(),
                allowed: item.programs.join(", "),
                program,
            });
        }
    }
    let mut cmd = Command::new(first);
    cmd.args(rest);
    Ok(cmd)
}

/// Files made for this run, removed however it ends.
#[derive(Default)]
struct Handed {
    files: Vec<PathBuf>,
}

impl Drop for Handed {
    fn drop(&mut self) {
        for file in &self.files {
            // Overwrite before removing, so the value is not left in a page.
            if let Ok(meta) = std::fs::metadata(file) {
                let size = usize::try_from(meta.len()).unwrap_or(0);
                let _ = std::fs::write(file, vec![0u8; size]);
            }
            let _ = std::fs::remove_file(file);
        }
    }
}

fn hand_file(secret: &Secret, handed: &mut Handed) -> Result<PathBuf, Error> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let dir = paths::runtime_dir().join("files");
    paths::private_dir(&dir).map_err(Error::File)?;
    let id =
        crate::request::new_id().map_err(|e| Error::File(std::io::Error::other(e.to_string())))?;
    let path = dir.join(id);
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)
        .map_err(Error::File)?;
    handed.files.push(path.clone());
    file.write_all(secret.expose()).map_err(Error::File)?;
    Ok(path)
}

/// Run `job` with each item's secret handed over, and scrub what it says.
///
/// # Errors
///
/// When the command is not one the items allow, or cannot be started.
pub fn run(job: &Job, given: &[(&Item, &Secret)], scrub: &Scrubbers) -> Result<Outcome, Error> {
    let items: Vec<&Item> = given.iter().map(|(i, _)| *i).collect();
    let mut cmd = command_for(job, &items)?;
    let mut handed = Handed::default();
    for (item, secret) in given {
        let var = if item.env.is_empty() {
            crate::item::default_env(&item.name)
        } else {
            item.env.clone()
        };
        match job.hand {
            Hand::Env => {
                cmd.env(&var, std::ffi::OsStr::from_bytes(secret.expose()));
            }
            Hand::File => {
                cmd.env(format!("{var}_FILE"), hand_file(secret, &mut handed)?);
            }
        }
    }
    for (key, value) in boocode_sudo::harden::FOR_A_CHILD {
        cmd.env(key, value);
    }
    if let Some(dir) = job.cwd {
        cmd.current_dir(dir);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let child = cmd.spawn().map_err(Error::Spawn)?;
    let finished = wait(child, job.timeout);
    drop(handed);
    let (clean, redactions) = scrub.bytes(&finished.output);
    Ok(Outcome {
        exit_code: finished.code,
        output: String::from_utf8_lossy(&clean).into_owned(),
        timed_out: finished.timed_out,
        truncated: finished.truncated,
        redactions,
    })
}

struct Finished {
    code: Option<i32>,
    output: Vec<u8>,
    timed_out: bool,
    truncated: bool,
}

fn reader(
    stream: Option<impl std::io::Read + Send + 'static>,
) -> std::thread::JoinHandle<(Vec<u8>, bool)> {
    std::thread::spawn(move || {
        let Some(stream) = stream else {
            return (Vec::new(), false);
        };
        let mut kept = Vec::new();
        let limit = u64::try_from(MAX_OUTPUT).unwrap_or(u64::MAX);
        let mut taken = stream.take(limit.saturating_add(1));
        let _ = taken.read_to_end(&mut kept);
        let cut = kept.len() > MAX_OUTPUT;
        kept.truncate(MAX_OUTPUT);
        // Drain the rest so the command is not stopped by a full pipe.
        let _ = std::io::copy(&mut taken.into_inner(), &mut std::io::sink());
        (kept, cut)
    })
}

fn wait(mut child: Child, timeout: Duration) -> Finished {
    let out = reader(child.stdout.take());
    let err = reader(child.stderr.take());
    let started = Instant::now();
    let mut timed_out = false;
    let passes = timeout
        .as_millis()
        .checked_div(20)
        .unwrap_or(0)
        .saturating_add(1);
    let mut status = None;
    for _ in 0..passes {
        if let Ok(Some(done)) = child.try_wait() {
            status = Some(done);
            break;
        }
        if started.elapsed() >= timeout {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if status.is_none() {
        timed_out = true;
        if let Ok(pid) = i32::try_from(child.id()) {
            let _ = killpg(Pid::from_raw(pid), Signal::SIGKILL);
        }
        status = child.wait().ok();
    }
    let (mut output, cut_out) = out.join().unwrap_or_default();
    let (errors, cut_err) = err.join().unwrap_or_default();
    output.extend_from_slice(&errors);
    Finished {
        code: status.and_then(|s| s.code()),
        output,
        timed_out,
        truncated: cut_out || cut_err,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret(s: &str) -> Secret {
        Secret::new(&mut s.as_bytes().to_vec()).unwrap()
    }

    fn job(command: &str, hand: Hand) -> Job<'_> {
        Job {
            command,
            cwd: None,
            timeout: Duration::from_secs(10),
            hand,
        }
    }

    #[test]
    fn the_command_has_the_secret_and_its_output_does_not() {
        let item = Item::new("demo-token", "demo");
        let value = secret("tok-1234567890-abcdef");
        let scrub = Scrubbers::new([&value]);
        let done = run(
            &job(
                "test \"$DEMO_TOKEN\" = tok-1234567890-abcdef && echo match; echo \"$DEMO_TOKEN\"",
                Hand::Env,
            ),
            &[(&item, &value)],
            &scrub,
        )
        .unwrap();
        assert!(done.output.contains("match"), "{}", done.output);
        assert!(!done.output.contains("tok-1234567890"), "{}", done.output);
        assert_eq!(done.exit_code, Some(0));
        assert!(done.redactions >= 1);
    }

    #[test]
    fn a_file_is_handed_over_and_gone_afterwards() {
        let item = Item::new("demo-token", "demo");
        let value = secret("file-secret-0987654321");
        let scrub = Scrubbers::new([&value]);
        let done = run(
            &job(
                "cat \"$DEMO_TOKEN_FILE\" >/dev/null && echo \"$DEMO_TOKEN_FILE\"",
                Hand::File,
            ),
            &[(&item, &value)],
            &scrub,
        )
        .unwrap();
        let path = done.output.trim();
        assert!(path.contains("/files/"), "{path}");
        assert!(!std::path::Path::new(path).exists());
    }

    #[test]
    fn a_secret_held_to_programs_refuses_others() {
        let mut item = Item::new("gh-token", "gh");
        item.programs = vec!["true".into()];
        let value = secret("held-secret-123456");
        let scrub = Scrubbers::new([&value]);
        let refused = run(
            &job("bash -c 'echo $GH_TOKEN'", Hand::Env),
            &[(&item, &value)],
            &scrub,
        );
        assert!(matches!(refused, Err(Error::Program { .. })));
        let fine = run(&job("/usr/bin/true", Hand::Env), &[(&item, &value)], &scrub).unwrap();
        assert_eq!(fine.exit_code, Some(0));
    }

    #[test]
    fn a_command_that_runs_too_long_is_stopped() {
        let item = Item::new("t", "t");
        let value = secret("timeout-secret-1");
        let scrub = Scrubbers::new([&value]);
        let mut slow = job("sleep 30", Hand::Env);
        slow.timeout = Duration::from_millis(300);
        let done = run(&slow, &[(&item, &value)], &scrub).unwrap();
        assert!(done.timed_out);
    }
}
