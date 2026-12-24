//! Slopalytics ships its model snapshot as a JavaScript object literal inside
//! the page's script. This reads that one literal as JSON without running any
//! of the script: keys become strings, template strings become JSON strings,
//! `!0` and `!1` become booleans and `.5` becomes `0.5`. Anything else, such
//! as a template string with a substitution, is rejected.
use crate::{Error, Result, check};
use serde_json::Value;
use std::fmt::Write;

/// The largest literal accepted, far above the 350 KB snapshot of December 2026.
const LIMIT: usize = 4_194_304;

fn broken(reason: &str) -> Error {
    Error::Invalid(format!("Slopalytics changed its page format ({reason})"))
}

/// The object literal that starts at the first `marker` in `code`.
pub(super) fn object_at(code: &str, marker: &str) -> Result<Value> {
    let start = code.find(marker).ok_or_else(|| broken("no snapshot"))?;
    let rest = code.get(start..).ok_or_else(|| broken("no snapshot"))?;
    let end = closing(rest)?;
    let literal = rest.get(..end).ok_or_else(|| broken("cut short"))?;
    Ok(serde_json::from_str(&to_json(literal)?)?)
}

/// The length of the balanced object at the start of `text`.
fn closing(text: &str) -> Result<usize> {
    let mut depth = 0_usize;
    let mut quoted = false;
    let mut escaped = false;
    for (at, ch) in text.char_indices().take(LIMIT) {
        if quoted {
            match (escaped, ch) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '`') => quoted = false,
                _ => (),
            }
            continue;
        }
        match ch {
            '`' => quoted = true,
            '{' | '[' => depth = depth.saturating_add(1),
            '}' | ']' => {
                depth = depth.checked_sub(1).ok_or_else(|| broken("unbalanced"))?;
                if depth == 0 {
                    return at.checked_add(1).ok_or_else(|| broken("too long"));
                }
            }
            _ => (),
        }
    }
    Err(broken("unterminated snapshot"))
}

/// One template string, from after its opening backtick, as JSON text.
fn template(
    chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>,
    out: &mut String,
) -> Result<()> {
    out.push('"');
    for _ in 0..LIMIT {
        let (_, ch) = chars.next().ok_or_else(|| broken("unterminated string"))?;
        match ch {
            '`' => {
                out.push('"');
                return Ok(());
            }
            '$' if chars.peek().is_some_and(|(_, next)| *next == '{') => {
                return Err(broken("computed text"));
            }
            '\\' => {
                let (_, next) = chars.next().ok_or_else(|| broken("unterminated string"))?;
                match next {
                    '"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't' | 'u' => {
                        out.push('\\');
                        out.push(next);
                    }
                    other => push_text(out, other),
                }
            }
            other => push_text(out, other),
        }
    }
    Err(broken("string too long"))
}

fn push_text(out: &mut String, ch: char) {
    match ch {
        '"' => out.push_str("\\\""),
        '\\' => out.push_str("\\\\"),
        c if c.is_control() => {
            write!(out, "\\u{:04x}", u32::from(c)).ok();
        }
        c => out.push(c),
    }
}

/// A bare word: a key, or one of the three JSON literals.
fn word(chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>, first: char, out: &mut String) {
    let mut name = String::from(first);
    while let Some((_, ch)) = chars.peek().copied() {
        if !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '$') || name.len() > 64 {
            break;
        }
        name.push(ch);
        chars.next();
    }
    if matches!(name.as_str(), "null" | "true" | "false") {
        out.push_str(&name);
    } else {
        out.push('"');
        out.push_str(&name);
        out.push('"');
    }
}

fn to_json(literal: &str) -> Result<String> {
    check(literal.len() <= LIMIT, "Slopalytics snapshot is too large")?;
    let mut out = String::with_capacity(literal.len().saturating_add(literal.len() / 4));
    let mut chars = literal.char_indices().peekable();
    for _ in 0..LIMIT {
        let Some((_, ch)) = chars.next() else {
            return Ok(out);
        };
        match ch {
            '`' => template(&mut chars, &mut out)?,
            '!' => match chars.next() {
                Some((_, '0')) => out.push_str("true"),
                Some((_, '1')) => out.push_str("false"),
                _ => return Err(broken("expression")),
            },
            '.' => {
                if !out.ends_with(|p: char| p.is_ascii_digit()) {
                    out.push('0');
                }
                out.push('.');
            }
            c if c.is_ascii_alphabetic() || c == '_' || c == '$' => {
                if out.ends_with(|p: char| p.is_ascii_digit() || p == '.') {
                    // An exponent such as `1e6` stays part of its number.
                    out.push(c);
                } else {
                    word(&mut chars, c, &mut out);
                }
            }
            '{' | '}' | '[' | ']' | ':' | ',' | '+' | '-' => out.push(ch),
            c if c.is_ascii_digit() || c.is_whitespace() => out.push(c),
            _ => return Err(broken("unexpected character")),
        }
    }
    Err(broken("too long"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_snapshot_literal_and_nothing_after_it() -> Result<()> {
        let code = r"var x=1;var Ft={fetchedAt:`2026-12-12T23:32:40Z`,models:[{id:`a`,open:!0,old:!1,intelligence:.5,cost:null,context:1e6,low:-.25,tokens:140712.97,tiny:1e-7,name:`Say \`hi\` \u00e9 'q' \q`}]},next={a:1};";
        let value = object_at(code, "{fetchedAt:`")?;
        assert_eq!(
            value,
            json!({"fetchedAt":"2026-12-12T23:32:40Z","models":[{"id":"a","open":true,"old":false,"intelligence":0.5,"cost":null,"context":1e6,"low":-0.25,"tokens":140_712.97,"tiny":1e-7,"name":"Say `hi` \u{e9} 'q' q"}]})
        );
        Ok(())
    }

    #[test]
    fn computed_values_and_missing_snapshots_are_rejected() {
        assert!(object_at("{fetchedAt:`a`,b:`${x}`}", "{fetchedAt:`").is_err());
        assert!(object_at("{fetchedAt:`a`,b:f(1)}", "{fetchedAt:`").is_err());
        assert!(object_at("{fetchedAt:`a`,b:[1,2}", "{fetchedAt:`").is_err());
        assert!(object_at("var y={}", "{fetchedAt:`").is_err());
    }
}
