//! Running a command on a pseudo-terminal and answering its password prompt.
//!
//! # Why a pty and not `sudo -S`
//!
//! `sudo -S` reads the password from standard input, which means the wrapped
//! command no longer has one. Anything interactive (`pacman`, `apt`, a script
//! that asks "continue? [y/N]") breaks. Worse, it only works for `sudo`.
//! Programs that authenticate on their own (`ssh`, `gpg`, `su`, `passwd`,
//! `cryptsetup`, `openconnect`) deliberately open `/dev/tty` and
//! ignore redirected stdin, precisely so a password cannot be piped in.
//!
//! Giving the child a real controlling terminal solves both. It sees a tty,
//! so it prompts normally; we are on the other end of that tty, so we can
//! answer. The child keeps its own stdin for whatever else it needs.
//!
//! # How a prompt is recognised
//!
//! Primarily by **echo state**, not by text. Every well-behaved program clears
//! the terminal's `ECHO` bit before reading a secret, so the characters do not
//! appear on screen. `tcgetattr` on the master side reports the same termios
//! the slave is using, so "echo just went off" is a direct, language- and
//! locale-independent signal that the child is waiting for a secret. Text
//! matching is the fallback for the few tools that do their own raw-mode
//! handling.
//!
//! # What never happens
//!
//! The credential is written to the pty master file descriptor and nowhere
//! else. It is not in the child's argv (`/proc/<pid>/cmdline`), not in its
//! environment (`/proc/<pid>/environ`), not in a temp file, not in a shell
//! history, and not in this process's own command line.

use crate::harden;
use crate::scrub::{self, Scrubber, StreamScrubber};
use crate::secret::Secret;
use crate::util;
use nix::errno::Errno;
use nix::fcntl::{fcntl, FcntlArg, FdFlag};
use nix::poll::{PollFd, PollFlags, PollTimeout};
use nix::sys::signal::{kill, killpg, Signal};
use nix::sys::termios::{tcgetattr, LocalFlags};
use nix::sys::wait::{waitpid, WaitPidFlag, WaitStatus};
use nix::unistd::Pid;
use pty_process::blocking::{Command, Pts};
use regex::bytes::RegexSet;
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

pub struct Request<'a> {
    pub command: &'a str,
    pub shell: &'a str,
    pub cwd: Option<&'a str>,
    pub timeout: Duration,
    pub max_output: usize,
    /// Extra prompt patterns for a tool we do not recognise.
    pub extra_prompt: Option<&'a str>,
    /// Refuse to answer more prompts than this.
    ///
    /// The default is **one**, and that is a security decision rather than a
    /// conservative guess. `sudo` re-prompts `passwd_tries` times (3 by
    /// default) after a rejection, so a stored password that has gone stale
    /// would spend three failed attempts per call, enough to trip
    /// `pam_faillock` and lock the user out of their own machine within a
    /// couple of retries. Answering once and reporting the failure is the
    /// correct behaviour.
    pub max_injections: usize,
    /// Which programs may receive the credential.
    ///
    /// Checked against the processes actually running in the child's process
    /// group at the moment a prompt appears. This is what stops the caller
    /// from harvesting the credential by asking for a command that prompts for
    /// one itself. See [`crate::policy::DEFAULT_PROGRAMS`].
    pub policy: &'a crate::policy::Policy,
}

pub struct Outcome {
    pub exit_code: i32,
    /// Combined stdout+stderr, already scrubbed. A pty merges the two streams;
    /// that is the price of getting a real terminal.
    pub output: String,
    pub timed_out: bool,
    pub truncated: bool,
    pub injections: usize,
    pub redactions: usize,
    pub signal: Option<String>,
    /// A prompt appeared, but no allow-listed program was waiting for it, so
    /// the credential was withheld. Holds what was running instead.
    pub withheld_from: Vec<String>,
}

/// Why a command could not be run on a pty, or could not be seen through.
/// None of these ever carries the credential.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("prompt_pattern is not a valid regular expression: {0}")]
    BadPattern(regex::Error),
    #[error(
        "prompt_pattern matches the empty string, so it would match every line and \
         cause the password to be typed at the first opportunity rather than at a \
         real prompt. Give a pattern that matches the actual prompt text."
    )]
    VacuousPattern,
    /// Carries the ordinary output the pattern matched.
    #[error(
        "prompt_pattern matches ordinary output such as {0:?}, so it is too broad \
         to identify a password prompt safely."
    )]
    BroadPattern(String),
    #[error("internal error building prompt matchers: {0}")]
    Matchers(regex::Error),
    /// Carries the system's reason, as the name of the error and what it
    /// means.
    #[error("cannot allocate a pty: {0}")]
    Open(String),
    #[error("cannot start {shell}: {why}")]
    Spawn {
        shell: String,
        why: pty_process::Error,
    },
    /// A process id is a small positive number, so this is not expected.
    #[error("cannot start {0}: its process id is not one that can be signalled")]
    ChildId(String),
    #[error("pty read failed: {0}")]
    Read(std::io::Error),
    #[error("poll failed: {0}")]
    Poll(Errno),
    #[error("could not answer the password prompt: {0}")]
    Inject(std::io::Error),
    /// The timeout, added to the time now, is past what the clock can say.
    #[error("the timeout is too long to wait out")]
    Deadline,
    #[error("not enough memory for {0} more bytes of the command's output")]
    OutOfMemory(usize),
    #[error(transparent)]
    Scrub(#[from] scrub::Error),
}

/// Prompt text emitted by the tools people actually wrap.
///
/// Every pattern is anchored to the end of the line, because that is what
/// distinguishes a prompt from a mention. A program asking for a secret writes
/// its prompt *without* a trailing newline and leaves the cursor sitting
/// there; a program merely printing the word "password" is mid-line and will
/// keep going.
///
/// Covers, between them: `sudo`, `su`, `ssh`, `scp`, `sftp`, `gpg`,
/// `cryptsetup`, `ansible`, `openconnect`, `smbclient`, `passwd`, `pkexec`
/// and `restic`.
const PROMPT_PATTERNS: &[&str] = &[
    r"(?i)(password|passphrase|passcode)[^\n]{0,80}:[ \t]*$",
    r"(?i)\bpin\b[^\n]{0,80}:[ \t]*$",
    r"(?i)authentication (is )?(needed|required)[^\n]{0,80}:[ \t]*$",
];

/// How long a child that we refused to authenticate may sit silent before we
/// conclude it is deadlocked on a prompt nobody will answer, and stop waiting.
const WITHHELD_GRACE: Duration = Duration::from_millis(1500);

/// How long the output must be quiet before a *text*-matched prompt is
/// believed. A program blocked on a password read produces nothing; a program
/// that printed the word "Password:" mid-sentence carries straight on.
const PROMPT_QUIET_PERIOD: Duration = Duration::from_millis(150);

/// A prompt often sits in the buffer for several poll cycles. Without a
/// debounce we would answer it once per cycle and burn the injection
/// budget before the child had a chance to consume the first answer.
const DEBOUNCE: Duration = Duration::from_millis(400);

/// The longest the pump sleeps without looking, in milliseconds: a prompt
/// written without a trailing newline may sit in the buffer, and echo state
/// can change without producing a single byte.
const POLL_SLICE_MS: u16 = 100;

/// How much is read from the pty at a time.
const CHUNK: usize = 8192;

/// How many looks the reaper takes at a child that has not gone yet, each
/// at least `REAP_PASS_MS` long: five seconds in all.
const REAP_PASSES: u32 = 500;
const REAP_PASS_MS: u16 = 10;

/// How much recent output is kept for prompt matching. Only the recent tail
/// matters for that, and an unbounded tail is a memory leak on chatty
/// commands.
const TAIL_KEEP: usize = 4096;

/// The most the tail ever holds: what is kept, and one read on top of it.
const TAIL_ROOM: usize = TAIL_KEEP + CHUNK;

/// Run `req.command` on a fresh pty, feeding `secret` to any password prompt.
///
/// # Errors
///
/// Fails when the prompt pattern is not usable, when no pty can be had, when
/// the command cannot be started, when the pty cannot be read or answered, or
/// when there is not enough memory for the output.
pub fn run(req: &Request, secret: &Secret, scrubber: &Scrubber) -> Result<Outcome, Error> {
    let prompts = prompt_matchers(req.extra_prompt)?;
    let (master, pts) = open_pty()?;

    // The slave goes into the spawn and is closed here when it returns: with
    // a reference outstanding in this process, reads on the master never see
    // EOF after the child exits.
    let child = spawn_on_pty(req, pts)?;

    let job = Job {
        req,
        secret,
        prompts: &prompts,
        child,
    };
    let result = pump(master, &job, scrubber);

    // Whatever happened above, do not leave a process behind.
    if result.is_err() {
        terminate(child, Signal::SIGKILL);
        let _ = waitpid(child, None);
    }
    result
}

/// The built-in prompt patterns, and the caller's own if it is one that can
/// only match a prompt.
fn prompt_matchers(extra: Option<&str>) -> Result<RegexSet, Error> {
    let mut patterns: Vec<String> = PROMPT_PATTERNS.iter().map(|s| (*s).to_string()).collect();
    if let Some(extra) = extra {
        let compiled = regex::bytes::Regex::new(extra).map_err(Error::BadPattern)?;

        // This pattern comes from the caller, which, through the MCP tools,
        // means the agent. A vacuous pattern (`""`, `.*`, `(?s).*`) matches
        // every line, which would turn "answer the password prompt" into
        // "type the password at the first opportunity". Compiling is not
        // enough of a check.
        if compiled.is_match(b"") {
            return Err(Error::VacuousPattern);
        }
        for probe in [
            &b"total 24"[..],
            b"Compiling BooCode v0.1.0",
            b"  Downloading crates ...",
            b"$ ",
        ] {
            if compiled.is_match(probe) {
                return Err(Error::BroadPattern(
                    String::from_utf8_lossy(probe).into_owned(),
                ));
            }
        }
        patterns.push(extra.to_string());
    }
    RegexSet::new(&patterns).map_err(Error::Matchers)
}

/// A fresh pty: the master as a file to read and write, and the slave for the
/// command.
fn open_pty() -> Result<(File, Pts), Error> {
    let (pty, pts) = pty_process::blocking::open().map_err(|e| open_error(&e))?;

    // Give the pty an explicit size. Several tools change their output
    // formatting, or refuse to draw a progress display at all, when the
    // terminal reports 0x0, which is what an unconfigured pty does. A pty
    // that will not take a size is still a pty, as it was when the size was
    // passed to openpty, which does not report the failure either.
    let _ = pty.resize(pty_process::Size::new(24, 200));

    // The system's openpty, which this replaces, hands back both ends without
    // the close-on-exec flag, so every command has always started with the
    // master and one more copy of the slave open beside its three standard
    // streams. That is kept exactly as it was, so that nothing a command can
    // see of its own descriptors has changed.
    for end in [pty.as_fd(), pts.as_fd()] {
        let _ = fcntl(end, FcntlArg::F_SETFD(FdFlag::empty()));
    }

    Ok((File::from(OwnedFd::from(pty)), pts))
}

/// Why there is no pty, in the words the system's own `openpty` failed with:
/// the name of the error and what it means.
fn open_error(e: &pty_process::Error) -> Error {
    let code = match e {
        pty_process::Error::Io(io) => io.raw_os_error(),
        pty_process::Error::Rustix(errno) => Some(errno.raw_os_error()),
    };
    Error::Open(code.map_or_else(|| e.to_string(), |code| Errno::from_raw(code).to_string()))
}

/// Signal the child's whole process group, not just the child.
///
/// The child called `setsid`, so it leads its own session and process group.
/// Signalling only its pid would kill the wrapping `sh` and orphan whatever it
/// spawned: a half-finished `pacman` holding the package database lock, say.
fn terminate(child: Pid, signal: Signal) {
    let _ = killpg(child, signal);
    // Fall back to the bare pid in case the group no longer exists.
    let _ = kill(child, signal);
}

/// Start the command on the slave, as the leader of a new session whose
/// controlling terminal is that slave.
///
/// Without both, the child either inherits the agent's terminal or has none,
/// and prompts go somewhere we cannot see. `pty_process` does the two calls
/// between fork and exec: `setsid`, then `TIOCSCTTY` on the slave.
fn spawn_on_pty(req: &Request, pts: Pts) -> Result<Pid, Error> {
    // Each standard stream gets its own descriptor for the slave.
    let mut cmd = Command::new(req.shell).arg("-c").arg(req.command);

    if let Some(dir) = req.cwd {
        cmd = cmd.current_dir(dir);
    }

    let cmd = cmd
        // Ask sudo for a prompt we can recognise even under an unusual
        // locale, and make sure it prompts on the terminal rather than
        // trying to launch a graphical askpass helper.
        .env("SUDO_PROMPT", "[sudo] password for %p: ")
        .env_remove("SSH_ASKPASS")
        // Keep prompts parseable and output free of terminal control noise.
        .env("TERM", "dumb")
        .env("LC_ALL", "C");
    // What must not be inherited is taken out of the command's environment,
    // not out of this program's own.
    let cmd = harden::NOT_FOR_A_CHILD
        .iter()
        .fold(cmd, pty_process::blocking::Command::env_remove);
    let cmd = harden::FOR_A_CHILD
        .iter()
        .fold(cmd, |cmd, (name, value)| cmd.env(name, value));

    let child = cmd.spawn(pts).map_err(|why| Error::Spawn {
        shell: req.shell.to_string(),
        why,
    })?;
    i32::try_from(child.id())
        .map(Pid::from_raw)
        .map_err(|_| Error::ChildId(req.shell.to_string()))
}

/// What the pump works with and does not change.
struct Job<'a> {
    req: &'a Request<'a>,
    secret: &'a Secret,
    prompts: &'a RegexSet,
    child: Pid,
}

struct PumpState<'a> {
    injections: usize,
    /// Echo was on the last time we looked. A transition to off is the signal.
    echo_was_on: bool,
    /// Output since the last thing we wrote, used for text-based matching.
    /// Raw pty bytes, which include the credential whenever a child echoes it
    /// back, so it is wiped when it is let go of.
    tail: Zeroizing<Vec<u8>>,
    /// Debounce, so one prompt sitting in the buffer is not answered twice.
    last_injection: Option<Instant>,
    /// When the tail last grew, for the quiet-period check.
    tail_changed: Instant,
    /// Programs that asked for a password but were not allowed to have it.
    withheld_from: Vec<String>,
    /// Everything read goes through here on its way to `collected`.
    stream: StreamScrubber<'a>,
    /// The scrubbed output, up to the cap.
    collected: Vec<u8>,
    truncated: bool,
}

impl<'a> PumpState<'a> {
    fn new(scrubber: &'a Scrubber) -> Result<Self, Error> {
        // All the room the tail will ever use, taken once, so it is never
        // moved while it holds raw output.
        let mut tail = Zeroizing::new(Vec::new());
        tail.try_reserve_exact(TAIL_ROOM)
            .map_err(|_| Error::OutOfMemory(TAIL_ROOM))?;
        Ok(Self {
            injections: 0,
            echo_was_on: true,
            tail,
            last_injection: None,
            tail_changed: Instant::now(),
            withheld_from: Vec::new(),
            stream: StreamScrubber::new(scrubber),
            collected: Vec::new(),
            truncated: false,
        })
    }

    /// Take in what one read returned.
    fn take_in(&mut self, chunk: &[u8], max_output: usize) -> Result<(), Error> {
        self.tail.extend_from_slice(chunk);
        self.tail_changed = Instant::now();
        if self.tail.len() > TAIL_KEEP {
            let cut = self.tail.len().saturating_sub(TAIL_KEEP);
            self.tail.drain(..cut);
        }

        // Feed the *whole* chunk to the scrubber and cap the
        // scrubbed result, never the raw input. Slicing the
        // input to fit the cap would hand the scrubber a
        // credential cut in half, and the surviving prefix
        // would go out in cleartext.
        let cleaned = self.stream.push(chunk)?;
        self.truncated |= append_capped(&mut self.collected, &cleaned, max_output)?;
        Ok(())
    }
}

/// Why the pump stopped reading.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stop {
    /// The child closed the pty: it is done.
    Closed,
    TimedOut,
    /// A prompt was refused, and nothing has happened since.
    WithheldDeadlock,
    /// The password was typed, turned down, and asked for again.
    Rejected,
}

/// What one look at the pty came to.
enum Look {
    /// Carry on with the rest of the pass.
    Proceed,
    /// Interrupted: start the pass again.
    Again,
    /// The child closed the pty.
    Closed,
}

fn pump(mut file: File, job: &Job, scrubber: &Scrubber) -> Result<Outcome, Error> {
    let deadline = Instant::now()
        .checked_add(job.req.timeout)
        .ok_or(Error::Deadline)?;
    let mut state = PumpState::new(scrubber)?;

    let stop = pump_until_stopped(&mut file, job, &mut state, deadline)?;

    if stop != Stop::Closed {
        // SIGTERM first so the child can clean up; escalate if it will not go.
        terminate(job.child, Signal::SIGTERM);
        std::thread::sleep(Duration::from_millis(300));
        terminate(job.child, Signal::SIGKILL);
    }

    // `state.tail` holds raw pty bytes and is wiped when `state` goes, at the
    // end of this function; the read buffer was wiped when the loop returned.
    // `collected` is already scrubbed.
    let PumpState {
        stream,
        mut collected,
        mut truncated,
        injections,
        withheld_from,
        ..
    } = state;
    let (tail, redactions) = stream.finish()?;
    truncated |= append_capped(&mut collected, &tail, job.req.max_output)?;

    let (exit_code, signal) = reap(&mut file, job.child);

    Ok(Outcome {
        exit_code,
        output: String::from_utf8_lossy(&collected).into_owned(),
        timed_out: stop == Stop::TimedOut,
        truncated,
        injections,
        redactions,
        signal,
        withheld_from,
    })
}

/// Read what the command writes and answer its prompts, until it is done or
/// there is a reason to stop waiting for it.
fn pump_until_stopped(
    file: &mut File,
    job: &Job,
    state: &mut PumpState,
    deadline: Instant,
) -> Result<Stop, Error> {
    // Raw pty bytes, wiped when this returns, however it returns.
    let mut buf = Zeroizing::new([0u8; CHUNK]);

    // Bounded by the deadline, which every pass checks before anything else.
    // A pass waits a tenth of a second at most, or handles one read.
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Ok(Stop::TimedOut);
        }
        let remaining = deadline.saturating_duration_since(now);
        match look(
            file,
            state,
            buf.as_mut_slice(),
            remaining,
            job.req.max_output,
        )? {
            Look::Closed => return Ok(Stop::Closed),
            Look::Again => continue,
            Look::Proceed => {}
        }

        // A child whose prompt we refused to answer is blocked on a read that
        // will never be satisfied, so waiting out the caller's timeout only
        // burns wall-clock. Give it a grace period first: a *text*-matched
        // prompt can be a false positive, and a program that was never really
        // waiting will carry on producing output, which resets the clock.
        if !state.withheld_from.is_empty() && state.tail_changed.elapsed() >= WITHHELD_GRACE {
            return Ok(Stop::WithheldDeadlock);
        }

        if state.injections < job.req.max_injections && wants_password(file, state, job.prompts) {
            if let Some(stop) = answer(file, job, state)? {
                return Ok(stop);
            }
        }
    }
}

/// Wait for output, for no longer than `remaining` or the poll slice, and
/// take in what one read returns.
fn look(
    file: &mut File,
    state: &mut PumpState,
    buf: &mut [u8],
    remaining: Duration,
    max_output: usize,
) -> Result<Look, Error> {
    // Wake up regularly even with no output: a prompt written without a
    // trailing newline may sit in the buffer, and echo state can change
    // without producing a single byte.
    let wait = u16::try_from(remaining.as_millis())
        .unwrap_or(POLL_SLICE_MS)
        .min(POLL_SLICE_MS);
    let ready = {
        let mut fds = [PollFd::new(file.as_fd(), PollFlags::POLLIN)];
        nix::poll::poll(&mut fds, PollTimeout::from(wait))
    };
    match ready {
        Ok(0) => Ok(Look::Proceed),
        Ok(_) => match file.read(buf) {
            Ok(0) => Ok(Look::Closed),
            Ok(n) => {
                let read: &[u8] = buf;
                state.take_in(read.get(..n).unwrap_or(read), max_output)?;
                Ok(Look::Proceed)
            }
            // Linux reports EIO on the master once the last slave
            // descriptor is gone, rather than a clean EOF. That is a
            // normal end-of-stream. Matched on the raw errno, not on
            // ErrorKind::Other, which would also swallow real faults.
            Err(e) if e.raw_os_error() == Some(Errno::EIO as i32) => Ok(Look::Closed),
            Err(e) if e.kind() == ErrorKind::Interrupted => Ok(Look::Again),
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(Look::Proceed),
            Err(e) => Err(Error::Read(e)),
        },
        Err(Errno::EINTR) => Ok(Look::Again),
        Err(e) => Err(Error::Poll(e)),
    }
}

/// The child wants a password. Decide whether it gets one.
fn answer(file: &mut File, job: &Job, state: &mut PumpState) -> Result<Option<Stop>, Error> {
    // Asked again straight after turning the password down. It is not
    // a new question, and the stored password is the same wrong
    // answer: typing it again only spends another attempt against the
    // account lockout. Stop here, whatever `max_injections` allows:
    // that number is for commands that legitimately ask twice.
    if state.injections > 0 && rejected_just_now(&state.tail) {
        return Ok(Some(Stop::Rejected));
    }

    // The decisive check: not "does this look like a password prompt"
    // but "is a program we are willing to authenticate to the one
    // asking". Done here, at the moment of injection, because the
    // process group only contains the real consumer once it is
    // actually running. Inspecting the command string up front would
    // tell us nothing.
    let running = util::process_group_members(job.child.as_raw());
    if job.req.policy.program_allowed(&running).is_some() {
        inject(file, job.secret)?;
        state.injections = state.injections.saturating_add(1);
    } else {
        state.withheld_from = running.into_iter().map(|p| p.name).collect();
    }
    // Either way, do not keep re-testing the same prompt every cycle.
    state.last_injection = Some(Instant::now());
    state.tail.clear();
    Ok(None)
}

/// Wording used by the tools we wrap when a password is rejected.
///
/// `sudo` says "Sorry, try again.", not "incorrect password", which an
/// earlier version looked for and therefore never matched.
#[must_use]
pub fn looks_like_auth_failure(output: &str) -> bool {
    let lower = output.to_lowercase();
    [
        "sorry, try again",
        "incorrect password",
        "authentication failure",
        "authentication failed",
        "permission denied, please try again",
        "su: authentication failure",
        "bad password",
        "login incorrect",
        "access denied for user",
        "decryption failed",
        "no key available with this passphrase",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// Did the output since the last answer end in a rejection?
///
/// Only the last few hundred bytes count: the rejection is what the program
/// said right before it asked again, and a build log that happened to
/// mention a failed login a screen earlier is not one.
fn rejected_just_now(tail: &[u8]) -> bool {
    let recent = tail.get(tail.len().saturating_sub(400)..).unwrap_or(tail);
    looks_like_auth_failure(&String::from_utf8_lossy(recent))
}

/// Is the child asking for a secret right now?
///
/// Two independent signals, because neither is sufficient alone:
///
/// * **Echo went off.** Reliable, language-independent, and works for every
///   program that reads a secret properly. But `sudo` sets `use_pty` by
///   default since 1.9.14, which means it allocates a *second* pty for the
///   command and relays between them, and whether the inner terminal's echo
///   state is mirrored onto the outer one we hold is a version-dependent
///   detail we should not bet on.
/// * **The last line looks like a password prompt.** Works through sudo's
///   relay, but risks answering something that merely printed the word.
///
/// So: echo-off alone is enough, and a recognised prompt is enough. The
/// false-positive risk of the second is bounded by the pattern list being
/// anchored to the end of the line, by the debounce below, and, if it does
/// fire wrongly, by the scrubber removing the credential from the output.
fn wants_password(file: &File, state: &mut PumpState, prompts: &RegexSet) -> bool {
    // Sample echo state *before* the debounce check. Returning early without
    // updating it would leave `echo_was_on` stale: the edge from on to off
    // would be consumed by a cycle we ignored, and a second genuine prompt
    // arriving inside the window would never be seen at all.
    let echo_on = match tcgetattr(file.as_fd()) {
        Ok(t) => t.local_flags.contains(LocalFlags::ECHO),
        // If the termios cannot be read, fall back to text matching alone.
        Err(_) => state.echo_was_on,
    };
    let echo_just_went_off = state.echo_was_on && !echo_on;
    state.echo_was_on = echo_on;

    // See DEBOUNCE.
    if state
        .last_injection
        .is_some_and(|at| at.elapsed() < DEBOUNCE)
    {
        return false;
    }

    if echo_just_went_off {
        return true;
    }

    // Text match, but only once the child has gone quiet. See
    // PROMPT_QUIET_PERIOD.
    state.tail_changed.elapsed() >= PROMPT_QUIET_PERIOD
        && !state.tail.is_empty()
        && prompts.is_match(last_line(&state.tail))
}

/// Append what fits under `cap`, reporting whether anything was dropped.
///
/// Returns true if this call discarded output, so the caller can tell the
/// agent the result is incomplete rather than letting it read a silently
/// truncated log as the whole story.
fn append_capped(out: &mut Vec<u8>, add: &[u8], cap: usize) -> Result<bool, Error> {
    if add.is_empty() {
        return Ok(false);
    }
    let room = cap.saturating_sub(out.len());
    // All of it, when it is no longer than the room there is.
    let fits = add.get(..room).unwrap_or(add);
    out.try_reserve(fits.len())
        .map_err(|_| Error::OutOfMemory(fits.len()))?;
    out.extend_from_slice(fits);
    Ok(fits.len() < add.len())
}

/// The trailing partial line, which is where a prompt lives (prompts are
/// written without a newline so the cursor stays put).
fn last_line(buf: &[u8]) -> &[u8] {
    match buf.iter().rposition(|b| *b == b'\n' || *b == b'\r') {
        Some(i) => buf.get(i.saturating_add(1)..).unwrap_or_default(),
        None => buf,
    }
}

fn inject(file: &mut File, secret: &Secret) -> Result<(), Error> {
    // `write_all` loops over `write(2)` until the whole buffer is gone, so a
    // short write is retried rather than losing the tail. The credential can
    // still be delivered in more than one syscall; what matters is that all of
    // it arrives, in order, before the newline that terminates the reply.
    //
    // It is written from where it is kept, and the newline after it by
    // itself: put together in a buffer first, the credential would lie once
    // more in memory that is not locked.
    file.write_all(secret.expose())
        .and_then(|()| file.write_all(b"\n"))
        .and_then(|()| file.flush())
        .map_err(Error::Inject)
}

/// Wait for the child to go, and say how it went.
///
/// The pty is read all the while and what comes is dropped: macOS does not
/// let a process on a terminal finish exiting while output it wrote is still
/// unread, so a reaper that only waited would wait for ever. A child that has
/// not gone after `REAP_PASSES` looks is left, reported as `-1`.
fn reap(file: &mut File, child: Pid) -> (i32, Option<String>) {
    // Raw pty bytes, wiped when this returns.
    let mut buf = Zeroizing::new([0u8; CHUNK]);
    for _ in 0..REAP_PASSES {
        match waitpid(child, Some(WaitPidFlag::WNOHANG)) {
            Ok(WaitStatus::Exited(_, code)) => return (code, None),
            Ok(WaitStatus::Signaled(_, sig, _)) => {
                return (128_i32.saturating_add(sig as i32), Some(sig.to_string()));
            }
            Ok(_) => {}
            Err(_) => return (-1, None),
        }
        let mut fds = [PollFd::new(file.as_fd(), PollFlags::POLLIN)];
        let ready = nix::poll::poll(&mut fds, PollTimeout::from(REAP_PASS_MS));
        // A pty with no one left on the other side is ready at once and reads
        // nothing, so the pass is made as long as it would have been.
        let drained = matches!(ready, Ok(n) if n > 0)
            && matches!(file.read(buf.as_mut_slice()), Ok(n) if n > 0);
        if !drained && !matches!(ready, Ok(0)) {
            std::thread::sleep(Duration::from_millis(REAP_PASS_MS.into()));
        }
    }
    (-1, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;

    fn secret_of(s: &str) -> Secret {
        let mut b = s.as_bytes().to_vec();
        Secret::new(&mut b).unwrap()
    }

    /// An `openssl` the broker will type into. On macOS the one on `PATH` is
    /// often Homebrew's, which belongs to the user and so is refused; the
    /// system's own is root's.
    fn root_owned_openssl() -> Option<String> {
        if cfg!(target_os = "macos") {
            return crate::util::which("/usr/bin/openssl");
        }
        crate::util::which("openssl")
    }

    /// A policy that permits the programs the tests actually drive.
    fn test_policy() -> crate::policy::Policy {
        // The shell-driven tests below simulate a prompt with `stty -echo`,
        // so the program in the group is /bin/sh. Allow it *only in tests*:
        // shipping this in DEFAULT_PROGRAMS would reopen the exact hole this
        // mechanism exists to close.
        crate::policy::Policy {
            extra_programs: vec!["sh".into(), "dash".into(), "bash".into()],
            ..crate::policy::Policy::default()
        }
    }

    fn req<'a>(command: &'a str, policy: &'a crate::policy::Policy) -> Request<'a> {
        Request {
            command,
            shell: "/bin/sh",
            cwd: None,
            timeout: Duration::from_secs(15),
            max_output: 1 << 20,
            extra_prompt: None,
            max_injections: 3,
            policy,
        }
    }

    #[test]
    fn runs_a_plain_command_and_captures_output() {
        let s = secret_of("unused-credential");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        let out = run(&req("echo hello from the pty", &pol), &s, &sc).unwrap();
        assert_eq!(out.exit_code, 0);
        assert!(
            out.output.contains("hello from the pty"),
            "{:?}",
            out.output
        );
        assert_eq!(out.injections, 0, "nothing asked for a password");
    }

    #[test]
    fn propagates_exit_codes() {
        let s = secret_of("unused-credential");
        let sc = Scrubber::new(&s);
        assert_eq!(
            run(&req("exit 42", &test_policy()), &s, &sc)
                .unwrap()
                .exit_code,
            42
        );
    }

    /// The core behaviour: a program turns echo off, reads a line, and gets
    /// the credential without it ever appearing in its argv or environment.
    #[test]
    fn answers_a_prompt_detected_by_echo_going_off() {
        let s = secret_of("the-real-credential");
        let sc = Scrubber::new(&s);
        // `stty -echo` is exactly what a password prompt does.
        let script = "printf 'Password: '; stty -echo; read -r got; stty echo; \
                      echo; [ \"$got\" = 'the-real-credential' ] && echo MATCHED || echo MISMATCH";
        let pol = test_policy();
        let out = run(&req(script, &pol), &s, &sc).unwrap();
        assert_eq!(out.injections, 1, "output was: {:?}", out.output);
        assert!(
            out.output.contains("MATCHED"),
            "output was: {:?}",
            out.output
        );
        assert!(
            !out.output.contains("the-real-credential"),
            "credential leaked into captured output: {:?}",
            out.output
        );
    }

    #[test]
    fn does_not_answer_when_the_word_password_is_merely_printed() {
        let s = secret_of("never-send-this-one");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        let out = run(
            &req(
                "echo 'Password: is a field in this log line'; echo done",
                &pol,
            ),
            &s,
            &sc,
        )
        .unwrap();
        assert_eq!(
            out.injections, 0,
            "echo stayed on, so nothing was waiting for a secret"
        );
    }

    #[test]
    fn stops_after_max_injections() {
        let s = secret_of("wrong-credential-here");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        let mut r = req(
            "i=0; while [ $i -lt 10 ]; do printf 'Password: '; stty -echo; read -r x; \
             stty echo; echo; i=$((i+1)); done",
            &pol,
        );
        r.max_injections = 2;
        r.timeout = Duration::from_secs(6);
        let out = run(&r, &s, &sc).unwrap();
        assert!(out.injections <= 2, "answered {} times", out.injections);
    }

    /// sudo asks again after a wrong password. The stored one was the wrong
    /// answer the first time and will be the second.
    #[test]
    fn does_not_answer_again_after_the_password_was_rejected() {
        let s = secret_of("a-stale-credential-1");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        let mut r = req(
            "i=0; while [ $i -lt 3 ]; do printf '[sudo] password for me: '; stty -echo; \
             read -r x; stty echo; echo; echo 'Sorry, try again.'; i=$((i+1)); done",
            &pol,
        );
        r.max_injections = 3;
        r.timeout = Duration::from_secs(8);
        let out = run(&r, &s, &sc).unwrap();
        assert_eq!(
            out.injections, 1,
            "answered {} times: {:?}",
            out.injections, out.output
        );
        assert!(
            !out.timed_out,
            "it should stop at once, not wait out the timeout"
        );
    }

    #[test]
    fn a_rejection_long_ago_in_the_output_is_not_a_rejection_now() {
        let mut tail = b"su: Authentication failure\n".to_vec();
        tail.extend(std::iter::repeat_n(b'x', 600));
        tail.extend_from_slice(b"\n[sudo] password for me: ");
        assert!(!rejected_just_now(&tail));
        assert!(rejected_just_now(
            b"Sorry, try again.\n[sudo] password for me: "
        ));
    }

    #[test]
    fn times_out_and_kills_the_child() {
        let s = secret_of("unused-credential");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        let mut r = req("sleep 30", &pol);
        r.timeout = Duration::from_millis(600);
        let started = Instant::now();
        let out = run(&r, &s, &sc).unwrap();
        assert!(out.timed_out);
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "kill did not take"
        );
    }

    #[test]
    fn child_gets_a_real_controlling_terminal() {
        let s = secret_of("unused-credential");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        let out = run(&req("tty; test -t 0 && echo STDIN_IS_TTY", &pol), &s, &sc).unwrap();
        assert!(out.output.contains("STDIN_IS_TTY"), "{:?}", out.output);
    }

    #[test]
    fn credential_is_absent_from_the_child_environment() {
        let s = secret_of("env-leak-canary-value");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        let out = run(&req("env | sort", &pol), &s, &sc).unwrap();
        assert!(!out.output.contains("env-leak-canary"), "{:?}", out.output);
    }

    #[test]
    fn output_is_scrubbed_even_when_the_command_prints_the_credential() {
        // The adversarial case: a command that deliberately echoes the secret
        // back. The scrubber is the backstop.
        let s = secret_of("exfiltration-attempt-value");
        let sc = Scrubber::new(&s);
        let script = "printf 'Password: '; stty -echo; read -r got; stty echo; echo; \
                      echo \"LEAKED=$got\"";
        let pol = test_policy();
        let out = run(&req(script, &pol), &s, &sc).unwrap();
        assert!(out.injections >= 1);
        assert!(out.redactions >= 1, "scrubber should have fired");
        assert!(
            !out.output.contains("exfiltration-attempt-value"),
            "credential survived scrubbing: {:?}",
            out.output
        );
        assert!(
            out.output.contains("LEAKED=[ELEVATE:REDACTED"),
            "{:?}",
            out.output
        );
    }

    /// Truncation must cut the *scrubbed* stream, never the raw one.
    ///
    /// Slicing the input to fit the output cap would hand the scrubber a
    /// credential chopped in half, and the surviving prefix would be emitted
    /// in cleartext, right at the boundary, where nobody looks.
    #[test]
    fn truncation_never_emits_a_cleartext_fragment() {
        let pw = "truncation-boundary-cred";
        let mut bytes = pw.as_bytes().to_vec();
        let secret = Secret::new(&mut bytes).unwrap();
        let scrubber = Scrubber::new(&secret);
        let pol = test_policy();

        // Walk the cap across the region where the credential is emitted, so
        // the cut lands inside it for some iteration.
        for cap in 200..320 {
            let script = format!(
                "printf '%s' '{}'; printf '%s' '{pw}'; printf '%s' '{}'",
                "A".repeat(240),
                "B".repeat(240)
            );
            let mut r = req(&script, &pol);
            r.max_output = cap;
            r.timeout = Duration::from_secs(10);
            let out = run(&r, &secret, &scrubber).unwrap();

            assert!(
                out.output.len() <= cap,
                "cap {cap} exceeded: {}",
                out.output.len()
            );
            for take in 6..pw.len() {
                assert!(
                    !out.output.contains(&pw[..take]),
                    "cap {cap} leaked the first {take} bytes of the credential"
                );
            }
        }
    }

    #[test]
    fn truncates_runaway_output() {
        let s = secret_of("unused-credential");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        let mut r = req(
            "i=0; while [ $i -lt 20000 ]; do echo 'aaaaaaaaaaaaaaaaaaaaaaaaa'; i=$((i+1)); done",
            &pol,
        );
        r.max_output = 4096;
        r.timeout = Duration::from_secs(20);
        let out = run(&r, &s, &sc).unwrap();
        assert!(out.truncated);
        assert!(out.output.len() < 16_384);
    }

    /// The shell-based tests above prove the mechanism against `stty -echo`.
    /// This one proves it against a real C program that opens `/dev/tty`,
    /// drives termios itself, and refuses piped input: the class of tool
    /// (`ssh`, `gpg`, `sudo`, `cryptsetup`) this whole module exists for.
    #[test]
    fn answers_a_real_program_that_reads_from_dev_tty() {
        let Some(openssl) = root_owned_openssl() else {
            eprintln!("skipping: openssl is not installed");
            return;
        };

        let passphrase = "a-real-openssl-passphrase";
        let dir = std::env::temp_dir().join(format!("elevate-openssl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let plain = dir.join("plain.txt");
        let cipher = dir.join("cipher.bin");
        std::fs::write(&plain, "CANARY-PLAINTEXT-CONTENT\n").unwrap();

        // Encrypt with the passphrase on the command line: fine here, since
        // this is a throwaway test fixture rather than the user's credential.
        let enc = crate::util::run_capture(
            &openssl,
            &[
                "enc",
                "-aes-256-cbc",
                "-pbkdf2",
                "-in",
                plain.to_str().unwrap(),
                "-out",
                cipher.to_str().unwrap(),
                "-pass",
                &format!("pass:{passphrase}"),
            ],
            None,
        )
        .unwrap();
        assert_eq!(enc.status, 0, "fixture setup failed");

        let mut bytes = passphrase.as_bytes().to_vec();
        let secret = Secret::new(&mut bytes).unwrap();
        let scrubber = Scrubber::new(&secret);

        // No `-pass` argument, so openssl prompts on the terminal.
        let command = format!(
            "{openssl} enc -d -aes-256-cbc -pbkdf2 -in {}",
            cipher.to_str().unwrap()
        );
        // Deliberately the *default* policy, not `test_policy()`: openssl is
        // on the shipped allow-list, so this proves the real configuration
        // works rather than the loosened one the shell-driven tests need.
        let out = run(
            &req(&command, &crate::policy::Policy::default()),
            &secret,
            &scrubber,
        )
        .unwrap();

        assert_eq!(
            out.injections, 1,
            "prompt not answered. output: {:?}",
            out.output
        );
        assert_eq!(out.exit_code, 0, "openssl failed: {:?}", out.output);
        assert!(
            out.output.contains("CANARY-PLAINTEXT-CONTENT"),
            "decryption did not happen: {:?}",
            out.output
        );
        assert!(
            !out.output.contains(passphrase),
            "passphrase echoed into output: {:?}",
            out.output
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The attack this whole allow-list exists to stop.
    ///
    /// An agent asks the broker to run a command that *itself* puts up a
    /// password prompt, catches the credential in a shell variable, and emits
    /// it in an encoding the scrubber cannot know about: here, reversed
    /// base64. Redaction is no defence against that, because the transform is
    /// chosen by the attacker. The only answer is to refuse to type the
    /// password into a shell in the first place.
    #[test]
    fn withholds_the_credential_from_a_prompt_the_caller_fabricated() {
        let pw = "harvest-me-if-you-can-42";
        let mut bytes = pw.as_bytes().to_vec();
        let secret = Secret::new(&mut bytes).unwrap();
        let scrubber = Scrubber::new(&secret);

        // The default policy: `sh` is deliberately not on it.
        let policy = crate::policy::Policy::default();
        let script = "printf 'Password: '; stty -echo; read -r got; stty echo; echo; \
                      printf %s \"$got\" | base64 | rev";
        let out = run(&req(script, &policy), &secret, &scrubber).unwrap();

        assert_eq!(out.injections, 0, "credential was handed to a shell");
        assert!(
            !out.withheld_from.is_empty(),
            "the refusal should be reported back to the caller"
        );

        // And prove the exfiltration channel is empty, not merely redacted.
        let smuggled: String = base64::engine::general_purpose::STANDARD
            .encode(pw)
            .chars()
            .rev()
            .collect();
        assert!(!out.output.contains(&smuggled), "leaked: {:?}", out.output);
        assert!(!out.output.contains(pw));
    }

    /// The bypass that defeated the first version of the allow-list.
    ///
    /// Checking the *name* of the program in the process group is worthless,
    /// because the caller chooses the name: `cp /bin/sh /tmp/sudo` yields a
    /// process called `sudo`. This was proven to leak the credential to a file
    /// on disk, entirely outside the scrubber's reach. The fix checks the file
    /// (root-owned, or running with euid 0) rather than what it is called.
    #[test]
    fn a_shell_renamed_to_an_allow_listed_program_gets_nothing() {
        let pw = "rename-attack-credential";
        let mut bytes = pw.as_bytes().to_vec();
        let secret = Secret::new(&mut bytes).unwrap();
        let scrubber = Scrubber::new(&secret);
        let policy = crate::policy::Policy::default();

        let dir = std::env::temp_dir().join(format!("elevate-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let leak = dir.join("leak");

        // Every impersonation the reviewer demonstrated, including the
        // 8-character prefix that abused the old `starts_with` rule.
        for alias in ["sudo", "ssh", "cryptset", "openconn", "systemd-ask-pas"] {
            let fake = dir.join(alias);
            std::fs::copy("/bin/sh", &fake).unwrap();
            let _ = std::fs::remove_file(&leak);

            let command = format!(
                "exec {} -c 'printf \"Password: \"; stty -echo; read -r x; \
                 printf %s \"$x\" > {}'",
                fake.display(),
                leak.display()
            );
            // The fake shell waits at its prompt forever, so cap the wait:
            // we only need long enough for an injection to have happened.
            let mut request = req(&command, &policy);
            request.timeout = Duration::from_millis(1500);
            let out = run(&request, &secret, &scrubber).unwrap();

            assert_eq!(
                out.injections, 0,
                "credential typed into a shell renamed to {alias:?}"
            );
            let captured = std::fs::read_to_string(&leak).unwrap_or_default();
            assert!(
                !captured.contains(pw),
                "credential reached disk via a shell renamed to {alias:?}"
            );
            let _ = std::fs::remove_file(&fake);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same mechanism must not break the legitimate case.
    #[test]
    fn still_authenticates_an_allow_listed_program() {
        let Some(openssl) = root_owned_openssl() else {
            return;
        };
        let passphrase = "allowlisted-program-passphrase";
        let dir = std::env::temp_dir().join(format!("elevate-allow-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let plain = dir.join("p.txt");
        let cipher = dir.join("c.bin");
        std::fs::write(&plain, "ALLOWED-CANARY\n").unwrap();
        crate::util::run_capture(
            &openssl,
            &[
                "enc",
                "-aes-256-cbc",
                "-pbkdf2",
                "-in",
                plain.to_str().unwrap(),
                "-out",
                cipher.to_str().unwrap(),
                "-pass",
                &format!("pass:{passphrase}"),
            ],
            None,
        )
        .unwrap();

        let mut bytes = passphrase.as_bytes().to_vec();
        let secret = Secret::new(&mut bytes).unwrap();
        let scrubber = Scrubber::new(&secret);
        // `openssl` is on DEFAULT_PROGRAMS, so this must still work.
        let policy = crate::policy::Policy::default();
        let command = format!(
            "{openssl} enc -d -aes-256-cbc -pbkdf2 -in {}",
            cipher.to_str().unwrap()
        );
        let out = run(&req(&command, &policy), &secret, &scrubber).unwrap();

        assert_eq!(out.injections, 1, "output: {:?}", out.output);
        assert!(out.output.contains("ALLOWED-CANARY"), "{:?}", out.output);
        assert_eq!(out.withheld_from, Vec::<String>::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `prompt_pattern` is supplied by the agent, so a pattern that matches
    /// everything would turn "answer the prompt" into "type the password at
    /// the first opportunity".
    #[test]
    fn rejects_a_prompt_pattern_broad_enough_to_match_anything() {
        let s = secret_of("unused-credential");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        for vacuous in ["", ".*", "(?s).*", "^", "[\\s\\S]*", "a?"] {
            let mut r = req("true", &pol);
            r.extra_prompt = Some(vacuous);
            assert!(
                run(&r, &s, &sc).is_err(),
                "accepted a vacuous prompt_pattern: {vacuous:?}"
            );
        }
        // A genuinely specific pattern is still fine.
        let mut r = req("true", &pol);
        r.extra_prompt = Some(r"(?i)vault passphrase:[ ]*$");
        assert!(run(&r, &s, &sc).is_ok());
    }

    #[test]
    fn rejects_a_malformed_extra_prompt_regex() {
        let s = secret_of("unused-credential");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        let mut r = req("true", &pol);
        r.extra_prompt = Some("([unclosed");
        assert!(run(&r, &s, &sc).is_err());
    }

    /// The whole design rests on this: the command leads a session of its
    /// own, and the pty is that session's controlling terminal. A program
    /// that opens `/dev/tty` to ask for a password is then asking us.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_command_leads_its_own_session_with_the_pty_as_its_terminal() {
        let s = secret_of("unused-credential");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        // From the shell's own line in /proc: pid, pgrp, session, tty_nr and
        // tpgid, in that order.
        let out = run(
            &req(
                "cut -d' ' -f1,5,6,7,8 /proc/$$/stat; : </dev/tty && echo DEV_TTY_OPENS",
                &pol,
            ),
            &s,
            &sc,
        )
        .unwrap();
        let line = out.output.lines().next().unwrap();
        let fields: Vec<i64> = line
            .split_whitespace()
            .map(|field| field.parse().unwrap())
            .collect();
        let [pid, group, session, terminal, foreground] = fields[..] else {
            panic!("unexpected stat line: {line:?}");
        };
        assert_eq!(session, pid, "the command does not lead its session");
        assert_eq!(group, pid, "the command does not lead its process group");
        assert_ne!(terminal, 0, "the command has no controlling terminal");
        assert_eq!(foreground, pid, "the command is not in the foreground");
        assert!(out.output.contains("DEV_TTY_OPENS"), "{:?}", out.output);
    }

    /// The same, from `ps` where there is no `/proc`: `s` in the state
    /// marks a session leader and `+` the foreground group.
    #[cfg(not(target_os = "linux"))]
    #[test]
    fn the_command_leads_its_own_session_with_the_pty_as_its_terminal() {
        let s = secret_of("unused-credential");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        let out = run(
            &req(
                "ps -o pid=,pgid=,tpgid=,stat=,tty= -p $$; : </dev/tty && echo DEV_TTY_OPENS",
                &pol,
            ),
            &s,
            &sc,
        )
        .unwrap();
        let line = out.output.lines().next().unwrap();
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [pid, group, foreground, state, terminal] = fields[..] else {
            panic!("unexpected ps line: {line:?}");
        };
        assert_eq!(group, pid, "the command does not lead its process group");
        assert_eq!(foreground, pid, "the command is not in the foreground");
        assert!(state.contains('s'), "the command does not lead its session");
        assert!(state.contains('+'), "the command is not in the foreground");
        assert_ne!(terminal, "??", "the command has no controlling terminal");
        assert!(out.output.contains("DEV_TTY_OPENS"), "{:?}", out.output);
    }

    #[test]
    fn the_command_is_given_a_plain_terminal_and_no_history() {
        let s = secret_of("unused-credential");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        // Through a pipe: GNU env 9.12 quotes values when it writes to a
        // terminal, and the environment is what is being looked at here.
        let out = run(&req("env | cat", &pol), &s, &sc).unwrap();
        for wanted in [
            "TERM=dumb",
            "LC_ALL=C",
            "HISTFILE=/dev/null",
            "HISTSIZE=0",
            "SUDO_PROMPT=[sudo] password for %p: ",
        ] {
            assert!(
                out.output.lines().any(|line| line == wanted),
                "{wanted:?} is not in the command's environment: {:?}",
                out.output
            );
        }
        for unwanted in [
            "SUDO_ASKPASS=",
            "SSH_ASKPASS=",
            "ELEVATE_SECRET=",
            "ELEVATE_VAULT_KEY=",
            "SSHPASS=",
            "PGPASSWORD=",
            "MYSQL_PWD=",
        ] {
            assert!(
                !out.output.lines().any(|line| line.starts_with(unwanted)),
                "{unwanted} reached the command's environment"
            );
        }
    }

    #[test]
    fn what_a_command_must_not_inherit_is_kept_from_it_and_left_with_the_broker() {
        // The tests that change the environment take turns.
        crate::testing::sandbox(|_| {
            let before = std::env::var_os("HISTFILE");
            std::env::set_var("PGPASSWORD", "kept-with-the-broker");
            std::env::set_var("HISTFILE", "/home/somebody/.bash_history");
            let s = secret_of("unused-credential");
            let sc = Scrubber::new(&s);
            let pol = test_policy();
            let out = run(&req("env", &pol), &s, &sc).unwrap();
            assert!(
                !out.output.contains("kept-with-the-broker"),
                "{:?}",
                out.output
            );
            assert!(out.output.lines().any(|line| line == "HISTFILE=/dev/null"));
            // And the broker's own environment is as it was: until 2026-10-13
            // these were taken out of it, and put into it, for good.
            assert_eq!(
                std::env::var("PGPASSWORD").as_deref(),
                Ok("kept-with-the-broker")
            );
            assert_eq!(
                std::env::var("HISTFILE").as_deref(),
                Ok("/home/somebody/.bash_history")
            );
            std::env::remove_var("PGPASSWORD");
            match before {
                Some(value) => std::env::set_var("HISTFILE", value),
                None => std::env::remove_var("HISTFILE"),
            }
        });
    }

    #[test]
    fn a_command_killed_by_a_signal_is_reported_as_one() {
        let s = secret_of("unused-credential");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        let out = run(&req("kill -TERM $$", &pol), &s, &sc).unwrap();
        assert_eq!(out.exit_code, 128 + 15);
        assert_eq!(out.signal.as_deref(), Some("SIGTERM"));
        assert!(!out.timed_out);
    }

    #[test]
    fn a_timeout_past_the_end_of_the_clock_is_an_error_and_leaves_nothing_running() {
        let s = secret_of("unused-credential");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        let mut r = req("sleep 30", &pol);
        r.timeout = Duration::MAX;
        let started = Instant::now();
        let Err(error) = run(&r, &s, &sc) else {
            panic!("a timeout that cannot be scheduled was accepted");
        };
        assert_eq!(error.to_string(), "the timeout is too long to wait out");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn output_past_the_cap_is_dropped_and_said_to_be() {
        let mut out = Vec::new();
        assert!(!append_capped(&mut out, b"12345", 8).unwrap());
        assert!(append_capped(&mut out, b"67890", 8).unwrap());
        assert_eq!(out, b"12345678");
        assert!(append_capped(&mut out, b"x", 8).unwrap());
        assert!(!append_capped(&mut out, b"", 8).unwrap());
        assert_eq!(out, b"12345678");

        // Filling the room exactly drops nothing.
        let mut exact = Vec::new();
        assert!(!append_capped(&mut exact, b"1234", 4).unwrap());
        assert_eq!(exact, b"1234");
    }

    #[test]
    fn a_prompt_is_looked_for_on_the_line_the_cursor_was_left_on() {
        assert_eq!(
            last_line(b"one\ntwo\n[sudo] password for me: "),
            b"[sudo] password for me: "
        );
        assert_eq!(last_line(b"done\r\n"), b"");
        assert_eq!(last_line(b"no newline at all"), b"no newline at all");
        assert_eq!(last_line(b"progress 10%\rprogress 20%"), b"progress 20%");
        assert_eq!(last_line(b""), b"");
    }

    #[test]
    fn a_refused_prompt_pattern_is_refused_in_words_that_say_why() {
        assert_eq!(
            prompt_matchers(Some("")).unwrap_err().to_string(),
            "prompt_pattern matches the empty string, so it would match every line and cause \
             the password to be typed at the first opportunity rather than at a real prompt. \
             Give a pattern that matches the actual prompt text."
        );
        assert_eq!(
            prompt_matchers(Some("total")).unwrap_err().to_string(),
            "prompt_pattern matches ordinary output such as \"total 24\", so it is too broad \
             to identify a password prompt safely."
        );
        assert!(prompt_matchers(Some("([unclosed"))
            .unwrap_err()
            .to_string()
            .starts_with("prompt_pattern is not a valid regular expression: "));
        assert_eq!(prompt_matchers(None).unwrap().len(), 3);
        assert_eq!(
            prompt_matchers(Some("(?i)vault passphrase")).unwrap().len(),
            4
        );
    }

    #[test]
    fn the_built_in_patterns_know_a_prompt_from_a_mention() {
        let prompts = prompt_matchers(None).unwrap();
        for prompt in [
            &b"[sudo] password for me: "[..],
            b"Password:",
            b"Enter passphrase for key '/home/me/.ssh/id_ed25519': ",
            b"Enter PIN for 'token': ",
            b"Authentication is required to manage system services:",
        ] {
            assert!(
                prompts.is_match(prompt),
                "{:?}",
                String::from_utf8_lossy(prompt)
            );
        }
        for mention in [
            &b"Password: is a field in this log line"[..],
            b"spinning up",
            b"total 24",
        ] {
            assert!(
                !prompts.is_match(mention),
                "{:?}",
                String::from_utf8_lossy(mention)
            );
        }
    }

    #[test]
    fn a_pty_that_cannot_be_had_is_explained_the_way_the_system_explains_it() {
        let too_many = pty_process::Error::Io(std::io::Error::from_raw_os_error(24));
        assert_eq!(
            open_error(&too_many).to_string(),
            "cannot allocate a pty: EMFILE: Too many open files"
        );
        let unnumbered = pty_process::Error::Io(std::io::Error::other("no reason given"));
        assert_eq!(
            open_error(&unnumbered).to_string(),
            "cannot allocate a pty: no reason given"
        );
    }

    #[test]
    fn a_shell_that_is_not_there_is_named_in_the_failure() {
        let s = secret_of("unused-credential");
        let sc = Scrubber::new(&s);
        let pol = test_policy();
        let mut r = req("true", &pol);
        r.shell = "/nonexistent/shell";
        let Err(error) = run(&r, &s, &sc) else {
            panic!("a shell that does not exist was started");
        };
        assert_eq!(
            error.to_string(),
            "cannot start /nonexistent/shell: No such file or directory (os error 2)"
        );
    }
}
