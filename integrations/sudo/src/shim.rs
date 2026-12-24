//! Plain `sudo`, for an agent that types it.
//!
//! BooCode puts a `sudo` of its own first on its agents' `PATH`. It comes
//! here: the policy is asked, then whoever has to say yes, and only then does
//! the system's own sudo get the password, on a pipe. The command keeps the
//! caller's own standard input, and its output goes back through the scrubber.
//!
//! sudo remembers a sign-in for a while. The script that starts this gives it
//! a session without a terminal, and there sudo ties what it remembers to the
//! one process that asked: this one. Nothing else the agent runs can use it,
//! and it is thrown away at the end all the same.

use crate::config::Config;
use crate::mcp::Caller;
use crate::policy::{Decision, Refused};
use crate::scrub::{Scrubber, StreamScrubber};
use crate::secret::Secret;
use crate::{audit, config, harden, store, util};
use std::io::{Read, Write};
use std::os::unix::process::ExitStatusExt as _;
use std::process::{Command, ExitStatus, Stdio};

/// How much of the output is passed on at a time.
const CHUNK: usize = 16 * 1024;

/// The options of sudo that take the next word as their value.
const VALUED: &str = "CDRTUghprtu";

/// What the audit log says the reason was: a shell gives none.
const REASON: &str = "plain sudo in the agent's own shell";

/// Why the command did not run.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "BooCode supplies the password itself, so `sudo -S` has nothing to read. Run the same \
         command as plain `sudo`, and never handle the password yourself."
    )]
    OnStdin,
    #[error("this system has no sudo")]
    Missing,
    #[error("a password is required")]
    NotSaved,
    #[error("BooCode refused this command.\n\n{0}")]
    Refused(Refused),
    #[error("{0}")]
    Declined(String),
    #[error("the saved password was rejected")]
    Rejected,
    #[error(transparent)]
    Config(#[from] config::Error),
    #[error(transparent)]
    Store(#[from] store::Error),
    #[error("cannot run sudo: {0}")]
    Io(#[from] std::io::Error),
}

/// What a `sudo` command line asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Plan {
    /// Nothing that needs root: a sign-in, or forgetting one.
    Nothing,
    /// sudo's own version or help.
    About,
    /// These words for sudo, without the ones about passwords.
    Run {
        words: Vec<String>,
        /// The caller asked not to be made to wait for a person.
        never_ask: bool,
    },
}

/// Read a `sudo` command line, the words after `sudo`.
///
/// # Errors
///
/// Fails with [`Error::OnStdin`] when the password was going to come from
/// standard input.
pub fn plan(args: &[String]) -> Result<Plan, Error> {
    let mut words = Vec::with_capacity(args.len());
    let (mut never_ask, mut sign_in, mut about) = (false, false, false);
    let mut rest = args.iter();
    while let Some(word) = rest.next() {
        match word.as_str() {
            "--stdin" => return Err(Error::OnStdin),
            "--non-interactive" => never_ask = true,
            "--askpass" => {}
            "--validate" | "--reset-timestamp" | "--remove-timestamp" => sign_in = true,
            "--version" | "--help" => about = true,
            "--" => {
                words.push(word.clone());
                words.extend(rest.by_ref().cloned());
            }
            long if long.starts_with("--") => {
                words.push(word.clone());
                if !long.contains('=') && takes_value(long) {
                    words.extend(rest.next().cloned());
                }
            }
            short if short.len() > 1 && short.starts_with('-') => {
                let found = letters(short)?;
                never_ask |= found.asks.never_ask;
                sign_in |= found.asks.sign_in;
                about |= found.asks.about;
                words.extend(found.kept);
                if found.wants_value {
                    words.extend(rest.next().cloned());
                }
            }
            // The command begins here, or the variables set for it.
            _ => {
                words.push(word.clone());
                words.extend(rest.by_ref().cloned());
            }
        }
    }
    if words.is_empty() {
        return Ok(if about && !sign_in {
            Plan::About
        } else {
            Plan::Nothing
        });
    }
    Ok(Plan::Run { words, never_ask })
}

/// Whether a long option's value is the next word.
fn takes_value(long: &str) -> bool {
    [
        "--user",
        "--group",
        "--host",
        "--prompt",
        "--role",
        "--type",
        "--chdir",
        "--chroot",
        "--close-from",
        "--command-timeout",
        "--other-user",
    ]
    .contains(&long)
}

/// What the options say about sudo itself.
#[derive(Default, Clone, Copy)]
struct Asks {
    never_ask: bool,
    sign_in: bool,
    about: bool,
}

/// One word of short options, read.
#[derive(Default)]
struct Letters {
    kept: Option<String>,
    asks: Asks,
    wants_value: bool,
}

fn letters(word: &str) -> Result<Letters, Error> {
    let mut found = Letters::default();
    let mut kept = String::from("-");
    let mut each = word.chars().skip(1);
    while let Some(letter) = each.next() {
        match letter {
            'S' => return Err(Error::OnStdin),
            'n' => found.asks.never_ask = true,
            'A' => {}
            'v' | 'k' | 'K' => found.asks.sign_in = true,
            'V' => found.asks.about = true,
            _ => {
                kept.push(letter);
                if VALUED.contains(letter) {
                    let value: String = each.by_ref().collect();
                    found.wants_value = value.is_empty();
                    kept.push_str(&value);
                }
            }
        }
    }
    found.kept = (kept.len() > 1).then_some(kept);
    Ok(found)
}

/// Whether it only checks that sudo works, as scripts do before they start.
fn is_probe(words: &[String]) -> bool {
    matches!(words, [only] if matches!(only.as_str(), "true" | "/bin/true" | "/usr/bin/true"))
}

/// Run one `sudo` command line and give back its exit status. What it writes
/// goes to `out` and `err` as it comes, without the password.
///
/// # Errors
///
/// Fails when the password would come from standard input, when none is saved,
/// when the policy or the person says no, when sudo rejects the password, and
/// when sudo cannot be run.
pub fn run(
    args: &[String],
    caller: &Caller,
    out: &mut (impl Write + Send),
    err: &mut (impl Write + Send),
) -> Result<i32, Error> {
    let real = util::system_program("sudo").ok_or(Error::Missing)?;
    let words = match plan(args)? {
        Plan::Nothing => return Ok(0),
        Plan::About => return Ok(code(Command::new(&real).args(args).status()?)),
        Plan::Run { words, .. } if is_probe(&words) && Config::load().is_ok() => return Ok(0),
        Plan::Run { words, .. } => words,
    };
    // Before the password is read: this process cannot be looked into. What
    // could not be done about that is what `boocode sudo doctor` reports.
    let _ = harden::harden_process();
    let cfg = Config::load().map_err(|_| Error::NotSaved)?;
    let secret = store::load_configured(&cfg)?;
    let scrubber = Scrubber::new(&secret);
    let shown = format!("sudo {}", shell_words::join(&words));

    if let Decision::Refuse(why) = cfg.policy.evaluate(&shown, Some(REASON)) {
        note(&shown, None, &why.to_string(), caller, &scrubber);
        return Err(Error::Refused(why));
    }
    if let Err(why) = (caller.approve)(&shown, None) {
        note(&shown, None, &why, caller, &scrubber);
        return Err(Error::Declined(why));
    }
    if !sign_in(&real, &secret)? {
        note(&shown, None, "password rejected", caller, &scrubber);
        (caller.rejected)();
        return Err(Error::Rejected);
    }
    let status = pass_on(&real, &words, &scrubber, out, err);
    // Forget the sign-in, whatever became of the command.
    let _ = Command::new(&real).arg("-k").status();
    let status = code(status?);
    note(&shown, Some(status), "", caller, &scrubber);
    Ok(status)
}

/// Give sudo the password. One try: standard input ends after it.
fn sign_in(real: &str, secret: &Secret) -> std::io::Result<bool> {
    let mut child = Command::new(real)
        .args(["-S", "-p", "", "-v"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut pipe) = child.stdin.take() {
        // A sudo that asks for no password may be gone already: its status
        // below says whether it was content.
        let _ = pipe
            .write_all(secret.expose())
            .and_then(|()| pipe.write_all(b"\n"));
    }
    child.wait().map(|status| status.success())
}

/// Run the command as signed in, and pass on what it writes.
fn pass_on(
    real: &str,
    words: &[String],
    scrubber: &Scrubber,
    out: &mut (impl Write + Send),
    err: &mut (impl Write + Send),
) -> std::io::Result<ExitStatus> {
    let mut child = Command::new(real)
        .arg("-n")
        .args(words)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (from_out, from_err) = (child.stdout.take(), child.stderr.take());
    std::thread::scope(|scope| {
        scope.spawn(|| from_err.map(|from| scrubbed(from, err, scrubber)));
        if let Some(from) = from_out {
            scrubbed(from, out, scrubber);
        }
    });
    child.wait()
}

/// Copy `from` to `to` without the password, until it ends. Once `to` cannot
/// be written the rest is still read, so the command is not stopped half way.
fn scrubbed(mut from: impl Read, to: &mut impl Write, scrubber: &Scrubber) {
    let mut stream = StreamScrubber::new(scrubber);
    let mut chunk = vec![0; CHUNK];
    let mut open = true;
    // Ends when the command closes its output.
    while let Ok(read @ 1..) = from.read(&mut chunk) {
        let Ok(clean) = stream.push(chunk.get(..read).unwrap_or_default()) else {
            return;
        };
        open = open && to.write_all(&clean).and_then(|()| to.flush()).is_ok();
    }
    if let (Ok((tail, _)), true) = (stream.finish(), open) {
        let _ = to.write_all(&tail).and_then(|()| to.flush());
    }
}

/// The exit status a shell would show.
fn code(status: ExitStatus) -> i32 {
    status
        .code()
        .unwrap_or_else(|| status.signal().unwrap_or(1).saturating_add(128))
}

/// A line in the audit log.
fn note(shown: &str, exit: Option<i32>, outcome: &str, caller: &Caller, scrubber: &Scrubber) {
    let entry = audit::Entry {
        at: audit::now_rfc3339(),
        event: if exit.is_some() { "sudo" } else { "refused" }.into(),
        command: Some(shown.to_string()),
        reason: Some(REASON.into()),
        exit_code: exit,
        outcome: Some(match exit {
            Some(0) => "ok".into(),
            Some(other) => format!("exit {other}"),
            None => outcome.to_string(),
        }),
        credential_used: exit.is_some(),
        redactions: 0,
        session: caller.session.clone(),
    };
    audit::record(&entry, Some(scrubber));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planned(line: &str) -> Plan {
        plan(&shell_words::split(line).unwrap()).unwrap()
    }

    fn runs(line: &str, never_ask: bool) -> Plan {
        Plan::Run {
            words: shell_words::split(line).unwrap(),
            never_ask,
        }
    }

    #[test]
    fn a_sign_in_or_a_look_at_sudo_itself_is_not_a_command() {
        for line in ["", "-v", "-k", "-K", "-nv", "--validate", "-n -v"] {
            assert_eq!(planned(line), Plan::Nothing, "{line}");
        }
        assert_eq!(planned("-V"), Plan::About);
        assert_eq!(planned("--help"), Plan::About);
    }

    #[test]
    fn the_command_keeps_its_own_options_and_sudos_lose_the_ones_about_passwords() {
        assert_eq!(
            planned("systemctl -n 5 status"),
            runs("systemctl -n 5 status", false)
        );
        assert_eq!(
            planned("-n -u postgres psql -S"),
            runs("-u postgres psql -S", true)
        );
        assert_eq!(planned("-nE env"), runs("-E env", true));
        assert_eq!(
            planned("-k --user root -- id -n"),
            runs("--user root -- id -n", false)
        );
        assert_eq!(planned("-uroot id"), runs("-uroot id", false));
        assert_eq!(planned("-i"), runs("-i", false));
        assert_eq!(planned("A=1 make install"), runs("A=1 make install", false));
    }

    #[test]
    fn a_password_on_standard_input_is_turned_down() {
        for line in ["-S id", "-kS id", "--stdin id"] {
            let args = shell_words::split(line).unwrap();
            assert!(matches!(plan(&args), Err(Error::OnStdin)), "{line}");
        }
    }

    #[test]
    fn only_a_bare_true_is_a_probe() {
        assert!(is_probe(&["true".into()]));
        assert!(!is_probe(&["true".into(), "x".into()]));
        assert!(!is_probe(&["-u".into(), "true".into()]));
    }

    #[test]
    fn what_a_command_prints_comes_through_without_the_password() {
        let mut typed = b"pw-for-the-shim-test".to_vec();
        let secret = Secret::new(&mut typed).unwrap();
        let scrubber = Scrubber::new(&secret);
        let mut out = Vec::new();
        scrubbed(&b"a pw-for-the-shim-test b"[..], &mut out, &scrubber);
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("a ") && text.ends_with(" b"));
        assert!(!text.contains("pw-for"));
    }
}
