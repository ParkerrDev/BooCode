//! What the terminal has behind everything. Nothing is painted there, so the
//! colors on it have to fit it.
use super::{Event, Tx};
use crate::draw::Look;
use crossterm::event::{Event as Typed, KeyCode, KeyEvent, KeyModifiers};
use omarchycode::Palette;
use rustix::termios::{OptionalActions, SpecialCodeIndex, tcgetattr, tcsetattr};
use std::{
    io::{self, Write},
    time::{Duration, Instant},
};

/// Asks for the color, and then for the name of the terminal, which every
/// terminal answers. So one that does not know the first is not waited for.
const ASK: &[u8] = b"\x1b]11;?\x1b\\\x1b[c";
const PATIENCE: Duration = Duration::from_millis(300);
/// Bytes that are read at most, typed ones included.
const MOST: usize = 4_096;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ground {
    asked: Option<u32>,
    /// The terminal has the desktop's theme and changes with it.
    follows: bool,
}

fn desktop() -> Option<u32> {
    let there = omarchycode::theme_path().is_some_and(|p| p.is_file());
    there.then(|| omarchycode::palette("system").background)
}

impl Ground {
    fn new(asked: Option<u32>, desktop: Option<u32>) -> Self {
        let follows = desktop.is_some() && (asked.is_none() || asked == desktop);
        Self { asked, follows }
    }

    /// The colors of this theme on it.
    pub fn look(self, theme: Palette) -> Look {
        let ground = if self.follows { desktop() } else { self.asked };
        Look::on(theme, ground)
    }

    /// Asks the terminal, which has to be in raw mode and unheard so far.
    /// What was typed meanwhile goes on to the window.
    pub fn ask(tx: &Tx) -> Self {
        let bytes = answer().unwrap_or_default();
        let (asked, typed) = read(&bytes);
        for key in keys(typed.as_slice()).take(128) {
            // The window has room for these and nobody reads it yet.
            let _full = tx.try_send(Event::Input(Ok(Typed::Key(key))));
        }
        Self::new(asked, desktop())
    }
}

/// What the terminal says and what a person typed, in the order it came.
fn answer() -> io::Result<Vec<u8>> {
    let input = rustix::stdio::stdin();
    let before = tcgetattr(input)?;
    let mut brief = before.clone();
    // A read ends after a tenth of a second without anything.
    brief.special_codes[SpecialCodeIndex::VMIN] = 0;
    brief.special_codes[SpecialCodeIndex::VTIME] = 1;
    tcsetattr(input, OptionalActions::Now, &brief)?;
    let found = hear();
    tcsetattr(input, OptionalActions::Now, &before)?;
    found
}

fn hear() -> io::Result<Vec<u8>> {
    let mut out = io::stdout().lock();
    out.write_all(ASK)?;
    out.flush()?;
    let (start, mut all) = (Instant::now(), Vec::new());
    while start.elapsed() < PATIENCE && all.len() < MOST && !named(&all) {
        let mut some = [0_u8; 256];
        let count = rustix::io::read(rustix::stdio::stdin(), &mut some)?;
        all.extend(some.iter().take(count));
    }
    Ok(all)
}

/// Where the answer about its name starts and ends: `ESC [ ? 6 2 ; 4 c`.
fn name(all: &[u8]) -> Option<(usize, usize)> {
    let start = all.windows(3).position(|w| w == b"\x1b[?")?;
    let rest = all.get(start.saturating_add(3)..)?;
    let long = rest
        .iter()
        .position(|b| !b.is_ascii_digit() && *b != b';')?;
    let end = start.saturating_add(3).saturating_add(long);
    (all.get(end) == Some(&b'c')).then(|| (start, end.saturating_add(1)))
}

fn named(all: &[u8]) -> bool {
    name(all).is_some()
}

/// Takes the answers out of what came.
fn read(all: &[u8]) -> (Option<u32>, Vec<u8>) {
    let mut typed = all.to_vec();
    if let Some((from, to)) = name(&typed) {
        typed.drain(from..to);
    }
    let start = typed.windows(5).position(|w| w == b"\x1b]11;");
    let Some(start) = start else {
        return (None, typed);
    };
    let rest = typed.get(start..).unwrap_or_default();
    let bell = rest.iter().position(|b| *b == 7).map(|at| (at, 1));
    let string = rest.windows(2).position(|w| w == b"\x1b\\");
    let end = bell.or(string.map(|at| (at, 2)));
    let Some((long, close)) = end else {
        typed.truncate(start);
        return (None, typed);
    };
    let words = rest.get(5..long).unwrap_or_default();
    let color = color(&String::from_utf8_lossy(words));
    typed.drain(start..start.saturating_add(long).saturating_add(close));
    (color, typed)
}

/// `rgb:1a1a/1b1b/2626`, or with two digits each.
fn color(words: &str) -> Option<u32> {
    let (_, parts) = words.split_once(':')?;
    let mut sum = 0_u32;
    let mut count = 0_u32;
    for part in parts.split('/').take(3) {
        let high = part.get(..2)?;
        let byte = u32::from(u8::from_str_radix(high, 16).ok()?);
        sum = sum.checked_mul(256)?.checked_add(byte)?;
        count = count.checked_add(1)?;
    }
    (count == 3).then_some(sum)
}

/// Letters and the plainest keys. Longer sequences are left out.
fn keys(typed: &[u8]) -> impl Iterator<Item = KeyEvent> {
    let words = String::from_utf8_lossy(typed);
    let clean = words.split('\x1b').next().unwrap_or_default().to_owned();
    let all: Vec<char> = clean.chars().collect();
    all.into_iter().filter_map(|c| {
        let (code, with) = match c {
            '\r' | '\n' => (KeyCode::Enter, KeyModifiers::NONE),
            '\t' => (KeyCode::Tab, KeyModifiers::NONE),
            '\x7f' => (KeyCode::Backspace, KeyModifiers::NONE),
            '\x01'..='\x1a' => {
                let letter = u8::try_from(c).ok()?.checked_add(b'a' - 1)?;
                (KeyCode::Char(char::from(letter)), KeyModifiers::CONTROL)
            }
            c if c.is_control() => return None,
            c => (KeyCode::Char(c), KeyModifiers::NONE),
        };
        Some(KeyEvent::new(code, with))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answers_are_taken_out_of_what_was_typed() {
        let all = b"hi\x1b]11;rgb:1a1a/1b1b/2626\x1b\\ yo\x1b[?62;4c\r";
        let (ground, typed) = read(all);
        assert_eq!(ground, Some(0x001a_1b26));
        assert_eq!(typed, b"hi yo\r");
        let codes: Vec<KeyCode> = keys(&typed).map(|k| k.code).collect();
        assert_eq!(codes.first(), Some(&KeyCode::Char('h')));
        assert_eq!(codes.last(), Some(&KeyCode::Enter));
        assert_eq!(read(b"\x1b]11;rgb:ff/fe/fd\x07").0, Some(0x00ff_fefd));
        assert_eq!(read(b"\x1b[?6c"), (None, Vec::new()));
        assert_eq!(read(b"abc"), (None, b"abc".to_vec()));
        assert_eq!(read(b"a\x1b]11;rgb:12"), (None, b"a".to_vec()));
        assert_eq!(color("rgb:zz/00/00"), None);
        assert!(named(b"x\x1b[?1;2c") && !named(b"\x1b[?1;2"));
    }

    #[test]
    fn it_follows_the_desktop_only_where_the_terminal_does() {
        let follows = |asked, desktop| Ground::new(asked, desktop).follows;
        assert!(follows(None, Some(1)) && follows(Some(1), Some(1)));
        assert!(!follows(Some(2), Some(1)) && !follows(None, None));
    }
}
