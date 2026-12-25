//! Quote checks and the quoted prompt prefix from `src/citation.rs`.

use crate::cases::{Rule, compose, malformed};
use omarchycode::{Citation, QuoteSource};

type Inputs = Vec<Vec<Vec<u8>>>;

/// Quotes a draft may hold, plus one past the limit.
const MOST: usize = 17;

fn quote(text: &str, comment: &str) -> Citation {
    Citation {
        thread: 1,
        source: QuoteSource::Message {
            message: 1,
            version: 0,
        },
        prefix_hash: None,
        span: 0..1,
        text: text.to_owned(),
        comment: comment.to_owned(),
    }
}

/// `Citation::validate` on a location: thread, `message` or `stream`, the
/// message id or turn, the version, the prefix hash (`-` for none or `=`
/// and the hash), span start and span end. Numbers are decimal.
fn location(fields: &[&str]) -> Option<Vec<u8>> {
    let number = |i: usize| fields.get(i).and_then(|f| f.parse::<i64>().ok());
    let place = |i: usize| fields.get(i).and_then(|f| f.parse::<usize>().ok());
    let source = match *fields.get(1)? {
        "message" => QuoteSource::Message {
            message: number(2)?,
            version: number(3)?,
        },
        "stream" => QuoteSource::Stream {
            turn: (*fields.get(2)?).to_owned(),
        },
        _ => return None,
    };
    let hash = fields.get(4)?;
    let prefix_hash = match hash.strip_prefix('=') {
        Some(hex) => Some(hex.to_owned()),
        None if *hash == "-" => None,
        None => return None,
    };
    let mut q = quote("x", "");
    q.thread = number(0)?;
    q.source = source;
    q.prefix_hash = prefix_hash;
    q.span = place(5)?..place(6)?;
    Some(match q.validate() {
        Ok(()) => b"ok".to_vec(),
        Err(error) => error.to_string().into_bytes(),
    })
}

/// `Citation::prefix`: the quote count, then text and comment for each of
/// 17 quotes, unused ones empty. `ok` and the prefix, or `error` and why.
fn prefix(fields: &[&str]) -> Option<Vec<u8>> {
    let count = fields.first()?.parse::<usize>().ok()?;
    let mut quotes = Vec::new();
    for i in 0..count {
        let at = i.checked_mul(2)?.checked_add(1)?;
        quotes.push(quote(fields.get(at)?, fields.get(at.checked_add(1)?)?));
    }
    Some(match Citation::prefix(&quotes) {
        Ok(body) => format!("ok\n{body}").into_bytes(),
        Err(error) => format!("error\n{error}").into_bytes(),
    })
}

fn text(s: &str) -> Vec<u8> {
    s.as_bytes().to_vec()
}

const HASH: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

/// The location `base` with field `at` replaced by `value`.
fn edited(base: &[&str], at: usize, value: &str) -> Vec<Vec<u8>> {
    let mut row: Vec<Vec<u8>> = base.iter().map(|f| text(f)).collect();
    if let Some(slot) = row.get_mut(at) {
        *slot = text(value);
    }
    row
}

fn location_inputs() -> Inputs {
    let turn = "0123456789abcdef0123456789abcdef";
    let base = ["1", "message", "1", "0", "-", "0", "1"];
    let changes: [(usize, &str); 34] = [
        (0, "0"),
        (0, "-1"),
        (0, "9223372036854775807"),
        (2, "0"),
        (2, "-5"),
        (3, "-1"),
        (3, "7"),
        (4, "="),
        (4, "=af"),
        (5, "1"),
        (5, "2"),
        (6, "0"),
        (6, "33554432"),
        (6, "33554433"),
        (5, "33554431"),
        (6, "9223372036854775807"),
        (4, "=xyz"),
        (1, "stream"),
        (2, turn),
        (2, "0123456789ABCDEF0123456789ABCDEF"),
        (2, ""),
        (2, "0123456789abcdef0123456789abcde"),
        (2, "0123456789abcdef0123456789abcdefa"),
        (2, "0123456789abcdeg0123456789abcdef"),
        (2, "\u{e9}"),
        (4, "=-"),
        (3, "9223372036854775807"),
        (2, "9223372036854775807"),
        (0, "2"),
        (5, "0"),
        (6, "5"),
        (4, "=0"),
        (4, "=g"),
        (3, "0"),
    ];
    let mut out: Inputs = vec![base.iter().map(|f| text(f)).collect()];
    for (at, value) in [
        (5, "-1"),
        (6, "-2"),
        (0, "x"),
        (3, ""),
        (1, "other"),
        (4, "+"),
    ] {
        out.push(edited(&base, at, value));
    }
    for (at, value) in changes {
        out.push(edited(&base, at, value));
    }
    out.extend(hash_inputs(turn));
    out
}

/// Prefix hashes on both kinds of source: valid, uppercase, short, long
/// and with a bad digit.
fn hash_inputs(turn: &str) -> Inputs {
    let mut out: Inputs = Vec::new();
    for kind in ["message", "stream"] {
        for hash in [
            format!("={HASH}"),
            format!("={}", HASH.to_uppercase()),
            format!("={}", HASH.get(..63).unwrap_or_default()),
            format!("={HASH}0"),
            format!("={}g", HASH.get(..63).unwrap_or_default()),
            format!("= {}", HASH.get(..63).unwrap_or_default()),
        ] {
            let id = if kind == "stream" { turn } else { "3" };
            out.push(
                ["1", kind, id, "0", &hash, "0", "1"]
                    .iter()
                    .map(|f| text(f))
                    .collect(),
            );
        }
    }
    out
}

/// One prefix case: the given quotes, padded to 17 with empty pairs.
fn prefix_case(quotes: &[(String, String)]) -> Vec<Vec<u8>> {
    let mut row = vec![quotes.len().to_string().into_bytes()];
    for i in 0..MOST {
        let (t, c) = quotes.get(i).cloned().unwrap_or_default();
        row.push(t.into_bytes());
        row.push(c.into_bytes());
    }
    row
}

const TEXTS: [&str; 24] = [
    "",
    " ",
    "a",
    "a\0",
    "\u{3000}",
    "line1\nline2",
    "\n",
    "a\n",
    "\r\n",
    "\nx\n",
    "x\r\ny",
    "\u{a0}q\u{a0}",
    "> already",
    "\u{1f980}",
    "e\u{301}",
    "\u{2028}x",
    "x\u{85}",
    "\t",
    "\u{feff}",
    "two\n\nlines",
    "\u{e9}",
    "\0",
    "\\",
    "[x](y)",
];

const COMMENTS: [&str; 14] = [
    "",
    " ",
    "c",
    "  c  ",
    "\u{a0}c\u{3000}",
    "c\0",
    "\nc\n",
    "multi\nline",
    "\u{3000}",
    "\0",
    "c\r",
    "\u{1f980}",
    "c\n\n",
    " \n ",
];

fn sized(unit: &str, count: usize) -> String {
    unit.repeat(count)
}

fn limit_cases() -> Vec<Vec<(String, String)>> {
    let pair = |t: String, c: String| (t, c);
    let mut out = Vec::new();
    for n in [7_999, 8_000, 8_001] {
        out.push(vec![pair(sized("x", n), String::new())]);
        out.push(vec![pair("x".to_owned(), sized("c", n))]);
        out.push(vec![pair(sized("\u{e9}", n), String::new())]);
    }
    for n in [3_999, 4_000, 4_001] {
        out.push(vec![pair(sized("\u{1f980}", n), String::new())]);
        out.push(vec![pair(
            format!("{}x", sized("\u{1f980}", n)),
            String::new(),
        )]);
    }
    // Eight quotes of 16,004 bytes each, then one that ends the prefix at
    // exactly 131,072 bytes, or one byte past it.
    for tail in [3_035, 3_036, 3_037] {
        let mut list = vec![pair(sized("\u{1f980}", 4_000), String::new()); 8];
        list.push(pair(sized("x", tail), String::new()));
        out.push(list.clone());
        list.push(pair("late\0".to_owned(), String::new()));
        out.push(list);
    }
    out.push(vec![pair(sized("x\n", 4_000), String::new()); 9]);
    out.push(vec![pair(sized("\n", 8_000), String::new()); 2]);
    for n in [15, 16, 17] {
        out.push(vec![pair("q".to_owned(), "c".to_owned()); n]);
    }
    out.push(vec![
        pair("ok".to_owned(), String::new()),
        pair(" ".to_owned(), String::new()),
    ]);
    out
}

fn prefix_inputs() -> Inputs {
    let mut out: Inputs = vec![prefix_case(&[])];
    for count in ["18", "x", "-1", ""] {
        let mut row = prefix_case(&[]);
        if let Some(slot) = row.get_mut(0) {
            *slot = text(count);
        }
        out.push(row);
    }
    for t in TEXTS {
        for c in COMMENTS {
            out.push(prefix_case(&[(t.to_owned(), c.to_owned())]));
        }
    }
    for list in limit_cases() {
        out.push(prefix_case(&list));
    }
    let texts = compose(0x5eed_000d, 600, 6, &TEXTS);
    let comments = compose(0x5eed_000e, 600, 3, &COMMENTS);
    let pairs: Vec<(String, String)> = texts
        .iter()
        .zip(&comments)
        .map(|(t, c)| {
            let t = String::from_utf8_lossy(t).into_owned();
            (t, String::from_utf8_lossy(c).into_owned())
        })
        .collect();
    for chunk in pairs.chunks(3) {
        out.push(prefix_case(chunk));
    }
    for bad in malformed() {
        let mut row = prefix_case(&[("x".to_owned(), String::new())]);
        if let Some(slot) = row.get_mut(1) {
            *slot = bad;
        }
        out.push(row);
    }
    out
}

/// The quote rules with their inputs.
#[must_use]
pub fn pieces() -> Vec<(Rule, Inputs)> {
    vec![
        (Rule::text("quote_location", 7, location), location_inputs()),
        (Rule::text("quote_prefix", 35, prefix), prefix_inputs()),
    ]
}
