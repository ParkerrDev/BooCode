//! Preference checks from `src/interface.rs`, and Rust's own character
//! properties, which the provider name check relies on.

use crate::cases::{Rule, compose, malformed};
use omarchycode::interface::{Interface, Preset};
use std::fmt::Write;

type Inputs = Vec<Vec<Vec<u8>>>;
type Property = (&'static str, fn(char) -> bool);

fn outcome(interface: &Interface) -> Vec<u8> {
    match interface.validate() {
        Ok(()) => b"ok".to_vec(),
        Err(error) => error.to_string().into_bytes(),
    }
}

/// `Interface::validate` with one ordered model key: provider and model.
fn model_key(fields: &[&str]) -> Option<Vec<u8>> {
    let mut interface = Interface::default();
    let key = ((*fields.first()?).to_owned(), (*fields.get(1)?).to_owned());
    interface.models.order = vec![key];
    Some(outcome(&interface))
}

/// `Interface::validate` with one preset. The effort field is `-` for none
/// or `=` followed by the effort.
fn preset(fields: &[&str]) -> Option<Vec<u8>> {
    let effort = fields.get(2)?;
    let effort = match effort.strip_prefix('=') {
        Some(level) => Some(level.to_owned()),
        None if *effort == "-" => None,
        None => return None,
    };
    let mut interface = Interface::default();
    interface.models.presets = vec![Preset {
        provider: (*fields.first()?).to_owned(),
        model: (*fields.get(1)?).to_owned(),
        effort,
    }];
    Some(outcome(&interface))
}

/// `Interface::validate` with as many distinct valid entries as the five
/// decimal fields ask for: favorites, hidden, custom, order and presets.
fn limits(fields: &[&str]) -> Option<Vec<u8>> {
    let count = |i: usize| fields.get(i).and_then(|f| f.parse::<usize>().ok());
    let keys = |n: usize| (0..n).map(|i| ("p".to_owned(), format!("m{i}")));
    let mut interface = Interface::default();
    let m = &mut interface.models;
    m.favorites = keys(count(0)?).collect();
    m.hidden = keys(count(1)?).collect();
    m.custom = keys(count(2)?).collect();
    m.order = keys(count(3)?).collect();
    m.presets = keys(count(4)?)
        .map(|(provider, model)| Preset {
            provider,
            model,
            effort: None,
        })
        .collect();
    Some(outcome(&interface))
}

/// Every run of code points with each property Rust's `char` reports, as
/// `NAME FIRST LAST` lines.
fn char_props(_: &[&str]) -> Option<Vec<u8>> {
    let props: [Property; 5] = [
        ("alphabetic", char::is_alphabetic),
        ("lowercase", char::is_lowercase),
        ("uppercase", char::is_uppercase),
        ("white_space", char::is_whitespace),
        ("numeric", char::is_numeric),
    ];
    let mut out = String::new();
    for (name, has) in props {
        let mut start: Option<u32> = None;
        for code in 0..=0x11_0000_u32 {
            let now = char::from_u32(code).is_some_and(has);
            match (start, now) {
                (None, true) => start = Some(code),
                (Some(first), false) => {
                    writeln!(out, "{name} {first} {}", code.checked_sub(1)?).ok()?;
                    start = None;
                }
                _ => {}
            }
        }
    }
    Some(out.into_bytes())
}

const PROVIDERS: [&str; 34] = [
    "",
    " ",
    "openai",
    "OpenAI",
    "Open AI",
    "  x  ",
    "a_b",
    "a.b",
    "(x)",
    "a-b",
    "a/b",
    "a\tb",
    "a\u{3000}b",
    "\u{a0}",
    "\u{a0}x",
    "\u{3000}",
    "\u{65e5}\u{672c}",
    "\u{661}\u{662}\u{663}",
    "\u{2163}",
    "\u{bd}",
    "\u{1c5}",
    "\u{345}",
    "\u{300}",
    "a\u{200d}",
    "a\0",
    "\u{11de0}",
    "\u{16ff4}",
    "\u{295}",
    "\u{1f600}",
    "x+y",
    "a:b",
    "\u{2028}",
    "\u{e9}t\u{e9}",
    "_",
];

const MODELS: [&str; 30] = [
    "",
    "a",
    "gpt-5",
    "claude-opus-5-5",
    "a..b",
    "a.b",
    ".a",
    "-a",
    "_a",
    "a:/b",
    "a:b/c",
    "a#b@c+d",
    "\u{e9}",
    "a \u{e9}",
    "A1",
    "1a",
    "a b",
    "a\0",
    "models/gemini-2.5-pro",
    "a.",
    "a..",
    "a:/",
    "a:",
    ":a",
    "a//b",
    "a\u{661}",
    "a~b",
    "a,b",
    "a[1m]",
    "a%b",
];

fn key_inputs() -> Inputs {
    let mut out: Inputs = Vec::new();
    let text = |s: &str| s.as_bytes().to_vec();
    for provider in PROVIDERS {
        out.push(vec![text(provider), text("gpt-5")]);
    }
    for model in MODELS {
        out.push(vec![text("openai"), text(model)]);
    }
    for n in [47, 48, 49] {
        out.push(vec!["a".repeat(n).into_bytes(), text("m")]);
        out.push(vec![
            format!("{}\u{e9}", "a".repeat(n.saturating_sub(2))).into_bytes(),
            text("m"),
        ]);
    }
    for n in [191, 192, 193] {
        out.push(vec![text("p"), "m".repeat(n).into_bytes()]);
    }
    for bad in malformed() {
        out.push(vec![bad.clone(), text("m")]);
        out.push(vec![text("p"), bad]);
    }
    let providers = compose(0x5eed_000b, 400, 4, &PROVIDERS);
    let models = compose(0x5eed_000c, 400, 4, &MODELS);
    out.extend(providers.into_iter().zip(models).map(|(p, m)| vec![p, m]));
    out
}

fn preset_inputs() -> Inputs {
    let text = |s: &str| s.as_bytes().to_vec();
    let mut out: Inputs = Vec::new();
    let efforts = [
        "-",
        "=",
        "=high",
        "=low",
        "=xhigh",
        "=High",
        "=\u{e9}",
        "=max-1",
        "=low ",
        "=a1",
        "=abcdefghijklmnop",
        "=abcdefghijklmnopq",
        "=low{",
        "=`low",
        "=lo w",
        "x",
        "",
    ];
    for effort in efforts {
        out.push(vec![text("openai"), text("gpt-5"), text(effort)]);
    }
    out.push(vec![text(""), text("gpt-5"), text("-")]);
    out.push(vec![text("openai"), text("a..b"), text("=high")]);
    out.push(vec![text("openai"), text("a:/b"), text("-")]);
    out.push(vec![b"\xff".to_vec(), text("m"), text("-")]);
    out
}

fn limit_inputs() -> Inputs {
    let mut out: Inputs = Vec::new();
    let rows: [[usize; 5]; 12] = [
        [0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0],
        [1025, 0, 0, 0, 0],
        [0, 1024, 0, 0, 0],
        [0, 1025, 0, 0, 0],
        [0, 0, 256, 0, 0],
        [0, 0, 257, 0, 0],
        [0, 0, 0, 256, 0],
        [0, 0, 0, 257, 0],
        [0, 0, 0, 0, 8],
        [0, 0, 0, 0, 9],
        [1025, 0, 0, 0, 9],
    ];
    for row in rows {
        out.push(row.iter().map(|n| n.to_string().into_bytes()).collect());
    }
    out
}

/// Every preference check with its inputs.
#[must_use]
pub fn pieces() -> Vec<(Rule, Inputs)> {
    vec![
        (
            Rule::text("char_props", 1, char_props),
            vec![vec![Vec::new()]],
        ),
        (Rule::text("model_key", 2, model_key), key_inputs()),
        (Rule::text("preset", 3, preset), preset_inputs()),
        (Rule::text("pref_limits", 5, limits), limit_inputs()),
    ]
}
