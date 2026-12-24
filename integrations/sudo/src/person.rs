//! The person at the keyboard.
//!
//! Two things in BooCode are only for a person: typing the password in, and
//! weakening the protections that keep the agent out. Both ask the same
//! question, which is whether anyone is actually there, and the answer is the
//! terminal. A tool call has no controlling terminal and cannot fabricate one
//! for a process it does not spawn, so `/dev/tty` is a real distinction and
//! not a cosmetic one.
//!
//! The terminal is reached directly, never through standard input or output,
//! so what is typed here cannot come from a pipe and what is asked here cannot
//! land in a log.

use crate::audit;
use crate::secret::MAX_SECRET_LEN;
use nix::errno::Errno;
use nix::sys::termios::{tcgetattr, tcsetattr, LocalFlags, SetArg, Termios};
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsFd;
use zeroize::Zeroizing;

/// The most keystrokes one password may take, deletions and all. A person
/// types a few dozen; this is only here so that the loop has an end.
const KEYSTROKES_MAX: usize = 1 << 16;

/// Why nobody could be asked, or would not answer.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "boocode sudo setup needs a real terminal to read your password ({0}). \
         Run it directly in your shell, not through a pipe, and not from an agent."
    )]
    NoTerminal(std::io::Error),
    #[error("cannot read terminal state: {0}")]
    State(Errno),
    #[error("cannot disable terminal echo: {0}")]
    Echo(Errno),
    /// The prompt could not be written. Says what the system said.
    #[error("{0}")]
    Prompt(std::io::Error),
    #[error("cannot read from the terminal: {0}")]
    Read(std::io::Error),
    #[error("cancelled")]
    Cancelled,
    #[error("that is too long to be a password")]
    TooLong,
    /// Carries the `boocode sudo policy` words that were refused.
    #[error(
        "{0} weakens BooCode's protections, so it has to be run by a person at a \
         terminal. There is no controlling terminal here.\n\n\
         If you meant to do this, run it yourself in your shell:\n  boocode sudo policy {0}"
    )]
    NotAPerson(String),
}

/// The controlling terminal, opened for reading and writing.
fn open_terminal() -> std::io::Result<File> {
    OpenOptions::new().read(true).write(true).open("/dev/tty")
}

/// Is a person there? A tool call has no controlling terminal, and cannot
/// fabricate one for a process it does not spawn.
#[must_use]
pub fn at_a_terminal() -> bool {
    open_terminal().is_ok()
}

/// Refuse a protection-weakening change unless a human is at a terminal.
///
/// Everything BooCode relies on lives under the same uid the agent runs as, so
/// an agent could otherwise run `boocode sudo policy confirm off` itself and switch
/// off the approval prompt without anyone noticing. Requiring `/dev/tty` is a
/// real distinction rather than a cosmetic one: a tool call has no controlling
/// terminal, and cannot fabricate one for a process it does not spawn.
///
/// Strengthening changes are deliberately not gated: nothing is gained by
/// making it hard to turn protections *on*.
///
/// `present` is the answer to [`at_a_terminal`], asked once by whoever is
/// running the command.
///
/// # Errors
///
/// Fails, after a line in the audit log, when `present` says that no one is at
/// a terminal.
pub fn require_human(action: &str, present: bool) -> Result<(), Error> {
    if present {
        return Ok(());
    }
    audit::event("policy.weaken_blocked", action);
    Err(Error::NotAPerson(action.to_string()))
}

/// Read a line from the terminal with echo off.
///
/// Deliberately opens `/dev/tty` rather than reading stdin: it must be the
/// user at the keyboard, not a pipe, and not the agent.
///
/// # Errors
///
/// Fails when there is no terminal to open, and as [`read_password_from`]
/// does.
pub fn read_password(prompt: &str) -> Result<Zeroizing<Vec<u8>>, Error> {
    let tty = open_terminal().map_err(Error::NoTerminal)?;
    read_password_from(&tty, prompt)
}

/// Puts the terminal back as it was, however the read ends, and moves the
/// cursor to a fresh line.
struct Restore<'a> {
    tty: &'a File,
    original: Termios,
}

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        // Nothing can be done about a terminal that will not take its settings
        // back, and there is nowhere left to say so.
        let _ = tcsetattr(self.tty.as_fd(), SetArg::TCSAFLUSH, &self.original);
        let _ = writeln!(self.tty);
    }
}

/// [`read_password`] on a terminal that is already open.
///
/// # Errors
///
/// Fails when the terminal's settings cannot be read or changed, when the
/// prompt cannot be written or the terminal cannot be read, when the entry is
/// cancelled with Control-C, and when it is longer than any password can be.
pub fn read_password_from(tty: &File, prompt: &str) -> Result<Zeroizing<Vec<u8>>, Error> {
    let original = tcgetattr(tty.as_fd()).map_err(Error::State)?;
    let mut quiet = original.clone();
    // Drop ISIG too. With it enabled the kernel turns Ctrl-C into SIGINT and
    // kills the process outright, so the guard below never runs and the user
    // is left at a terminal with echo silently off. Clearing it delivers 0x03
    // as an ordinary byte, which the read loop handles.
    quiet
        .local_flags
        .remove(LocalFlags::ECHO | LocalFlags::ISIG);
    // TCSAFLUSH discards anything already typed, so a keystroke buffered
    // before the prompt appeared cannot end up in the password.
    tcsetattr(tty.as_fd(), SetArg::TCSAFLUSH, &quiet).map_err(Error::Echo)?;

    // Restore echo no matter how we leave this function, including on error.
    let _restore = Restore { tty, original };

    // `Write` is implemented for a shared reference to the terminal, which
    // takes a mutable one to itself.
    let mut writer = tty;
    write!(writer, "{prompt}").map_err(Error::Prompt)?;
    type_in(tty)
}

/// The keystrokes up to the end of the line.
fn type_in(tty: &File) -> Result<Zeroizing<Vec<u8>>, Error> {
    // Full capacity up front: growing the vector would copy the partial
    // password to a fresh allocation and free the old one without wiping it.
    // The wrapper wipes it on every way out of here, an error included.
    let mut typed = Zeroizing::new(Vec::with_capacity(MAX_SECRET_LEN.saturating_add(1)));
    let mut byte = [0u8; 1];
    let mut reader = tty;
    for _ in 0..KEYSTROKES_MAX {
        match reader.read(&mut byte) {
            Ok(0) => return Ok(typed),
            Ok(_) => match byte {
                [b'\n' | b'\r'] => return Ok(typed),
                // Ctrl-C / Ctrl-D: abandon without keeping what was typed.
                [0x03 | 0x04] => return Err(Error::Cancelled),
                [0x7f | 0x08] => {
                    typed.pop();
                }
                [b] => typed.push(b),
            },
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(Error::Read(e)),
        }
        if typed.len() > MAX_SECRET_LEN {
            return Err(Error::TooLong);
        }
    }
    Err(Error::TooLong)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::OwnedFd;
    use std::time::Duration;

    /// What the terminal showed, and what came of reading from it, when
    /// `keys` were typed at the prompt.
    fn typed(keys: Vec<u8>) -> (Result<Zeroizing<Vec<u8>>, Error>, Vec<u8>, bool) {
        let (pty, pts) = pty_process::blocking::open().unwrap();
        let tty = File::from(pts.as_fd().try_clone_to_owned().unwrap());
        drop(pts);
        let master = File::from(OwnedFd::from(pty));

        // The screen is read all along, as a terminal would: macOS will not
        // change a terminal's settings while output it was given is unread.
        let mut screen = master.try_clone().unwrap();
        let reader = std::thread::spawn(move || {
            let mut shown = Vec::new();
            let mut chunk = [0u8; 256];
            // With the slave closed, the master reads what is left and then
            // fails or reads nothing.
            while let Ok(n) = screen.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                shown.extend_from_slice(&chunk[..n]);
            }
            shown
        });

        // The typist waits for the prompt to turn echo off, which is also when
        // anything typed earlier has been thrown away, and then types.
        let mut keyboard = master.try_clone().unwrap();
        let typist = std::thread::spawn(move || {
            for _ in 0..500 {
                let echo = tcgetattr(keyboard.as_fd())
                    .unwrap()
                    .local_flags
                    .contains(LocalFlags::ECHO);
                if !echo {
                    keyboard.write_all(&keys).unwrap();
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            // Echo never went off. End the line, so that the read comes back
            // and the test fails in so many words instead of waiting.
            keyboard.write_all(b"\n").unwrap();
        });

        let result = read_password_from(&tty, "Password: ");
        typist.join().unwrap();
        let echo_back = tcgetattr(tty.as_fd())
            .unwrap()
            .local_flags
            .contains(LocalFlags::ECHO);

        drop(tty);
        drop(master);
        (result, reader.join().unwrap(), echo_back)
    }

    #[test]
    fn what_is_typed_comes_back_and_is_never_shown() {
        let (result, shown, echo_back) = typed(b"hunter2-hunter2\n".to_vec());
        assert_eq!(&**result.as_ref().unwrap(), b"hunter2-hunter2");
        // The prompt, and the line break that follows it; not one typed key.
        assert_eq!(shown, b"Password: \r\n");
        assert!(echo_back, "echo was left off");
    }

    #[test]
    fn a_carriage_return_ends_the_line_too_and_a_deletion_takes_a_key_back() {
        let (result, _, _) = typed(b"abcX\x7fd\x08\x08e\r".to_vec());
        assert_eq!(&**result.as_ref().unwrap(), b"abe");
    }

    /// The terminal is still in canonical mode, so the kernel holds a line back
    /// until it is ended, and a Control-C reaches the program, as an ordinary
    /// byte, with the line it was typed on.
    #[test]
    fn a_control_c_abandons_what_was_typed() {
        let (result, _, echo_back) = typed(b"half-a-pass\x03\n".to_vec());
        assert!(matches!(result, Err(Error::Cancelled)));
        assert!(echo_back);
    }

    #[test]
    fn a_password_longer_than_sudo_would_take_is_turned_away() {
        let mut keys = vec![b'x'; MAX_SECRET_LEN];
        keys.push(b'\n');
        let (result, _, _) = typed(keys.clone());
        assert_eq!(result.unwrap().len(), MAX_SECRET_LEN);

        // A macOS terminal holds 1024 bytes of a line, the newline among
        // them, and rings the bell at the rest: there the longer line cannot
        // be typed at all, and the read would wait for a newline that never
        // comes.
        if cfg!(not(target_os = "linux")) {
            return;
        }
        keys.pop();
        keys.extend_from_slice(b"yz\n");
        let (result, _, echo_back) = typed(keys);
        assert!(matches!(result, Err(Error::TooLong)));
        assert!(echo_back);
    }

    #[test]
    fn the_messages_say_what_to_do() {
        assert_eq!(Error::Cancelled.to_string(), "cancelled");
        assert_eq!(
            Error::TooLong.to_string(),
            "that is too long to be a password"
        );
        assert_eq!(
            Error::NotAPerson("confirm off".into()).to_string(),
            "confirm off weakens BooCode's protections, so it has to be run by a person at a \
             terminal. There is no controlling terminal here.\n\n\
             If you meant to do this, run it yourself in your shell:\n  boocode sudo policy confirm off"
        );
        assert!(Error::NoTerminal(std::io::Error::other("no tty"))
            .to_string()
            .starts_with(
                "boocode sudo setup needs a real terminal to read your password (no tty). "
            ));
    }
}
