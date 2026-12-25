//! Text that arrives in one piece: a paste, or files dropped on the window.
use super::told;
use crate::{act::Act, model::Pane};

/// Longer than any path a system allows.
const LONGEST: usize = 4096;

/// Text pasted or dropped on the window. What looks like the path of a file
/// comes back as `Act::Attach`. If there is no such file, `app` hands the same
/// words to `insert`.
#[expect(
    clippy::unnecessary_wraps,
    reason = "every way into the box answers alike"
)]
pub fn paste(pane: &mut Pane, text: &str) -> Option<Act> {
    if pane.ask.is_some() {
        return Some(Act::Say("Answer the question first.".to_owned()));
    }
    if let Some(path) = path(text) {
        return Some(Act::Attach(path));
    }
    Some(told(pane.write.insert(text)))
}

/// The path in a paste of one line, without quotes, escapes or `file://`.
pub fn path(text: &str) -> Option<String> {
    let line = text.trim();
    if line.is_empty() || line.len() > LONGEST || line.contains(['\n', '\r']) {
        return None;
    }
    if let Some(rest) = line.strip_prefix("file://") {
        let from = rest.find('/')?;
        let host = rest.get(..from)?;
        let near = host.is_empty() || host == "localhost";
        return near.then(|| decoded(rest.get(from..)?)).flatten();
    }
    let quoted = ['\'', '"']
        .iter()
        .find_map(|q| line.strip_prefix(*q)?.strip_suffix(*q));
    let words = match quoted {
        Some(inside) => inside.to_owned(),
        None => unescaped(line)?,
    };
    let start = words.starts_with('/') || words.starts_with("~/") || drive(&words);
    (start && words.len() > 1 && !words.starts_with("//")).then_some(words)
}

/// `C:\` or `C:/`.
fn drive(words: &str) -> bool {
    let mut chars = words.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.next() == Some(':')
        && matches!(chars.next(), Some('\\' | '/'))
}

/// A path as a terminal drops it: a space inside has a backslash before it. A
/// bare space means this is a sentence.
fn unescaped(line: &str) -> Option<String> {
    if drive(line) {
        return Some(line.to_owned());
    }
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next()?),
            ' ' | '\t' => return None,
            _ => out.push(c),
        }
    }
    Some(out)
}

fn decoded(path: &str) -> Option<String> {
    let mut out = Vec::with_capacity(path.len());
    let mut bytes = path.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let pair = [bytes.next()?, bytes.next()?];
            let digits = std::str::from_utf8(&pair).ok()?;
            out.push(u8::from_str_radix(digits, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    let path = String::from_utf8(out).ok()?;
    (!path.contains(char::is_control)).then_some(path)
}
