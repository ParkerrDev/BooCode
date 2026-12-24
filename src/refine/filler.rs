//! Taking out what speech leaves in a text, without a model.
use regex::Regex;
use std::sync::OnceLock;

/// Sounds, and words that stand alone between commas and say nothing.
const PATTERNS: [(&str, &str); 7] = [
    // "Um, " at the start and ", um," inside.
    (
        r"(?i)(^|[\s(])(?:u+m+|u+h+|uhm+|e+r+m+|hmm+)\b[,.]?(?:\s+|$)",
        "$1",
    ),
    (
        r"(?i),\s*(?:like|you know|i mean|basically|essentially|i guess|i don't know|or whatever)\s*,",
        ",",
    ),
    (
        r"(?i)([.!?\n]\s*|^)(?:so|yeah|okay|ok|well|like|basically|i mean|you know)(?:,\s*(?:so|yeah|like|basically))*,\s+",
        "$1",
    ),
    (r"(?i)\b(?:kind|sort) of like\b", "like"),
    (r"(?:,\s*){2,}", ", "),
    (r"[ \t]{2,}", " "),
    (r"[ \t]+([,.;:!?])", "$1"),
];

fn patterns() -> &'static [(Regex, &'static str)] {
    static ALL: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    ALL.get_or_init(|| {
        PATTERNS
            .iter()
            .filter_map(|(p, with)| Some((Regex::new(p).ok()?, *with)))
            .collect()
    })
}

fn same(a: &str, b: &str) -> bool {
    let bare = |w: &str| {
        w.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let (a, b) = (bare(a), bare(b));
    !a.is_empty() && a == b
}

/// "they need, they need to" says it once.
fn once(line: &str) -> String {
    let words: Vec<&str> = line.split(' ').collect();
    let mut out: Vec<&str> = Vec::with_capacity(words.len());
    for word in words {
        out.push(word);
        for span in (1..=5_usize).rev() {
            let Some(from) = out.len().checked_sub(span.saturating_mul(2)) else {
                continue;
            };
            let (first, again) = out.get(from..).unwrap_or_default().split_at(span);
            // One word said twice can be meant: "that that", "very very".
            let long = span > 1 || first.iter().any(|w| w.ends_with(','));
            let ends = |w: &&&str| w.ends_with(['.', '!', '?', ':', ';']);
            let twice = first.iter().zip(again).all(|(a, b)| same(a, b));
            if long && twice && !first.iter().any(|w| ends(&w)) {
                let kept: Vec<&str> = again.to_vec();
                out.truncate(from);
                out.extend(kept);
                break;
            }
        }
    }
    out.join(" ")
}

fn capital(line: &str) -> String {
    let mut chars = line.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The text without its filler. Code between fences stays as it is.
#[must_use]
pub fn tidy(text: &str) -> String {
    let mut code = false;
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            code = !code;
            out.push(line.into());
            continue;
        }
        if code || line.starts_with("    ") || line.contains('`') {
            out.push(line.into());
            continue;
        }
        let mut clean = line.to_owned();
        for _ in 0..3 {
            let before = clean.clone();
            for (pattern, with) in patterns() {
                clean = pattern.replace_all(&clean, *with).into_owned();
            }
            clean = once(&clean);
            if clean == before {
                break;
            }
        }
        let clean = clean.trim();
        let began = line
            .trim_start()
            .chars()
            .next()
            .is_some_and(char::is_uppercase);
        if clean != line.trim() && began {
            out.push(capital(clean));
        } else {
            out.push(if clean == line.trim() {
                line.trim_end().into()
            } else {
                clean.into()
            });
        }
    }
    out.join("\n").trim().to_owned()
}
