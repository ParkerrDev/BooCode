//! Reading, keeping and searching the scores.
use super::{
    Comparison, Ranking, Variant,
    sources::{LIFETIME, slop},
};
use crate::{Error, Result, Store, check};
use rusqlite::OptionalExtension;
use std::collections::BTreeMap;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// The row of the source cache the scores are kept in.
const KEPT: &str = "scores-v2";
const DAY: i64 = 86_400;

/// A model ID or name in the form both share: no provider, no dots or spaces,
/// no context size and no release date at the end.
#[must_use]
pub fn model_slug(id: &str) -> String {
    let plain = id.rsplit('/').next().unwrap_or_default();
    let plain = plain.split_once('[').map_or(plain, |(name, _)| name).trim();
    let slug = plain.to_ascii_lowercase().replace([' ', '.', '_'], "-");
    let slug = slug.strip_suffix("-free").unwrap_or(&slug);
    match slug.rsplit_once('-') {
        Some((name, date)) if date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) => {
            name.to_owned()
        }
        _ => slug.to_owned(),
    }
}

/// A model's line and its version: "claude-opus-5-6" is version 5.6 of
/// "claude-opus", and "gpt-6-3-astra" is version 6.3 of "gpt-astra".
#[must_use]
pub fn line(slug: &str) -> (String, Vec<u32>) {
    let mut words = Vec::new();
    let mut version = Vec::new();
    for part in slug.split('-').take(16) {
        let digits = part.strip_prefix('v').unwrap_or(part);
        match digits.parse::<u32>() {
            Ok(n) if digits.len() <= 3 => version.push(n),
            _ => words.push(part),
        }
    }
    (words.join("-"), version)
}

/// Where a model stands, and what that is taken from.
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    pub intelligence: f64,
    pub cost: Option<f64>,
    pub time: Option<f64>,
    /// The published row when it is not this very model and effort.
    pub from: Option<String>,
}

impl Standing {
    fn of(row: &Variant, exact: bool) -> Option<Self> {
        Some(Self {
            intelligence: row.measure(Ranking::Intelligence)?,
            cost: row.measure(Ranking::Cost),
            time: row.measure(Ranking::Time),
            from: (!exact).then(|| row.name.clone()),
        })
    }
}

/// How far apart two efforts are, for the nearest one that was measured.
fn rung(level: &str) -> i32 {
    match level {
        "none" | "off" => 0,
        "minimal" => 1,
        "low" => 2,
        "medium" => 3,
        "high" | "" => 4,
        "xhigh" => 5,
        "max" => 6,
        _ => 7,
    }
}

impl Variant {
    /// The model's slug and its effort, empty when the name gives none. Only
    /// the documented default fallback is dropped, never a second condition.
    #[must_use]
    pub fn identity(&self) -> Option<(String, String)> {
        let (name, effort) = match self.name.rsplit_once(" (") {
            Some((name, suffix)) => {
                let value = suffix.strip_suffix(')')?;
                (
                    name,
                    value.strip_suffix(", Default Fallback").unwrap_or(value),
                )
            }
            None => (self.name.as_str(), ""),
        };
        let model = model_slug(name);
        if model.is_empty() || model.contains(['(', ')']) {
            return None;
        }
        Some((model, effort.to_ascii_lowercase()))
    }
}

impl Comparison {
    /// The Intelligence Index of a model ID or name. With no effort it is the
    /// best score among the model's measured efforts.
    #[must_use]
    pub fn intelligence(&self, model: &str, effort: Option<&str>) -> Option<f64> {
        let wanted = model_slug(model);
        let effort = effort.map(str::to_ascii_lowercase);
        self.rows()
            .filter(|(name, level, _)| {
                *name == wanted && effort.as_ref().is_none_or(|e| e == level)
            })
            .filter_map(|(_, _, v)| v.measure(Ranking::Intelligence))
            .max_by(f64::total_cmp)
    }

    fn rows(&self) -> impl Iterator<Item = (String, String, &Variant)> {
        self.variants
            .iter()
            .take(2000)
            .filter_map(|v| v.identity().map(|(name, level)| (name, level, v)))
    }

    /// The rows whose names hold every word of `query`, best first. Rows
    /// without the measurement stay at the end.
    #[must_use]
    pub fn ranked(mut self, query: &str, rank: Ranking) -> Self {
        let query = query.to_lowercase();
        self.variants.retain(|v| {
            let name = v.name.to_lowercase();
            query.split_whitespace().all(|word| name.contains(word))
        });
        self.variants
            .sort_by(|a, b| order(a.measure(rank), b.measure(rank), rank.highest()));
        self
    }

    /// How old this copy is, in plain words, or nothing for a recent one.
    #[must_use]
    pub fn age(&self) -> Option<String> {
        age_at(&self.retrieved, OffsetDateTime::now_utc().unix_timestamp())
    }
}

/// The scores with every model found by its name at once.
#[derive(Clone, Debug, Default)]
pub struct Board {
    list: Comparison,
    /// The efforts of each model, by its slug, with their rows.
    models: BTreeMap<String, Vec<(String, usize)>>,
    /// The releases of each line, oldest first, with their slugs.
    lines: BTreeMap<String, BTreeMap<Vec<u32>, String>>,
}

impl Board {
    #[must_use]
    pub fn new(list: Comparison) -> Self {
        let mut board = Self::default();
        for (at, row) in list.variants.iter().enumerate().take(2000) {
            let Some((model, level)) = row.identity() else {
                continue;
            };
            if row.measure(Ranking::Intelligence).is_some() {
                let (family, version) = line(&model);
                let releases = board.lines.entry(family).or_default();
                releases.insert(version, model.clone());
            }
            board.models.entry(model).or_default().push((level, at));
        }
        board.list = list;
        board
    }

    #[must_use]
    pub fn list(&self) -> &Comparison {
        &self.list
    }

    /// The published row of this very model and effort.
    #[must_use]
    pub fn get(&self, model: &str, effort: &str) -> Option<&Variant> {
        let effort = effort.to_ascii_lowercase();
        let rows = self.models.get(&model_slug(model))?;
        let mut same = rows.iter().filter(|(level, _)| *level == effort);
        let (_, at) = same.next()?;
        // Two rows of one name are two things: neither is picked.
        same.next()
            .is_none()
            .then(|| self.list.variants.get(*at))
            .flatten()
    }

    fn nearest(&self, slug: &str, effort: &str) -> Option<(&str, &Variant)> {
        let rows = self.models.get(slug)?;
        rows.iter()
            .filter_map(|(level, at)| Some((level.as_str(), self.list.variants.get(*at)?)))
            .filter(|(_, v)| v.measure(Ranking::Intelligence).is_some())
            .min_by_key(|(level, _)| rung(level).abs_diff(rung(effort)))
    }

    /// Where a model stands at an effort. A model too new to be measured
    /// stands where the last release of its line did, so a missing score never
    /// puts a frontier model behind a small one. `from` says when that happened.
    #[must_use]
    pub fn standing(&self, model: &str, effort: Option<&str>) -> Option<Standing> {
        let slug = model_slug(model);
        let effort = effort.unwrap_or_default().to_ascii_lowercase();
        if let Some((level, row)) = self.nearest(&slug, &effort) {
            return Standing::of(row, level == effort);
        }
        let (family, version) = line(&slug);
        let older = self.lines.get(&family)?.range(..version);
        let (_, last) = older.last()?;
        let (_, row) = self.nearest(last, &effort)?;
        Standing::of(row, false)
    }
}

/// Orders two measurements, with a missing one always last.
#[must_use]
pub fn order(a: Option<f64>, b: Option<f64>, highest: bool) -> std::cmp::Ordering {
    match (a, b) {
        (Some(a), Some(b)) if highest => b.total_cmp(&a),
        (Some(a), Some(b)) => a.total_cmp(&b),
        (a, b) => b.is_some().cmp(&a.is_some()),
    }
}

fn age_at(retrieved: &str, now: i64) -> Option<String> {
    let read = OffsetDateTime::parse(retrieved, &Rfc3339).ok()?;
    let seconds = now.saturating_sub(read.unix_timestamp());
    if seconds < LIFETIME {
        return None;
    }
    let day = retrieved.split_once('T').map_or(retrieved, |(d, _)| d);
    Some(match seconds.checked_div(DAY).unwrap_or_default() {
        0 => format!("Saved copy from {day}, less than a day old"),
        1 => format!("Saved copy from {day}, 1 day old"),
        days => format!("Saved copy from {day}, {days} days old"),
    })
}

impl Store {
    /// The scores: the copy on this computer while it is fresh, else a new
    /// reading. When that fails the old copy comes back and says so.
    /// `refresh` reads again whatever the age.
    /// # Errors
    /// Reports storage failures, and source failures with nothing saved.
    pub fn scoreboard(&self, refresh: bool) -> Result<Comparison> {
        self.scores_with(refresh, slop::fetch)
    }

    fn scores_with(
        &self,
        refresh: bool,
        read: impl FnOnce() -> Result<Comparison>,
    ) -> Result<Comparison> {
        let saved = self.saved_scores()?;
        if !refresh && let Some(list) = saved.as_ref().filter(|l| l.warning.is_none()) {
            return Ok(list.clone());
        }
        match read() {
            Ok(list) => {
                let raw = serde_json::to_string(&list)?;
                self.write(|db| {
                    db.execute(
                        "INSERT OR REPLACE INTO source_cache VALUES(?,?,unixepoch())",
                        [KEPT, &raw],
                    )?;
                    Ok(())
                })?;
                Ok(list)
            }
            Err(error) => {
                let Some(mut list) = saved else {
                    return Err(error);
                };
                let age = list.age().unwrap_or_else(|| "Saved copy".into());
                list.warning = Some(format!("{age} · {error}"));
                Ok(list)
            }
        }
    }

    /// The scores on this computer, whatever their age. Never reads the
    /// network. A copy past six hours carries its age as a note.
    /// # Errors
    /// Reports storage failures.
    pub fn saved_scores(&self) -> Result<Option<Comparison>> {
        let raw: Option<String> = self
            .db()?
            .query_row(
                "SELECT result FROM source_cache WHERE source=?",
                [KEPT],
                |r| r.get(0),
            )
            .optional()?;
        // A copy another version wrote that no longer parses is not an error.
        let list = raw.and_then(|v| serde_json::from_str::<Comparison>(&v).ok());
        Ok(list.filter(|l| !l.variants.is_empty()).map(|mut list| {
            list.warning = list.age();
            list
        }))
    }

    /// The best measured models whose names hold every word of `query`.
    /// # Errors
    /// Reports storage failures, and source failures with nothing saved.
    pub fn compare_models(&self, query: &str) -> Result<Comparison> {
        check(
            query.len() <= 128 && !query.contains('\0'),
            "Shorten the model name",
        )?;
        let mut list = self.scoreboard(false).map_err(|error| {
            Error::Invalid(format!("No scores are saved on this computer. {error}"))
        })?;
        if query.trim().is_empty() {
            list.variants.retain(|v| !v.deprecated);
        }
        let mut list = list.ranked(query, Ranking::Intelligence);
        list.variants.truncate(50);
        Ok(list)
    }

    /// The Intelligence Index of a model ID or name from the saved scores.
    /// Never reads the network.
    /// # Errors
    /// Reports storage failures.
    pub fn model_intelligence(&self, model: &str, effort: Option<&str>) -> Result<Option<f64>> {
        Ok(self
            .saved_scores()?
            .and_then(|list| list.intelligence(model, effort)))
    }
}

#[cfg(test)]
mod tests;
