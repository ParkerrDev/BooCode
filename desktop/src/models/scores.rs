use crate::{Event, Studio, picker::Choice};
use omarchycode::{Board, Comparison, Standing, Variant, model_slug};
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

/// The scores as the window has them, from the worker's last reading.
#[derive(Default)]
pub(crate) struct Scores {
    board: Option<Board>,
    loading: bool,
    checked: Option<Instant>,
    error: Option<String>,
}

impl Scores {
    pub(crate) fn get(&self, model: &str, effort: &str) -> Option<&Variant> {
        self.board.as_ref()?.get(model, effort)
    }

    /// Where a model stands, from the nearest measurement when it has none.
    pub(crate) fn standing(&self, model: &str, effort: Option<&str>) -> Option<Standing> {
        self.board.as_ref()?.standing(model, effort)
    }

    pub(crate) fn list(&self) -> Option<&Comparison> {
        self.board.as_ref().map(Board::list)
    }

    pub(crate) fn info(&self) -> Option<String> {
        if self.loading && self.board.is_none() {
            return Some("Loading Artificial Analysis…".into());
        }
        let list = self.list()?;
        Some(format!(
            "Artificial Analysis Intelligence Index · {}\n{}{}",
            list.date(),
            list.source,
            self.error
                .as_ref()
                .map_or_else(String::new, |e| format!("\n{e}"))
        ))
    }

    pub(crate) fn loading(&self) -> bool {
        self.loading
    }

    /// Every measured model by its key, with its name and best score at any effort.
    pub(crate) fn models(&self) -> BTreeMap<String, (String, f64)> {
        let mut best = BTreeMap::<String, (String, f64)>::new();
        let rows = self.list().into_iter().flat_map(|b| &b.variants).take(2000);
        for row in rows {
            let (Some((id, _)), Some(score)) = (row.identity(), row.all.intelligence) else {
                continue;
            };
            let name = row.name.split(" (").next().unwrap_or_default().to_owned();
            let entry = best
                .entry(omarchycode::frontier::key(&id))
                .or_insert((name, score));
            entry.1 = entry.1.max(score);
        }
        best
    }

    pub(crate) fn warning(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub(crate) fn ready(&self) -> bool {
        self.board.is_some()
    }

    pub(crate) fn label(&self, model: &str, effort: &str) -> Option<String> {
        let score = self.get(model, effort)?.all.intelligence?;
        Some(format!("{score:.1}"))
    }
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
        self.read_scores(false);
    }

    /// Reads the scores when the ones here are old, or now when asked to.
    pub(crate) fn read_scores(&mut self, refresh: bool) {
        let Some(worker) = &self.worker else { return };
        let scores = &mut self.selector.scores;
        let lifetime = if scores.error.is_some() { 60 } else { 21_600 };
        if !self.library_ui.interactive
            || scores.loading
            || !refresh
                && scores
                    .checked
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(lifetime))
        {
            return;
        }
        match worker.task(move |store| {
            Event::Scores(Update::Board(
                store.scoreboard(refresh).map_err(|e| e.to_string()),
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
                scores.error.clone_from(&board.warning);
                if scores.error.is_none() {
                    scores.checked = checked_at(&board.retrieved);
                }
                scores.board = Some(Board::new(board));
            }
            Err(e) => scores.error = Some(e),
        }
        self.refresh_presets();
        self.sight_lists();
    }

    /// The model and effort of an account that a published row measured.
    fn compatible(
        &self,
        profile: &omarchycode::Profile,
        variant: &Variant,
    ) -> Option<(String, Option<String>)> {
        let (model, level) = variant.identity()?;
        let fits = |choice: &Choice| {
            model_slug(&choice.id) == model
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
            .filter(|m| !self.hides(m));
        let choice = matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        Some((choice.id, (!level.is_empty()).then_some(level)))
    }

    /// The account, model and effort that run what a row measured: with the
    /// account in use when it can, else another one of yours.
    pub(super) fn runs(&self, variant: &Variant) -> Option<(String, String, Option<String>)> {
        let mine = |p: &&omarchycode::Profile| p.name == self.active.provider;
        let profiles = &self.data.profiles;
        let rest = profiles
            .iter()
            .filter(|p| !mine(p) && self.can_pick(&p.name));
        let mut order = profiles.iter().filter(mine).chain(rest).take(64);
        order.find_map(|p| {
            let (model, level) = self.compatible(p, variant)?;
            Some((p.name.clone(), model, level))
        })
    }
}
