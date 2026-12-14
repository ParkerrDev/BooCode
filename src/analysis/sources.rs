//! Model sources beside Artificial Analysis. Each one is read from public
//! pages and data files only, kept for six hours and reused offline. A number
//! a source does not report stays empty: nothing is estimated or filled in.
use super::clean;
use crate::{Error, Result, Store, check};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::{io::Read, process::Stdio};

mod hub;
mod literal;
mod slop;

/// Six hours, the same lifetime as the Artificial Analysis snapshot.
const LIFETIME: i64 = 21_600;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum Source {
    #[default]
    Analysis,
    Slopalytics,
    HuggingFace,
}

impl Source {
    pub const ALL: [Self; 3] = [Self::Analysis, Self::Slopalytics, Self::HuggingFace];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Analysis => "Artificial Analysis",
            Self::Slopalytics => "Slopalytics",
            Self::HuggingFace => "Hugging Face",
        }
    }

    /// The public page that the source's numbers come from.
    #[must_use]
    pub fn website(self) -> &'static str {
        match self {
            Self::Analysis => "https://artificialanalysis.ai/leaderboards/models",
            Self::Slopalytics => slop::HOME,
            Self::HuggingFace => "https://huggingface.co/inference/models",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Analysis => "analysis",
            Self::Slopalytics => "slopalytics-v1",
            Self::HuggingFace => "huggingface-v1",
        }
    }
}

/// One column a source reports, with where its numbers come from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Metric {
    pub label: String,
    pub unit: String,
    /// True when a larger number is the better one, which also sets the order.
    pub higher: bool,
    pub origin: String,
}

/// One reported number. `note` names its own provider, model card or date
/// when that differs from the column's origin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub value: f64,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub maker: String,
    pub detail: String,
    pub url: String,
    pub readings: Vec<Option<Reading>>,
}

impl Entry {
    #[must_use]
    pub fn reading(&self, metric: usize) -> Option<&Reading> {
        self.readings.get(metric)?.as_ref()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Listing {
    pub source: Source,
    /// The public URLs these numbers were read from.
    pub origin: Vec<String>,
    /// The date the source gives its own data, or empty when it gives none.
    pub published: String,
    /// When P3 Code read the source, in RFC 3339.
    pub retrieved: String,
    pub metrics: Vec<Metric>,
    pub entries: Vec<Entry>,
    /// What this source cannot tell, said plainly.
    pub limits: Vec<String>,
    #[serde(skip)]
    pub warning: Option<String>,
}

impl Listing {
    /// The day the numbers describe: the source's own date, else the read date.
    #[must_use]
    pub fn date(&self) -> &str {
        let stamp = if self.published.is_empty() {
            &self.retrieved
        } else {
            &self.published
        };
        stamp.split_once('T').map_or(stamp.as_str(), |(day, _)| day)
    }

    /// Plain text of every entry, each number with its unit and source.
    #[must_use]
    pub fn report(&self) -> String {
        let mut lines: Vec<String> = self.warning.iter().cloned().collect();
        lines.push(format!(
            "{} · data {} · read {}\n{}",
            self.source.name(),
            if self.published.is_empty() {
                "not dated"
            } else {
                &self.published
            },
            self.retrieved,
            self.origin.join("\n")
        ));
        lines.extend(self.limits.iter().cloned());
        for entry in self.entries.iter().take(1000) {
            let values: Vec<String> = self
                .metrics
                .iter()
                .enumerate()
                .map(|(i, m)| match entry.reading(i) {
                    Some(r) if r.note.is_empty() => {
                        format!("{} {} {}", m.label, number(r.value), m.unit)
                    }
                    Some(r) => format!("{} {} {} ({})", m.label, number(r.value), m.unit, r.note),
                    None => format!("{} not reported", m.label),
                })
                .collect();
            lines.push(format!(
                "{}\n{}\n{}",
                entry.name,
                values.join(" · "),
                entry.url
            ));
        }
        lines.join("\n\n")
    }
}

/// A number as the page shows it: whole above a thousand, else two places.
#[must_use]
pub fn number(value: f64) -> String {
    if value.abs() >= 1000. || (value.fract() == 0. && value.abs() < 1e15) {
        grouped(&format!("{value:.0}"))
    } else if value.abs() < 0.01 {
        format!("{value:.4}")
    } else {
        format!("{value:.2}")
    }
}

/// Digits in groups of three from ten thousand up, as in 1,048,576.
fn grouped(digits: &str) -> String {
    let (sign, body) = digits
        .strip_prefix('-')
        .map_or(("", digits), |rest| ("-", rest));
    if body.len() <= 4 || !body.bytes().all(|b| b.is_ascii_digit()) {
        return digits.to_owned();
    }
    let mut out = String::from(sign);
    for (i, ch) in body.chars().enumerate().take(32) {
        if i > 0 && body.len().saturating_sub(i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub(super) fn now() -> String {
    use time::{OffsetDateTime, format_description::well_known::Rfc3339};
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_default()
}

/// Read one public HTTPS address, at most `limit` bytes, within `seconds`.
pub(super) fn download(url: &str, limit: u64, seconds: u32) -> Result<String> {
    check(
        url.starts_with("https://"),
        "Only public HTTPS sources are read",
    )?;
    let mut child = std::process::Command::new("curl")
        .args([
            "--disable",
            "--silent",
            "--show-error",
            "--fail",
            "--location",
        ])
        .args(["--max-redirs", "3", "--proto", "=https", "--compressed"])
        .args([
            "--max-time",
            &seconds.to_string(),
            "--max-filesize",
            &limit.to_string(),
        ])
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Invalid(format!("Cannot run curl: {e}")))?;
    let mut body = String::new();
    let read = child
        .stdout
        .take()
        .ok_or_else(|| Error::Invalid("No response".into()))?
        .take(limit.saturating_add(1))
        .read_to_string(&mut body);
    let mut reason = String::new();
    if let Some(err) = child.stderr.take() {
        err.take(512).read_to_string(&mut reason).ok();
    }
    let status = child.wait()?;
    read.map_err(|_| Error::Invalid(format!("{url} did not return text")))?;
    if !status.success() {
        let reason = reason
            .trim()
            .trim_start_matches("curl: ")
            .chars()
            .take(160)
            .collect::<String>();
        return Err(Error::Invalid(format!("Could not read {url}: {reason}")));
    }
    check(
        u64::try_from(body.len()).unwrap_or(u64::MAX) <= limit,
        "The source returned more data than expected",
    )?;
    Ok(body)
}

impl Store {
    /// The latest numbers from one source. Fresh results are reused for six
    /// hours; when the source cannot be read, the saved copy comes back with a
    /// warning. `refresh` skips the fresh copy but still falls back offline.
    /// # Errors
    /// Reports storage failures, and source failures with nothing saved.
    pub fn model_source(&self, source: Source, refresh: bool) -> Result<Listing> {
        let read = match source {
            Source::Analysis => {
                return Err(Error::Invalid(
                    "Artificial Analysis has its own reader".into(),
                ));
            }
            Source::Slopalytics => slop::fetch,
            Source::HuggingFace => hub::fetch,
        };
        self.source_with(source, refresh, read)
    }

    fn source_with(
        &self,
        source: Source,
        refresh: bool,
        read: impl FnOnce() -> Result<Listing>,
    ) -> Result<Listing> {
        if !refresh && let Some(saved) = self.saved_source(source, true)? {
            return Ok(saved);
        }
        match read() {
            Ok(listing) => {
                check(
                    listing.source == source,
                    "The source returned another source's data",
                )?;
                let raw = serde_json::to_string(&listing)?;
                self.write(|db| {
                    db.execute(
                        "INSERT OR REPLACE INTO source_cache VALUES(?,?,unixepoch())",
                        rusqlite::params![source.key(), raw],
                    )?;
                    Ok(())
                })?;
                Ok(listing)
            }
            Err(error) => {
                let Some(mut saved) = self.saved_source(source, false)? else {
                    return Err(error);
                };
                saved.warning = Some(format!("Saved results from {} · {error}", saved.date()));
                Ok(saved)
            }
        }
    }

    fn saved_source(&self, source: Source, fresh: bool) -> Result<Option<Listing>> {
        let raw: Option<String> = self
            .db()?
            .query_row(
                "SELECT result FROM source_cache WHERE source=?1
                 AND (NOT ?2 OR saved BETWEEN unixepoch()-?3 AND unixepoch())",
                rusqlite::params![source.key(), fresh, LIFETIME],
                |r| r.get(0),
            )
            .optional()?;
        let Some(raw) = raw else { return Ok(None) };
        // A copy written by another version that no longer parses is not an error.
        Ok(serde_json::from_str(&raw).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listing(source: Source, name: &str) -> Listing {
        Listing {
            source,
            origin: vec!["https://example.invalid".into()],
            published: "2026-12-12T23:32:40Z".into(),
            retrieved: "2026-12-13T08:00:00Z".into(),
            metrics: vec![Metric {
                label: "Intelligence".into(),
                unit: "points".into(),
                higher: true,
                origin: "Test".into(),
            }],
            entries: vec![Entry {
                name: name.into(),
                maker: "Lab".into(),
                detail: String::new(),
                url: "https://example.invalid/a".into(),
                readings: vec![None],
            }],
            limits: vec!["Test limit".into()],
            warning: None,
        }
    }

    #[test]
    fn saved_sources_come_back_offline_with_their_date_and_never_mix() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let offline = || Err(Error::Invalid("Offline".into()));
        assert!(
            store
                .source_with(Source::Slopalytics, false, offline)
                .is_err()
        );
        let first = store.source_with(Source::Slopalytics, false, || {
            Ok(listing(Source::Slopalytics, "One"))
        })?;
        let reused = store.source_with(Source::Slopalytics, false, || {
            Ok(listing(Source::Slopalytics, "Two"))
        })?;
        assert_eq!(reused, first);
        let saved = store.source_with(Source::Slopalytics, true, offline)?;
        assert_eq!(saved.entries, first.entries);
        assert_eq!(
            saved.warning.as_deref(),
            Some("Saved results from 2026-12-12 · Offline")
        );
        assert!(
            store
                .source_with(Source::HuggingFace, false, offline)
                .is_err()
        );
        let wrong = store.source_with(Source::HuggingFace, true, || {
            Ok(listing(Source::Slopalytics, "X"))
        });
        assert!(wrong.is_err());
        let report = saved.report();
        assert!(report.contains("Intelligence not reported"), "{report}");
        assert!(report.contains("Saved results from 2026-12-12"), "{report}");
        Ok(())
    }

    #[test]
    fn numbers_keep_small_values_and_round_large_ones() {
        assert_eq!(number(140_712.97), "140,713");
        assert_eq!(number(1_048_576.), "1,048,576");
        assert_eq!(number(8909.7), "8910");
        assert_eq!(number(-12_345.), "-12,345");
        assert_eq!(number(0.004_5), "0.0045");
        assert_eq!(number(52.149), "52.15");
        assert_eq!(number(6.), "6");
        assert_eq!(number(0.), "0");
    }
}

/// Reads the real public sources, so it stays out of the default suite. Run
/// `cargo test -p omarchycode --lib public_sources -- --ignored` to check that
/// both still parse; set `SOURCES_OUT` to a folder to keep what was read.
#[cfg(test)]
mod live {
    #[test]
    #[ignore = "reads slopalytics.com and huggingface.co"]
    fn public_sources_still_parse() -> anyhow::Result<()> {
        let slop = super::slop::fetch()?;
        let hub = super::hub::fetch()?;
        let scored =
            |l: &super::Listing| l.entries.iter().filter(|e| e.reading(0).is_some()).count();
        anyhow::ensure!(
            scored(&slop) >= 50,
            "Slopalytics: {} scored models",
            scored(&slop)
        );
        anyhow::ensure!(
            hub.entries.len() >= 20,
            "Hugging Face: {} models",
            hub.entries.len()
        );
        if let Some(out) = std::env::var_os("SOURCES_OUT") {
            let out = std::path::PathBuf::from(out);
            std::fs::write(
                out.join("slopalytics.json"),
                serde_json::to_string_pretty(&slop)?,
            )?;
            std::fs::write(
                out.join("huggingface.json"),
                serde_json::to_string_pretty(&hub)?,
            )?;
        }
        Ok(())
    }
}
