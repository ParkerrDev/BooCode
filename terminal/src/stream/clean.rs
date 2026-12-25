//! Takes out of a text what would steer a terminal: escape sequences and
//! control characters. Line breaks and tabs stay.
use std::borrow::Cow;

/// Most characters an escape sequence may have before it is given up.
const LONGEST: usize = 4096;

/// Whether it moves the cursor or turns the direction of the text.
pub fn steers(c: char) -> bool {
    let turns = matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    turns || (c.is_control() && c != '\n' && c != '\t')
}

/// Whether nothing has to be taken out.
pub fn plain(text: &str) -> bool {
    let bytes = text.as_bytes();
    // One pass without a way out, which the compiler makes wide.
    let odd = bytes.iter().fold(0_u8, |odd, b| {
        let steers = (*b < 0x20 && *b != b'\n' && *b != b'\t') || *b >= 0x7f;
        odd | u8::from(steers)
    });
    odd == 0 || !text.chars().any(steers)
}

/// The text without them. Of a line written over itself the last writing
/// stays, as a progress bar would look in a terminal.
pub fn clean(text: &str) -> Cow<'_, str> {
    if plain(text) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut line = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => escape(&mut chars),
            '\u{9b}' => sequence(&mut chars),
            '\u{90}' | '\u{98}' | '\u{9d}'..='\u{9f}' => message(&mut chars),
            '\r' if !matches!(chars.peek(), Some('\n' | '\r') | None) => out.truncate(line),
            '\n' => {
                out.push(c);
                line = out.len();
            }
            c if steers(c) => {}
            c => out.push(c),
        }
    }
    Cow::Owned(out)
}

/// The same in one line.
pub fn line(text: &str) -> String {
    let text = clean(text);
    let words = text.split(['\n', '\t']).map(str::trim);
    words
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

fn escape(chars: &mut Chars<'_>) {
    match chars.peek() {
        Some('[') => {
            chars.next();
            sequence(chars);
        }
        Some(']' | 'P' | 'X' | '^' | '_') => {
            chars.next();
            message(chars);
        }
        Some(' '..='/') => {
            chars.next();
            chars.next_if(|c| matches!(c, '0'..='~'));
        }
        Some('0'..='~') => {
            chars.next();
        }
        _ => {}
    }
}

/// `[` with numbers and one letter.
fn sequence(chars: &mut Chars<'_>) {
    for _ in 0..LONGEST {
        if chars.next_if(|c| matches!(c, ' '..='?')).is_none() {
            break;
        }
    }
    chars.next_if(|c| matches!(c, '@'..='~'));
}

/// A title, a link or a picture: everything up to its end mark.
fn message(chars: &mut Chars<'_>) {
    for _ in 0..LONGEST {
        match chars.peek() {
            Some('\u{7}' | '\u{9c}') => {
                chars.next();
                return;
            }
            Some('\u{1b}') => {
                chars.next();
                chars.next_if(|c| *c == '\\');
                return;
            }
            Some('\n') | None => return,
            Some(_) => {
                chars.next();
            }
        }
    }
}
