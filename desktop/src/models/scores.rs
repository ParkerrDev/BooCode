use crate::{Event, Studio, picker::Choice};
use omarchycode::{Comparison, Variant};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

pub(crate) enum Update {
    Board(Result<Comparison, String>),
    Listing(
        omarchycode::ModelSource,
        Result<omarchycode::SourceListing, String>,
    ),
    Plans(Result<omarchycode::PlanReport, String>),
}

#[derive(Default)]
pub(crate) struct Scores {
    board: Option<Comparison>,
    slots: BTreeMap<(String, String), Option<usize>>,
    loading: bool,
    checked: Option<Instant>,
    error: Option<String>,
}

fn slug(id: &str) -> String {
    id.rsplit('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .replace([' ', '.'], "-")
}

// Drop only the documented default fallback, never a second benchmark condition.
pub(super) fn identity(variant: &Variant) -> Option<(String, String)> {
    let (name, effort) = match variant.name.rsplit_once(" (") {
        Some((name, suffix)) => {
            let value = suffix.strip_suffix(')')?;
            (
                name,
                value.strip_suffix(", Default Fallback").unwrap_or(value),
            )
        }
        None => (variant.name.as_str(), ""),
    };
    let model = slug(name);
    if model.is_empty() || model.contains(['(', ')']) {
        return None;
    }
    Some((model, effort.to_ascii_lowercase()))
}

impl Scores {
    pub(crate) fn get(&self, model: &str, effort: &str) -> Option<&Variant> {
        let key = (slug(model), effort.to_ascii_lowercase());
        let index = self.slots.get(&key).copied().flatten()?;
        self.board.as_ref()?.variants.get(index)
    }

    pub(crate) fn info(&self) -> Option<String> {
        if self.loading {
            return Some("Loading Artificial Analysis…".into());
        }
        let board = self.board.as_ref()?;
        Some(format!(
            "Intelligence Index {} · {}\n{}{}",
            board.version,
            board.retrieved,
            board.source,
            self.error
                .as_ref()
                .map_or_else(String::new, |e| format!("\n{e}"))
        ))
    }

    pub(crate) fn warning(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub(crate) fn ready(&self) -> bool {
        self.board.is_some()
    }

    pub(crate) fn label(&self, model: &str, effort: &str) -> Option<String> {
        let variant = self.get(model, effort)?;
        Some(format!("{:.1}", value(variant)?))
    }
}

pub(crate) fn value(v: &Variant) -> Option<f32> {
    super::chart::number(omarchycode::Ranking::Intelligence, v)
}

// A cached result keeps its original age, even after the app restarts.
fn checked_at(retrieved: &str) -> Option<Instant> {
    use time::{OffsetDateTime, format_description::well_known::Rfc3339};
    let now = Instant::now();
    let Ok(stamp) = OffsetDateTime::parse(retrieved, &Rfc3339) else {
        return Some(now);
    };
    let age = OffsetDateTime::now_utc()
        .unix_timestamp()
        .saturating_sub(stamp.unix_timestamp());
    let age = u64::try_from(age).unwrap_or_default().min(21_600);
    now.checked_sub(Duration::from_secs(age))
}

impl Studio {
    pub(crate) fn load_scores(&mut self) {
        let Some(worker) = &self.worker else { return };
        let scores = &mut self.selector.scores;
        let lifetime = if scores.error.is_some() { 60 } else { 21_600 };
        if !self.library_ui.interactive
            || scores.loading
            || scores
                .checked
                .is_some_and(|t| t.elapsed() < Duration::from_secs(lifetime))
        {
            return;
        }
        match worker.task(|store| {
            Event::Scores(Update::Board(
                store.model_scores().map_err(|e| e.to_string()),
            ))
        }) {
            Ok(()) => scores.loading = true,
            Err(e) => scores.error = Some(e.to_string()),
        }
    }

    pub(crate) fn accept_scores(&mut self, update: Update) {
        let result = match update {
            Update::Plans(report) => return self.accept_plans(report),
            Update::Listing(source, listing) => return self.accept_listing(source, listing),
            Update::Board(result) => result,
        };
        let scores = &mut self.selector.scores;
        scores.checked = Some(Instant::now());
        scores.loading = false;
        match result {
            Ok(board) => {
                scores.slots.clear();
                for (i, row) in board.variants.iter().enumerate().take(400) {
                    if let Some(key) = identity(row) {
                        scores
                            .slots
                            .entry(key)
                            .and_modify(|slot| *slot = None)
                            .or_insert(Some(i));
                    }
                }
                scores.error.clone_from(&board.warning);
                if scores.error.is_none() {
                    scores.checked = checked_at(&board.retrieved);
                }
                scores.board = Some(board);
            }
            Err(e) => scores.error = Some(e),
        }
        self.refresh_presets();
    }

    pub(super) fn compatible(&self, variant: &Variant) -> Option<(String, Option<String>)> {
        let (model, level) = identity(variant)?;
        let profile = self
            .data
            .profiles
            .iter()
            .find(|p| p.name == self.active.provider)?;
        let fits = |choice: &Choice| {
            slug(&choice.id) == model
                && if level.is_empty() {
                    choice.levels.is_empty()
                } else {
                    choice.levels.contains(&level)
                }
        };
        let mut matches = self
            .catalog_for(profile)
            .into_iter()
            .filter(fits)
            .filter(|m| !self.prefs.hidden.contains(&m.key()));
        let choice = matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        Some((choice.id, (!level.is_empty()).then_some(level)))
    }
}
