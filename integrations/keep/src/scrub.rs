//! Redaction of several secrets at once, over the sudo broker's scrubber, which
//! knows a secret's encodings (base64, hex, percent, JSON and shell escapes)
//! and replaces each with a marker of the same length.

use crate::item::Item;
use boocode_sudo::scrub::Scrubber;
use boocode_sudo::secret::Secret;

/// A value shorter than this is in ordinary text by chance, and is left.
const SHORTEST: usize = 5;

/// What is said in place of text that could not be redacted.
const WITHHELD: &str = "[keep: output withheld, it could not be redacted]";

/// A scrubber for each secret that matters here.
#[derive(Default)]
pub struct Scrubbers {
    each: Vec<Scrubber>,
}

impl Scrubbers {
    #[must_use]
    pub fn new<'a>(secrets: impl IntoIterator<Item = &'a Secret>) -> Self {
        Self {
            each: secrets.into_iter().map(Scrubber::new).collect(),
        }
    }

    /// One scrubber per saved item, in the order given.
    #[must_use]
    pub fn of(all: &[(Item, Secret)]) -> Self {
        Self::new(all.iter().map(|(_, secret)| secret))
    }

    /// Which secrets are in any of `texts`, by their place in the order given.
    #[must_use]
    pub fn holding(&self, texts: &[&str]) -> Vec<usize> {
        let found = |s: &Scrubber| texts.iter().any(|t| s.contains(t.as_bytes()));
        self.each
            .iter()
            .enumerate()
            .filter(|(_, s)| found(s))
            .map(|(at, _)| at)
            .collect()
    }

    /// `input` with every secret of `all` replaced: a plain one by its name,
    /// so whoever reads on knows which it was, an encoded one by a marker.
    #[must_use]
    pub fn named(&self, input: &str, all: &[(Item, Secret)]) -> String {
        let mut text = input.to_string();
        for (item, secret) in all {
            let Ok(value) = std::str::from_utf8(secret.expose()) else {
                continue;
            };
            if value.len() >= SHORTEST && text.contains(value) {
                text = text.replace(value, &format!("[saved secret: {}]", item.name));
            }
        }
        self.text(&text)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.each.is_empty()
    }

    /// `input` with every secret replaced, and how many were.
    #[must_use]
    pub fn bytes(&self, input: &[u8]) -> (Vec<u8>, usize) {
        let mut text = input.to_vec();
        let mut total: usize = 0;
        for scrubber in &self.each {
            match scrubber.scrub(&text) {
                Ok((clean, hits)) => {
                    text = clean;
                    total = total.saturating_add(hits);
                }
                Err(_) => return (WITHHELD.as_bytes().to_vec(), total.saturating_add(1)),
            }
        }
        (text, total)
    }

    /// As [`Scrubbers::bytes`], for text.
    #[must_use]
    pub fn text(&self, input: &str) -> String {
        String::from_utf8_lossy(&self.bytes(input.as_bytes()).0).into_owned()
    }

    /// Does `input` hold any of the secrets, in any encoding known?
    #[must_use]
    pub fn finds(&self, input: &str) -> bool {
        self.each.iter().any(|s| s.contains(input.as_bytes()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret(s: &str) -> Secret {
        Secret::new(&mut s.as_bytes().to_vec()).unwrap()
    }

    #[test]
    fn every_secret_and_its_encodings_are_redacted() {
        let a = secret("hunter2-correct-horse");
        let b = secret("ghp_abcdefghijklmnop");
        let scrub = Scrubbers::new([&a, &b]);
        let base64 = "aHVudGVyMi1jb3JyZWN0LWhvcnNl";
        let text = format!("a=hunter2-correct-horse b=ghp_abcdefghijklmnop c={base64}");
        let (clean, hits) = scrub.bytes(text.as_bytes());
        let clean = String::from_utf8(clean).unwrap();
        assert!(!clean.contains("hunter2"), "{clean}");
        assert!(!clean.contains("ghp_"), "{clean}");
        assert!(!clean.contains(base64), "{clean}");
        assert_eq!(clean.len(), text.len());
        assert!(hits >= 3);
        assert!(scrub.finds(&text));
        assert!(!scrub.finds("nothing here"));
    }
}
