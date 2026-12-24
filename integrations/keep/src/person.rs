//! Asking the person, without taking their screen.
//!
//! Everything starts as a desktop notification. Only when the person clicks
//! it does a window open: a floating Omarchy terminal where they type the
//! value with echo off. An agent can neither click a notification nor type
//! at that terminal.

use crate::item::Item;
use crate::request::{self, Kind, State};
use crate::settings;
use std::io::BufRead as _;
use std::process::{Command, Stdio};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

/// What the person said to a request for a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// They clicked to enter it.
    Enter,
    /// They said not now, or let it go.
    Declined,
    /// They answer it somewhere else, such as a desktop app.
    Elsewhere,
}

/// The person, as keep reaches them. The tests use a fake.
pub trait Person {
    /// May `item` be used for `what`? No answer is no.
    fn approve(&self, item: &Item, what: &str) -> bool;
    /// Tell them an agent wants a value; do they want to give it?
    /// `taken` says that they already answer it somewhere else.
    fn offer(&self, label: &str, reason: &str, taken: &dyn Fn() -> bool) -> Offer;
    /// Open the window where they type the value for request `id`.
    ///
    /// # Errors
    ///
    /// When no terminal can be started.
    fn open_prompt(&self, id: &str) -> std::io::Result<()>;
    /// May `item` be forgotten? No answer is no.
    fn confirm_forget(&self, item: &Item) -> bool;
}

/// The person at this Omarchy desktop.
pub struct Desktop;

/// What came of a notification.
enum Reply {
    Clicked(String),
    /// Let go, or no notification could be shown.
    Nothing,
    /// Answered somewhere else while it was up.
    Taken,
}

/// Show a notification with buttons, and wait for a click on one or for
/// `taken` to say that the question was answered somewhere else.
fn notify(summary: &str, body: &str, actions: &[(&str, &str)], taken: &dyn Fn() -> bool) -> Reply {
    // Until then no answer is no answer. After it, it is no.
    let wait = settings::current().notice_wait();
    let mut cmd = Command::new("notify-send");
    cmd.args([
        "--app-name=keep",
        "--urgency=critical",
        "--icon=dialog-password",
        "--wait",
        "--print-id",
    ]);
    cmd.arg(format!("--expire-time={}", wait.as_millis()));
    for (key, label) in actions {
        cmd.arg(format!("--action={key}={label}"));
    }
    cmd.arg(summary).arg(body);
    let child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    child.map_or(Reply::Nothing, |child| listen(child, taken, wait))
}

/// Read a notification's lines as they come: its number, then the button.
fn listen(mut child: std::process::Child, taken: &dyn Fn() -> bool, wait: Duration) -> Reply {
    let (send, lines) = std::sync::mpsc::channel();
    if let Some(pipe) = child.stdout.take() {
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(pipe).lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
    }
    let mut number = None;
    let mut clicked = None;
    let step = Duration::from_millis(250);
    // The notification ends by itself, so this only bounds a broken one.
    let most = wait.as_millis().checked_div(250).unwrap_or(0);
    for _ in 0..most.saturating_add(40) {
        match lines.recv_timeout(step) {
            Ok(line) if number.is_none() => number = line.trim().parse::<u32>().ok().or(Some(0)),
            Ok(line) => clicked = Some(line.trim().to_string()),
            Err(RecvTimeoutError::Timeout) if taken() => {
                let _ = child.kill();
                let _ = child.wait();
                withdraw(number.unwrap_or(0));
                return Reply::Taken;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    clicked
        .filter(|key| !key.is_empty())
        .map_or(Reply::Nothing, Reply::Clicked)
}

/// Take a notification off the screen.
fn withdraw(number: u32) {
    let _ = Command::new("busctl")
        .args(["--user", "call", "org.freedesktop.Notifications"])
        .args(["/org/freedesktop/Notifications"])
        .args(["org.freedesktop.Notifications", "CloseNotification"])
        .args(["u", &number.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

impl Person for Desktop {
    fn approve(&self, item: &Item, what: &str) -> bool {
        let summary = format!("An agent wants to use {}", shown(item));
        let buttons = [("allow", "Allow"), ("deny", "Deny")];
        // A desktop app can answer too, when it finds the request.
        let Ok(request) = request::open(item, what, Kind::Use) else {
            let said = notify(&summary, what, &buttons, &|| false);
            return matches!(said, Reply::Clicked(key) if key == "allow");
        };
        let said = notify(&summary, what, &buttons, &|| request::taken(&request.id));
        let allowed = match said {
            Reply::Clicked(key) => key == "allow",
            Reply::Taken | Reply::Nothing => {
                request::read(&request.id).is_ok_and(|r| r.state == State::Allowed)
            }
        };
        request::close(&request.id);
        allowed
    }

    fn offer(&self, label: &str, reason: &str, taken: &dyn Fn() -> bool) -> Offer {
        let summary = format!("An agent asks you to save {label}");
        let body = format!("{reason}\nIt is kept in your login keyring. The agent never sees it.");
        match notify(
            &summary,
            &body,
            &[("enter", "Enter it"), ("decline", "Not now")],
            taken,
        ) {
            Reply::Clicked(key) if key == "enter" => Offer::Enter,
            Reply::Taken => Offer::Elsewhere,
            Reply::Clicked(_) | Reply::Nothing => Offer::Declined,
        }
    }

    fn open_prompt(&self, id: &str) -> std::io::Result<()> {
        let me = std::env::current_exe()?;
        // Omarchy floats a terminal with this app id. setsid -f leaves it
        // running on its own, so nothing here waits on the window.
        Command::new("setsid")
            .arg("-f")
            .arg("xdg-terminal-exec")
            .args(["--app-id=org.omarchy.terminal", "--title=keep"])
            .arg("-e")
            .arg(me)
            .args(["answer", id])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .and_then(|s| {
                if s.success() {
                    Ok(())
                } else {
                    Err(std::io::Error::other("the terminal did not start"))
                }
            })
    }

    fn confirm_forget(&self, item: &Item) -> bool {
        let summary = format!("An agent wants to delete {}", shown(item));
        let body = "It is removed from your login keyring for good.";
        let buttons = [("delete", "Delete"), ("keep", "Keep it")];
        let said = notify(&summary, body, &buttons, &|| false);
        matches!(said, Reply::Clicked(key) if key == "delete")
    }
}

/// How an item is named to the person: its label, and its name if different.
#[must_use]
pub fn shown(item: &Item) -> String {
    if item.label.is_empty() || item.label == item.name {
        item.name.clone()
    } else {
        format!("{} ({})", item.label, item.name)
    }
}

#[cfg(test)]
pub mod fake {
    //! A person who answers from a script.
    use super::{Item, Offer, Person};
    use std::cell::RefCell;

    pub struct Fake {
        pub allow: bool,
        pub offer: Offer,
        pub asked: RefCell<Vec<String>>,
    }

    impl Fake {
        #[must_use]
        pub fn saying(allow: bool) -> Self {
            Self {
                allow,
                offer: Offer::Declined,
                asked: RefCell::new(Vec::new()),
            }
        }
    }

    impl Person for Fake {
        fn approve(&self, item: &Item, what: &str) -> bool {
            self.asked
                .borrow_mut()
                .push(format!("{}: {what}", item.name));
            self.allow
        }
        fn offer(&self, label: &str, _reason: &str, _taken: &dyn Fn() -> bool) -> Offer {
            self.asked.borrow_mut().push(format!("offer {label}"));
            self.offer
        }
        fn open_prompt(&self, id: &str) -> std::io::Result<()> {
            self.asked.borrow_mut().push(format!("prompt {id}"));
            Ok(())
        }
        fn confirm_forget(&self, item: &Item) -> bool {
            self.asked
                .borrow_mut()
                .push(format!("forget {}", item.name));
            self.allow
        }
    }
}
