//! Case files shared by every piece: framing, review lines and inputs that
//! every text rule must see (malformed UTF-8 and seeded samples).

use anyhow::{Context, Result};
use std::{fs, path::Path};

/// How a rule takes its fields. Each call returns the payload, or `None`
/// when the rule itself rejects the case.
pub enum Run {
    /// Every field as `&str`: a field that is not UTF-8 is tagged `!`.
    Text(fn(&[&str]) -> Option<Vec<u8>>),
    /// Every field as raw bytes, for rules that read files or binary data.
    Bytes(fn(&[&[u8]]) -> Option<Vec<u8>>),
}

/// One rule under test: its file name, its field count and the Rust call.
pub struct Rule {
    pub name: &'static str,
    pub fields: usize,
    pub run: Run,
}

impl Rule {
    /// A rule over UTF-8 text fields.
    pub const fn text(
        name: &'static str,
        fields: usize,
        run: fn(&[&str]) -> Option<Vec<u8>>,
    ) -> Self {
        Self {
            name,
            fields,
            run: Run::Text(run),
        }
    }

    /// A rule over raw byte fields.
    pub const fn bytes(
        name: &'static str,
        fields: usize,
        run: fn(&[&[u8]]) -> Option<Vec<u8>>,
    ) -> Self {
        Self {
            name,
            fields,
            run: Run::Bytes(run),
        }
    }

    /// The tagged result of the rule on `fields`.
    fn result(&self, fields: &[Vec<u8>]) -> Vec<u8> {
        let value = match self.run {
            Run::Text(run) => {
                let text: Option<Vec<&str>> =
                    fields.iter().map(|f| std::str::from_utf8(f).ok()).collect();
                let Some(text) = text else {
                    return b"!".to_vec();
                };
                run(&text)
            }
            Run::Bytes(run) => {
                let bytes: Vec<&[u8]> = fields.iter().map(Vec::as_slice).collect();
                run(&bytes)
            }
        };
        match value {
            Some(value) => [b"=".as_slice(), &value].concat(),
            None => b"-".to_vec(),
        }
    }
}

#[derive(Default)]
pub struct Cases {
    input: Vec<u8>,
    output: Vec<u8>,
    review: String,
    count: usize,
}

fn frame(into: &mut Vec<u8>, bytes: &[u8]) -> Result<()> {
    let len = u32::try_from(bytes.len()).context("field over 4 GiB")?;
    into.extend_from_slice(&len.to_le_bytes());
    into.extend_from_slice(bytes);
    Ok(())
}

/// The first 256 bytes as lowercase hexadecimal.
fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(512);
    for b in bytes.iter().take(256) {
        for nibble in [b >> 4, b & 15] {
            out.push(
                DIGITS
                    .get(usize::from(nibble))
                    .map_or('?', |&d| char::from(d)),
            );
        }
    }
    out
}

fn review_field(bytes: &[u8]) -> serde_json::Value {
    match std::str::from_utf8(bytes) {
        Ok(text) if text.len() <= 512 => serde_json::Value::from(text),
        Ok(text) => {
            serde_json::json!({ "bytes": text.len(), "head": text.chars().take(64).collect::<String>() })
        }
        Err(_) => serde_json::json!({ "hex": hex(bytes) }),
    }
}

impl Cases {
    /// Run `rule` on `fields` and record the case and its result.
    /// # Errors
    /// Rejects a case with the wrong field count or an oversized field.
    pub fn push(&mut self, rule: &Rule, fields: &[Vec<u8>]) -> Result<()> {
        anyhow::ensure!(
            fields.len() == rule.fields,
            "{} takes {} fields",
            rule.name,
            rule.fields
        );
        self.record(fields, &rule.result(fields))
    }

    /// Record a fallible operation after observing it in an isolated workspace.
    pub fn observed<const N: usize>(&mut self, fields: [&str; N], value: &str) -> Result<()> {
        let input = fields.map(|s| s.as_bytes().to_vec());
        self.record(&input, &[b"=".as_slice(), value.as_bytes()].concat())
    }

    /// Invalid text must be rejected before any operation runs.
    pub fn invalid<const N: usize>(&mut self, fields: [&str; N]) -> Result<()> {
        for index in 0..N {
            let mut input = fields.map(|s| s.as_bytes().to_vec());
            input.get_mut(index).context("fixture index")?.push(0xff);
            self.record(&input, b"!")?;
        }
        Ok(())
    }

    fn record(&mut self, fields: &[Vec<u8>], result: &[u8]) -> Result<()> {
        for field in fields {
            frame(&mut self.input, field)?;
        }
        frame(&mut self.output, result)?;
        let line = serde_json::json!({
            "case": self.count,
            "in": fields.iter().map(|f| review_field(f)).collect::<Vec<_>>(),
            "out": review_field(result),
        });
        self.review.push_str(&line.to_string());
        self.review.push('\n');
        self.count = self.count.saturating_add(1);
        Ok(())
    }

    /// Write `NAME.in`, `NAME.out` and `NAME.jsonl` and return the case count.
    /// # Errors
    /// Returns filesystem errors.
    pub fn save(&self, dir: &Path, name: &str) -> Result<usize> {
        fs::write(dir.join(format!("{name}.in")), &self.input)?;
        fs::write(dir.join(format!("{name}.out")), &self.output)?;
        fs::write(dir.join(format!("{name}.jsonl")), &self.review)?;
        Ok(self.count)
    }
}

/// Byte strings that are not UTF-8, and valid ones at the edges of the
/// encoding. Rust rejects the first kind before any `&str` rule runs.
#[must_use]
pub fn malformed() -> Vec<Vec<u8>> {
    let list: [&[u8]; 26] = [
        b"\xff",
        b"\xfe",
        b"\x80",
        b"\xbf",
        b"a\x80b",
        b"\xc0\x80",
        b"\xc1\xbf",
        b"\xc2",
        b"\xc2\x7f",
        b"\xe0\x80\x80",
        b"\xe0\x9f\xbf",
        b"\xed\xa0\x80",
        b"\xed\xbf\xbf",
        b"\xe6\x97",
        b"\xf0\x8f\xbf\xbf",
        b"\xf0\x9f\xa6",
        b"\xf4\x90\x80\x80",
        b"\xf5\x80\x80\x80",
        b"\xf8\x88\x80\x80\x80",
        b"x/12\xff",
        // Valid edges: U+0080, U+07FF, U+0800, U+D7FF, U+E000, U+FFFF, U+10000 and U+10FFFF.
        b"\xc2\x80\xdf\xbf",
        b"\xe0\xa0\x80",
        b"\xed\x9f\xbf\xee\x80\x80",
        b"\xef\xbf\xbf",
        b"\xf0\x90\x80\x80",
        b"\xf4\x8f\xbf\xbf",
    ];
    list.iter().map(|b| b.to_vec()).collect()
}

/// Seeded byte strings drawn from `alphabet` plus a few multibyte and
/// control characters, `count` of them, each at most `longest` pieces.
#[must_use]
pub fn sample(seed: u64, count: usize, longest: u64, alphabet: &[u8]) -> Vec<Vec<u8>> {
    const EXTRA: [&str; 8] = ["é", "日", "🦀", " ", "\n", "\t", "\0", "\u{a0}"];
    let mut state = seed | 1;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let pieces = u64::try_from(alphabet.len().saturating_add(EXTRA.len()))
        .unwrap_or(1)
        .max(1);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let len = next().checked_rem(longest.saturating_add(1)).unwrap_or(0);
        let mut text = Vec::new();
        for _ in 0..len {
            let pick = usize::try_from(next().checked_rem(pieces).unwrap_or(0)).unwrap_or(0);
            if let Some(&b) = alphabet.get(pick) {
                text.push(b);
            } else {
                let extra = pick.saturating_sub(alphabet.len());
                text.extend_from_slice(EXTRA.get(extra).map_or(b"?", |s| s.as_bytes()));
            }
        }
        out.push(text);
    }
    out
}

/// A seeded xorshift generator for case inputs.
pub struct Rng(u64);

impl Rng {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number in `0..n`, or 0 when `n` is 0.
    pub fn below(&mut self, n: usize) -> usize {
        let n = u64::try_from(n).unwrap_or(u64::MAX).max(1);
        usize::try_from(self.next().checked_rem(n).unwrap_or(0)).unwrap_or(0)
    }

    /// One of `pieces`, or the empty string when there are none.
    pub fn pick<'a>(&mut self, pieces: &[&'a str]) -> &'a str {
        pieces.get(self.below(pieces.len())).copied().unwrap_or("")
    }
}

/// `count` strings, each a seeded run of at most `longest` of `pieces`.
#[must_use]
pub fn compose(seed: u64, count: usize, longest: usize, pieces: &[&str]) -> Vec<Vec<u8>> {
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let len = rng.below(longest.saturating_add(1));
        let text: String = (0..len).map(|_| rng.pick(pieces)).collect();
        out.push(text.into_bytes());
    }
    out
}

/// `count` seeded edits of `base`: each deletes, inserts or replaces one to
/// three characters, inserting characters drawn from `pieces`.
#[must_use]
pub fn mutate(seed: u64, count: usize, base: &str, pieces: &[&str]) -> Vec<Vec<u8>> {
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let mut chars: Vec<String> = base.chars().map(String::from).collect();
        for _ in 0..rng.below(3).saturating_add(1) {
            let at = rng.below(chars.len().saturating_add(1));
            match rng.below(3) {
                0 if at < chars.len() => {
                    chars.remove(at);
                }
                1 if at < chars.len() => {
                    if let Some(slot) = chars.get_mut(at) {
                        rng.pick(pieces).clone_into(slot);
                    }
                }
                _ => chars.insert(at, rng.pick(pieces).to_owned()),
            }
        }
        out.push(chars.concat().into_bytes());
    }
    out
}
