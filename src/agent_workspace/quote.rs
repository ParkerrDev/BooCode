//! Quoting for the two languages agent-ws writes: Lua strings for Hyprland
//! and shell words for the commands Hyprland starts. Both match the script
//! byte for byte, so a command line reads the same after the port.

use std::fmt::Write;

/// Characters Bash's `printf %q` puts a backslash before anywhere in a word.
const SPECIAL: &str = " !\"$&'(),*;<>?[\\]^`{|}";

/// A Lua string literal holding TEXT.
pub(super) fn lua(text: &str) -> String {
    let mut out = String::with_capacity(text.len().saturating_add(2));
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One shell word, quoted as Bash's `printf %q` quotes it.
pub(super) fn word(text: &str) -> String {
    if text.is_empty() {
        return "''".to_owned();
    }
    if text.chars().any(char::is_control) {
        return ansi_c(text);
    }
    let mut out = String::with_capacity(text.len().saturating_mul(2));
    let mut previous = None;
    for c in text.chars() {
        let first = previous.is_none();
        let special = SPECIAL.contains(c)
            || (c == '#' && first)
            || (c == '~' && (first || matches!(previous, Some(':' | '='))));
        if special {
            out.push('\\');
        }
        out.push(c);
        previous = Some(c);
    }
    out
}

/// Words as one shell command line, each quoted.
pub(super) fn words<S: AsRef<str>>(items: &[S]) -> String {
    items
        .iter()
        .map(|item| word(item.as_ref()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Bash's `$'...'` form, for words that hold control characters.
fn ansi_c(text: &str) -> String {
    let mut out = String::from("$'");
    for c in text.chars() {
        let escape = match c {
            '\x07' => "\\a",
            '\x08' => "\\b",
            '\x0b' => "\\v",
            '\x0c' => "\\f",
            '\n' => "\\n",
            '\r' => "\\r",
            '\t' => "\\t",
            '\x1b' => "\\E",
            '\\' => "\\\\",
            '\'' => "\\'",
            _ if c.is_control() => {
                let mut bytes = [0; 4];
                for byte in c.encode_utf8(&mut bytes).bytes() {
                    let _written = write!(out, "\\{byte:03o}");
                }
                continue;
            }
            _ => {
                out.push(c);
                continue;
            }
        };
        out.push_str(escape);
    }
    out.push('\'');
    out
}
