//! What the app does outside its window: desktop notifications, and keeping
//! the computer awake while a turn runs. Both are off until chosen in Settings.
use crate::Studio;
use omarchycode::notices::Kind;
use std::process::{Child, Command, Stdio};

/// A notification's title, for what a thread can interrupt someone with.
fn heading(kind: Kind) -> &'static str {
    match kind {
        Kind::Failed => "Thread failed",
        Kind::Approval => "Approval needed",
        _ => "Thread completed",
    }
}

#[derive(Default)]
pub struct State {
    /// Whether another window has the keyboard.
    pub away: bool,
    awake: Option<Child>,
    /// The holder could not start, so it is not tried on every wake.
    refused: bool,
    #[cfg(test)]
    pub sent: Vec<(Kind, String)>,
}

fn notifier(title: &str, body: &str) -> Command {
    if cfg!(target_os = "macos") {
        let quoted = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let mut cmd = Command::new("osascript");
        cmd.arg("-e").arg(format!(
            "display notification \"{}\" with title \"{}\"",
            quoted(body),
            quoted(title)
        ));
        return cmd;
    }
    let mut cmd = Command::new("notify-send");
    cmd.args(["-a", "BooCode", "-i", "omarchycode", "--", title, body]);
    cmd
}

/// A process that keeps the computer awake for as long as we hold its input.
fn holder() -> Command {
    let mut cmd;
    if cfg!(target_os = "macos") {
        cmd = Command::new("caffeinate");
        cmd.args(["-i", "cat"]);
    } else {
        cmd = Command::new("systemd-inhibit");
        cmd.args([
            "--what=idle:sleep",
            "--who=BooCode",
            "--why=An agent is working",
            "--mode=block",
            "cat",
        ]);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

impl State {
    /// Let the computer sleep again.
    pub fn release(&mut self) {
        if let Some(mut child) = self.awake.take() {
            drop(child.stdin.take());
            let _ = child.wait();
        }
    }
}

impl Studio {
    /// Whether `notice` should reach the desktop right now.
    fn notifies(&self, notice: Kind) -> bool {
        let p = &self.options.now;
        p.notify && self.effects.away && (notice != Kind::Finished || !p.notify_needed)
    }

    pub fn announce(&mut self, notice: Kind, thread: i64) {
        if !self.notifies(notice) {
            return;
        }
        let title = self
            .thread(thread)
            .map_or_else(|| "Thread".to_owned(), |t| self.display_title(t).to_owned());
        let mut cmd = notifier(heading(notice), &title);
        #[cfg(test)]
        self.effects.sent.push((notice, title));
        // A test run must not put notifications on someone's desktop.
        if self.library_ui.interactive && !cfg!(test) {
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            // Waiting happens elsewhere: a slow notification service must not hold the window.
            let sent = std::thread::Builder::new().spawn(move || cmd.status().is_ok());
            if let Err(error) = sent {
                self.note = Some(format!("Could not show a notification. {error}"));
            }
        }
    }

    pub fn keep_awake(&mut self) {
        let wanted = self.options.now.keep_awake && !self.jobs.is_empty();
        if !wanted {
            self.effects.refused = false;
            self.effects.release();
            return;
        }
        if self.effects.awake.is_some() || self.effects.refused || !self.library_ui.interactive {
            return;
        }
        match holder().spawn() {
            Ok(child) => self.effects.awake = Some(child),
            Err(error) => {
                self.effects.refused = true;
                self.note = Some(format!("Could not keep this computer awake. {error}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_holder_ends_when_its_input_closes() -> anyhow::Result<()> {
        // `cat` stands in for the inhibitor, which only wraps it.
        let mut state = State {
            awake: Some(
                Command::new("cat")
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .spawn()?,
            ),
            ..State::default()
        };
        state.release();
        assert!(state.awake.is_none());
        let line = format!("{:?}", holder());
        assert!(line.contains("cat"));
        Ok(())
    }

    #[test]
    fn a_title_cannot_become_an_option_or_a_script() {
        let line = format!("{:?}", notifier("Thread completed", "--help \"; beep"));
        if cfg!(target_os = "linux") {
            assert!(line.contains(r#""--" "Thread completed""#));
        } else {
            assert!(line.contains("\\\\\\\""));
        }
    }
}
