//! Thread link rules from `src/thread_link.rs`.

use crate::cases::{Rule, compose, malformed, mutate};
use omarchycode::thread_link::{self, ThreadLink};
use std::fmt::Write;

type Inputs = Vec<Vec<Vec<u8>>>;

const LINK: &str = "p3code://thread/0123456789abcdef0011223344556677/42";

/// Characters that matter to links and their Markdown forms.
const PIECES: [&str; 24] = [
    "p3code://thread/0123456789abcdef0011223344556677/7",
    "p3code://thread/ffffffffffffffffffffffffffffffff/9223372036854775807",
    "p3code://thread/",
    "[",
    "]",
    "(",
    ")",
    "](",
    "<",
    ">",
    "\\",
    "\n",
    "\r",
    " ",
    "x",
    "0",
    "/",
    "-",
    "%",
    "é",
    "\u{3000}",
    "\u{85}",
    "label",
    "\t",
];

fn link_text(link: &ThreadLink) -> String {
    format!("{:032x} {}", link.workspace, link.thread)
}

/// `ThreadLink::parse`: the workspace and thread, or none.
fn parse(fields: &[&str]) -> Option<Vec<u8>> {
    let link = ThreadLink::parse(fields.first()?)?;
    Some(link_text(&link).into_bytes())
}

/// `ThreadLink::markdown`: the first field is the workspace in hex and the
/// thread, the second the title.
fn markdown(fields: &[&str]) -> Option<Vec<u8>> {
    let (hex, thread) = fields.first()?.split_once(' ')?;
    let link = ThreadLink {
        workspace: u128::from_str_radix(hex, 16).ok()?,
        thread: thread.parse().ok()?,
    };
    Some(link.markdown(fields.get(1)?).into_bytes())
}

/// `thread_link::find`: one line per link, `START END WORKSPACE THREAD`
/// and the label after `=`, or `-` without one.
fn find(fields: &[&str]) -> Option<Vec<u8>> {
    let mut out = String::new();
    for found in thread_link::find(fields.first()?) {
        let (start, end) = (found.range.start, found.range.end);
        write!(out, "{start} {end} {} ", link_text(&found.link)).ok()?;
        match found.label {
            Some(label) => writeln!(out, "={label}").ok()?,
            None => out.push_str("-\n"),
        }
    }
    Some(out.into_bytes())
}

fn parse_inputs() -> Inputs {
    let mut list: Vec<Vec<u8>> = [
        LINK,
        "  p3code://thread/0123456789abcdef0011223344556677/42\n",
        "\u{3000}p3code://thread/0123456789abcdef0011223344556677/42\u{85}",
        "\u{feff}p3code://thread/0123456789abcdef0011223344556677/42",
        "p3code://thread/0123456789abcdef0011223344556677/42\u{200b}",
        "p3code://thread/0123456789ABCDEF0011223344556677/42",
        "p3code://thread/0123456789abcdef001122334455667/42",
        "p3code://thread/0123456789abcdef00112233445566778/42",
        "p3code://thread/0123456789abcdef0011223344556677/042",
        "p3code://thread/0123456789abcdef0011223344556677/0",
        "p3code://thread/0123456789abcdef0011223344556677/",
        "p3code://thread/0123456789abcdef0011223344556677",
        "p3code://thread/0123456789abcdef0011223344556677/9223372036854775807",
        "p3code://thread/0123456789abcdef0011223344556677/9223372036854775808",
        "p3code://thread/0123456789abcdef0011223344556677/99999999999999999999",
        "p3code://thread/0123456789abcdef0011223344556677/1234567890123456789012",
        "p3code://thread/0123456789abcdef0011223344556677/-1",
        "p3code://thread/0123456789abcdef0011223344556677/+1",
        "p3code://thread/0123456789abcdef0011223344556677/42 x",
        "p3code://thread/0123456789abcdef0011223344556677/42.",
        "p3code://thread/0123456789abcdef0011223344556677/42é",
        "p3code://thread/0123456789abcdef0011223344556677/\u{661}",
        "p3code://thread/g123456789abcdef0011223344556677/42",
        "p3code://thread/éé23456789abcdef0011223344556677/42",
        "P3CODE://thread/0123456789abcdef0011223344556677/42",
        "p3code://pair#2~x",
        "p3code://thread/",
        "",
        " ",
    ]
    .iter()
    .map(|s| s.as_bytes().to_vec())
    .collect();
    for tail in [
        "x", "/", "_", "-", "%", "Z", "9", ".", ")", ">", "]", "#", "?",
    ] {
        list.push(format!("{LINK}{tail}").into_bytes());
    }
    list.push(format!("{}{LINK}{}", " ".repeat(5000), "\u{2028}".repeat(300)).into_bytes());
    list.extend(malformed());
    let edits = [
        "0", "9", "a", "f", "A", "/", " ", "é", "\u{a0}", "x", "-", "\n",
    ];
    list.extend(mutate(0x5eed_0002, 1500, LINK, &edits));
    list.into_iter().map(|f| vec![f]).collect()
}

fn markdown_inputs() -> Inputs {
    let heads = [
        "0123456789abcdef0011223344556677 42",
        "00000000000000000000000000000000 1",
        "ffffffffffffffffffffffffffffffff 9223372036854775807",
        "00000000000000000000000000000001 -9223372036854775808",
        "0000000000000000000000000000000a 0",
    ];
    let mut titles: Vec<Vec<u8>> = [
        "",
        " ",
        "Fix [the] login\\flow",
        "Line one\nline two",
        "\t tabs and spaces \r\n",
        "\u{3000}wide\u{3000}",
        "\u{a0}nbsp\u{a0}",
        "\u{85}next line\u{85}",
        "\u{9f}\u{80}\u{7f}\u{1f}\0",
        "\u{2028}sep\u{2029}",
        "\u{feff}bom",
        "]]]][[[[\\\\",
        "日本語のタイトル",
        "🦀 crab 🦀",
    ]
    .iter()
    .map(|s| s.as_bytes().to_vec())
    .collect();
    titles.push("é".repeat(600).into_bytes());
    titles.push(format!("{}[x]", "a".repeat(510)).into_bytes());
    titles.push(format!("{}\u{3000}tail", "b".repeat(511)).into_bytes());
    titles.push("\\".repeat(700).into_bytes());
    titles.extend(malformed());
    titles.extend(compose(0x5eed_0003, 400, 30, &PIECES));
    let mut out = Vec::new();
    for (i, title) in titles.into_iter().enumerate() {
        let head = heads
            .get(i.checked_rem(heads.len()).unwrap_or(0))
            .copied()
            .unwrap_or("0 0");
        out.push(vec![head.as_bytes().to_vec(), title]);
    }
    out
}

fn find_inputs() -> Inputs {
    let a = "p3code://thread/0123456789abcdef0011223344556677/1";
    let b = "p3code://thread/0123456789abcdef0011223344556677/2";
    let mut list: Vec<Vec<u8>> = vec![
        format!("See {a}. Then <{b}> and [Fix \\[the\\] login\\\\flow]({a}) too, not x{a}"),
        format!("[{a}]({b})"),
        format!("[a]({a}) [b]({b})"),
        format!("[unclosed ({a})"),
        format!("[line\nbreak]({a})"),
        format!("\\[escaped]({a})"),
        format!("[tail\\]({a})"),
        format!("<{a}>{b}"),
        format!("<{a}x>"),
        format!("{a}{b}"),
        format!("{a}/{b}"),
        format!("[[nested]({a})]({b})"),
        format!("[{}]({a})", "x".repeat(2100)),
        format!("[{}]({a})", "é".repeat(1100)),
        String::new(),
        "no links here".to_owned(),
    ]
    .into_iter()
    .map(String::into_bytes)
    .collect();
    list.push(format!("{a} ").repeat(70).into_bytes());
    list.push("p3code://thread/ ".repeat(300).into_bytes());
    list.push(format!("{}{a}", "p3code://thread/x ".repeat(260)).into_bytes());
    list.extend(malformed());
    list.extend(compose(0x5eed_0004, 3000, 24, &PIECES));
    list.into_iter().map(|f| vec![f]).collect()
}

/// Every thread link rule with its inputs.
#[must_use]
pub fn pieces() -> Vec<(Rule, Inputs)> {
    vec![
        (
            Rule {
                name: "link_parse",
                fields: 1,
                run: parse,
            },
            parse_inputs(),
        ),
        (
            Rule {
                name: "link_markdown",
                fields: 2,
                run: markdown,
            },
            markdown_inputs(),
        ),
        (
            Rule {
                name: "link_find",
                fields: 1,
                run: find,
            },
            find_inputs(),
        ),
    ]
}
