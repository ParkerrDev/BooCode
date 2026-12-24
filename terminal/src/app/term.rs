//! The terminal itself: into the second screen and back out of it again,
//! whatever happens in between, and what is typed and clicked in it.
use super::{Event, Tx};
use anyhow::Result;
use crossterm::{event, terminal};
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    iterator::Signals,
};
use std::io::{self, Write};

// Clicks, the wheel and every move of the pointer, which only draws when
// something else lights up. Terminals without 1003 still tell drags. Then
// pasted text in one piece, focus, and keys that can be told apart.
pub const ENTER: &str = "\x1b[?1049h\x1b[?25l\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h\x1b[?2004h\x1b[?1004h\x1b[>1u";
pub const LEAVE: &str = "\x1b[<u\x1b[?1004l\x1b[?2004l\x1b[?1006l\x1b[?1003l\x1b[?1002l\x1b[?1000l\x1b[0m\x1b[?2026l\x1b[0 q\x1b[?25h\x1b]0;\x07\x1b[?1049l";

/// Puts the terminal back when it is dropped.
pub struct Term(());

impl Term {
    pub fn enter() -> Result<Self> {
        terminal::enable_raw_mode()?;
        // From here on a failure also puts it back.
        let term = Self(());
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore();
            before(info);
        }));
        let mut out = io::stdout().lock();
        out.write_all(ENTER.as_bytes())?;
        out.flush()?;
        Ok(term)
    }
}

fn restore() {
    let mut out = io::stdout().lock();
    // A terminal that is gone needs nothing back.
    let _gone = out.write_all(LEAVE.as_bytes()).and_then(|()| out.flush());
    let _raw = terminal::disable_raw_mode();
}

impl Drop for Term {
    fn drop(&mut self) {
        restore();
    }
}

/// Reads the keyboard and the mouse until the window is gone.
pub fn listen(tx: Tx) {
    std::thread::spawn(move || {
        loop {
            let event = event::read();
            let failed = event.is_err();
            if tx.send(Event::Input(event)).is_err() || failed {
                return;
            }
        }
    });
}

/// Being asked to end from outside saves everything first.
pub fn heed(tx: Tx) -> Result<()> {
    let mut signals = Signals::new([SIGTERM, SIGHUP, SIGINT])?;
    std::thread::spawn(move || {
        for _ in signals.forever() {
            if tx.send(Event::Ended).is_err() {
                return;
            }
        }
    });
    Ok(())
}
