//! Model name rules from `src/names.rs`, and Rust's own case mapping, which
//! `capitalized` relies on.

use crate::cases::{Rule, compose, malformed};
use omarchycode::names;
use std::fmt::Write;

type Inputs = Vec<Vec<Vec<u8>>>;

/// `names::model_name`: one field, always a value.
fn model_name(fields: &[&str]) -> Option<Vec<u8>> {
    Some(names::model_name(fields.first()?).into_bytes())
}

/// `names::short_name`: the name, then the native family prefixes joined
/// with `|`.
fn short_name(fields: &[&str]) -> Option<Vec<u8>> {
    let native: Vec<&str> = fields
        .get(1)?
        .split('|')
        .filter(|p| !p.is_empty())
        .collect();
    names::short_name(fields.first()?, &native).map(String::into_bytes)
}

/// Every code point that `to_uppercase` or `to_lowercase` changes, as
/// `CODE:UPPER/LOWER` lines of decimal code points.
fn case_table(_: &[&str]) -> Option<Vec<u8>> {
    let mut out = String::new();
    for c in (0..=0x10_ffff_u32).filter_map(char::from_u32) {
        let upper: Vec<String> = c.to_uppercase().map(|u| u32::from(u).to_string()).collect();
        let lower: Vec<String> = c.to_lowercase().map(|l| u32::from(l).to_string()).collect();
        let same = |list: &[String]| list == [u32::from(c).to_string()];
        if !same(&upper) || !same(&lower) {
            writeln!(
                out,
                "{}:{}/{}",
                u32::from(c),
                upper.join(" "),
                lower.join(" ")
            )
            .ok()?;
        }
    }
    Some(out.into_bytes())
}

const SLUGS: [&str; 52] = [
    "opus",
    "sonnet",
    "haiku",
    "fable",
    "Opus",
    "opus ",
    "claude-opus-5-5",
    "claude-opus-4-1-20250805",
    "claude-sonnet-4-5[1m]",
    "claude-opus-4-10",
    "claude-opus-4-100",
    "claude-opus-4",
    "claude-3-5-sonnet",
    "claude-fable-5-2",
    "CLAUDE-OPUS-5-5",
    "Claude-Haiku-5-5",
    "claude-opus-5-5x",
    "claude-opus-5-[1m]",
    "claude-opus-5-5--x",
    "claude-opus-5-5-",
    "claude-op-us-5-5",
    "gpt-6.3-astra",
    "gpt-4o",
    "gpt-4o-mini",
    "gpt-5-codex",
    "GPT-5",
    "gpt-",
    "gpt-x",
    "gpt5",
    "openai/gpt-5",
    "anthropic/claude-opus-4-1",
    "a/b/claude-haiku-4-5",
    "/gemini-2",
    "gemini-2.5-pro",
    "grok-4",
    "composer-1",
    "gemini-x",
    "grok-",
    "composer-",
    "claude-opus-5-5-\u{df}eta",
    "claude-opus-5-5-\u{e9}clair",
    "gemini-2-\u{1c6}",
    "grok-4-\u{fb01}x",
    "gemini-1-\u{149}",
    "claude-opus-5-5-i\u{307}",
    "composer-1-\u{a7d3}",
    "grok-4-\u{3c3}\u{3c2}",
    "gemini-2-\u{16ebb}",
    "gpt-4-\u{e9}t\u{e9}",
    "",
    "-",
    "claude-",
];

const SLUG_PIECES: [&str; 26] = [
    "claude-",
    "opus-",
    "sonnet-",
    "gpt-",
    "gemini-",
    "grok-",
    "composer-",
    "5",
    "-",
    "x",
    "\u{e9}",
    "\u{df}",
    "/",
    "[1m]",
    "4",
    "o",
    ".",
    "mini",
    "10",
    "a",
    "B",
    "\u{3000}",
    " ",
    "\u{fb01}",
    "ǆ",
    "0",
];

const NAMES: [&str; 40] = [
    "Claude Opus 5.5",
    "Anthropic: Claude Sonnet 4.5",
    "OpenAI: GPT-5 Mini",
    "lower: x",
    "A: ",
    "A:  x",
    "Vendor Name That Is Way Too Long: X",
    "Vendor Name That Is 25 Ok: X",
    "Google: Gemini 2.5 Pro (preview)",
    "GPT-4o",
    "GPT 5",
    "Gemini 2.5 Flash",
    "Muse Spark",
    "Grok 4 Fast",
    "Claude 3.5 Sonnet",
    "Claude (new) v2",
    "Claude",
    "Claude ",
    "Claude Pro",
    "GPT-mini-high",
    "Unknown Model",
    "",
    "Grok\u{3000}4",
    "Grok 4\u{3000}Heavy",
    "Claude Opus 4.1 (thinking)",
    "Claude (Opus) 4",
    "Gemini v2.5",
    "Gemini 2.5.1.0",
    "GPT-4o-mini",
    "GPT-5.1-codex-max",
    "Claude ((nested) x) y",
    "Claude )x(",
    "Muse 1a",
    "Muse 1ab",
    "Muse V1",
    "Grok Ultra",
    "Claude Sonnet 4.5 [1m]",
    "É: Claude Opus",
    "X&Y.z_w-v q: GPT 5",
    "Claude \u{e9}t\u{e9}",
];

const NATIVE: [&str; 7] = [
    "",
    "Claude ",
    "GPT-|GPT ",
    "Gemini ",
    "Muse ",
    "Grok ",
    "Claude |GPT-|GPT |Gemini |Muse |Grok ",
];

const NAME_PIECES: [&str; 24] = [
    "Claude ",
    "GPT-",
    "GPT ",
    "Gemini ",
    "Muse ",
    "Grok ",
    "Anthropic: ",
    "pro",
    "mini",
    "5.5",
    "v4",
    "4o",
    "(",
    ")",
    " ",
    "-",
    "\u{3000}",
    "x",
    "Fast",
    "\u{e9}",
    "Max",
    ".",
    "1",
    "Opus",
];

/// Characters whose uppercase is longer, shorter or more than one character.
const UPPER_EDGES: [&str; 14] = [
    "\u{fb03}x",
    "\u{390}",
    "\u{149}",
    "\u{1f0}",
    "\u{1c6}",
    "\u{1c5}",
    "\u{10428}",
    "\u{1e921}",
    "\u{2c65}",
    "\u{23a}",
    "\u{1fb3}",
    "\u{1f80}",
    "\u{587}",
    "\u{df}",
];

/// Slugs at the part and character limits, and capitals of every length.
fn slug_limits() -> Vec<String> {
    let mut list: Vec<String> = [
        "Fable",
        "FABLE",
        "Sonnet",
        "HAIKU",
        "gpt-5-z",
        "gpt-4o-zeta-yak",
    ]
    .map(str::to_owned)
    .to_vec();
    for k in 26..=34 {
        list.push(format!("gemini-2{}", "-b".repeat(k)));
        list.push(format!("claude-opus-5-5{}", "-b".repeat(k)));
        list.push(format!("claude-x{}", "-b".repeat(k)));
    }
    for k in 44..=50 {
        list.push(format!("gpt-5{}", "-b".repeat(k)));
        list.push(format!("gpt-55{}", "-b".repeat(k)));
    }
    for edge in UPPER_EDGES {
        list.push(format!("gemini-2-{edge}"));
        list.push(format!("claude-{edge}-5-5"));
        list.push(format!("gpt-5-{edge}"));
    }
    list
}

fn slug_inputs() -> Inputs {
    let mut list: Vec<Vec<u8>> = SLUGS.iter().map(|s| s.as_bytes().to_vec()).collect();
    list.extend(slug_limits().into_iter().map(String::into_bytes));
    list.push(format!("gpt-{}", "a-".repeat(80)).into_bytes());
    list.push(format!("claude-opus-5-5{}", "-x".repeat(40)).into_bytes());
    list.push(format!("gemini-2{}", "-\u{e9}".repeat(40)).into_bytes());
    list.extend(malformed());
    list.extend(compose(0x5eed_0005, 2500, 10, &SLUG_PIECES));
    for width in 91..=97 {
        for c in ["é", "日", "🦀", "e\u{301}"] {
            list.push(format!("team/gpt-7-{}-z", c.repeat(width)).into_bytes());
        }
    }
    list.into_iter().map(|f| vec![f]).collect()
}

/// The variant words, spelled as a name may spell them.
const VARIANT_WORDS: [&str; 32] = [
    "pro",
    "flash",
    "mini",
    "max",
    "lite",
    "nano",
    "ultra",
    "plus",
    "fast",
    "turbo",
    "preview",
    "latest",
    "thinking",
    "reasoning",
    "build",
    "code",
    "image",
    "vision",
    "audio",
    "live",
    "custom",
    "tools",
    "exp",
    "experimental",
    "chat",
    "tts",
    "stt",
    "non",
    "transcribe",
    "TRANSCRIBE",
    "transcribes",
    "experimentalx",
];

/// Names at the word, piece and dotted part limits.
fn name_limits() -> Vec<String> {
    let mut list = Vec::new();
    for word in VARIANT_WORDS {
        list.push(format!("Grok {word}"));
        list.push(format!("Gemini 2.5 {word}"));
    }
    for k in 29..=34 {
        list.push(format!("Grok {}Astra", "1-".repeat(k)));
        list.push(format!("Grok {}pro", "1-".repeat(k)));
        list.push(format!("Grok 4 ({}) Astra", "x".repeat(k)));
        let dotted = vec!["1"; k].join(".");
        for tail in ["", ".x", ".+", "x", "xy"] {
            list.push(format!("Grok {dotted}{tail}"));
            list.push(format!("Grok v{dotted}{tail}"));
        }
    }
    list
}

fn name_inputs() -> Inputs {
    let mut names: Vec<Vec<u8>> = NAMES.iter().map(|s| s.as_bytes().to_vec()).collect();
    names.extend(SLUGS.iter().map(|s| names::model_name(s).into_bytes()));
    names.push(format!("Claude {}", "x-".repeat(40)).into_bytes());
    names.push(format!("Gemini {}", "1.".repeat(40)).into_bytes());
    names.extend(malformed());
    names.extend(compose(0x5eed_0006, 2500, 8, &NAME_PIECES));
    let mut out = Vec::new();
    for name in name_limits() {
        for native in ["", "Grok |Gemini "] {
            out.push(vec![name.clone().into_bytes(), native.as_bytes().to_vec()]);
        }
    }
    for (i, name) in names.into_iter().enumerate() {
        for k in [0, 3] {
            let pick = i.checked_add(k).and_then(|n| n.checked_rem(NATIVE.len()));
            let native = pick.and_then(|n| NATIVE.get(n)).copied().unwrap_or("");
            out.push(vec![name.clone(), native.as_bytes().to_vec()]);
        }
    }
    for separator in [
        "\u{85}", "\u{a0}", "\u{200b}", "\u{2003}", "\u{2028}", "\u{3000}",
    ] {
        for tail in ["a-b", "4o", "pro", "v5.0", "🦀-日"] {
            for native in ["", "GPT-"] {
                let name = format!("Brand: GPT-{separator}{tail}");
                out.push(vec![name.into_bytes(), native.as_bytes().to_vec()]);
            }
        }
    }
    out
}

/// Every model name rule with its inputs.
#[must_use]
pub fn pieces() -> Vec<(Rule, Inputs)> {
    vec![
        (
            Rule::text("case_table", 1, case_table),
            vec![vec![Vec::new()]],
        ),
        (Rule::text("model_name", 1, model_name), slug_inputs()),
        (Rule::text("short_name", 2, short_name), name_inputs()),
    ]
}
