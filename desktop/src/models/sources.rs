//! The lists behind the model page. Each source loads on the worker, stays for six hours, retries a failure
//! after a minute and keeps its saved copy offline, like the scores.
use super::scores::Update;
use crate::{Event, Studio};
use omarchycode::{ModelSource, SourceEntry, SourceListing};
use rune::Tx;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Shelf {
    pub(crate) listing: Option<SourceListing>,
    pub(crate) loading: bool,
    pub(crate) error: Option<String>,
    checked: Option<Instant>,
}

impl Shelf {
    /// Six hours for a good read, one minute after a failure.
    fn lifetime(&self) -> Duration {
        Duration::from_secs(if self.error.is_some() { 60 } else { 21_600 })
    }

    fn fresh(&self) -> bool {
        self.checked.is_some_and(|t| t.elapsed() < self.lifetime())
    }

    /// How long until this copy should be read again.
    fn due(&self) -> Option<Duration> {
        let checked = self.checked?;
        Some(self.lifetime().saturating_sub(checked.elapsed()))
    }
}

#[derive(Default)]
pub(crate) struct Sources {
    pub(crate) current: ModelSource,
    slop: Shelf,
    hub: Shelf,
    /// The column the list is ranked by.
    pub(crate) metric: usize,
    /// The entry whose details are open in a popup.
    pub(crate) open: Option<String>,
    /// The entry the next one opened is compared with.
    pub(crate) pin: Option<String>,
}

impl Sources {
    pub(crate) fn shelf(&self, source: ModelSource) -> Option<&Shelf> {
        match source {
            ModelSource::Slopalytics => Some(&self.slop),
            ModelSource::HuggingFace => Some(&self.hub),
            ModelSource::Analysis => None,
        }
    }

    fn shelf_mut(&mut self, source: ModelSource) -> Option<&mut Shelf> {
        match source {
            ModelSource::Slopalytics => Some(&mut self.slop),
            ModelSource::HuggingFace => Some(&mut self.hub),
            ModelSource::Analysis => None,
        }
    }

    pub(crate) fn listing(&self) -> Option<&SourceListing> {
        self.shelf(self.current)?.listing.as_ref()
    }

    pub(crate) fn find(&self, name: &str) -> Option<&SourceEntry> {
        self.listing()?
            .entries
            .iter()
            .take(2000)
            .find(|e| e.name == name)
    }

    /// Forget what is open or pinned, for a new source or a new visit.
    pub(crate) fn reset(&mut self) {
        self.open = None;
        self.pin = None;
    }
}

/// What a click on the source page asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Source(ModelSource),
    Column(usize),
    Entry(String),
    Compare,
    Reload,
    Visit(String),
    Copy,
}

/// Entries matching the filter, ranked by one column. Entries that do not
/// report it follow in the source's own order and are never ranked.
pub(crate) fn ranked<'a>(
    listing: &'a SourceListing,
    metric: usize,
    query: &str,
) -> Vec<&'a SourceEntry> {
    let query = query.trim().to_lowercase();
    let higher = listing.metrics.get(metric).is_none_or(|m| m.higher);
    let mut rows: Vec<&SourceEntry> = listing
        .entries
        .iter()
        .take(2000)
        .filter(|e| {
            query.is_empty()
                || e.name.to_lowercase().contains(&query)
                || e.maker.to_lowercase().contains(&query)
        })
        .collect();
    rows.sort_by(|a, b| match (a.reading(metric), b.reading(metric)) {
        (Some(x), Some(y)) if higher => y.value.total_cmp(&x.value),
        (Some(x), Some(y)) => x.value.total_cmp(&y.value),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
    rows
}

impl Studio {
    pub(crate) fn source_step(&mut self, step: Step, tx: &mut Tx) {
        let sources = &mut self.selector.sources;
        match step {
            Step::Source(source) => self.pick_source(source, tx),
            Step::Column(index) => {
                sources.metric = index;
                tx.scroll_to_instant("source-results", 0., 0.);
            }
            Step::Entry(name) => {
                sources.open = (sources.open.as_ref() != Some(&name)).then_some(name);
            }
            Step::Compare => {
                sources.pin = if sources.pin.is_some() {
                    None
                } else {
                    sources.open.take()
                };
                tx.focus("field", false);
            }
            Step::Reload => self.load_source(self.selector.sources.current, true),
            Step::Visit(url) => {
                if tx.open_url_redacted(&url).is_err() {
                    self.note = Some("Could not open the page in your browser.".into());
                }
            }
            Step::Copy => {
                if let Some(listing) = self.selector.sources.listing() {
                    tx.copy(listing.report());
                }
            }
        }
    }

    fn pick_source(&mut self, source: ModelSource, tx: &mut Tx) {
        self.selector.plans.visible = false;
        let sources = &mut self.selector.sources;
        if sources.current == source {
            return;
        }
        sources.current = source;
        sources.metric = 0;
        sources.reset();
        self.selector.index.close();
        self.field.clear();
        self.load_shown(tx);
    }

    /// Reads what the open source shows, unless it is fresh.
    pub(crate) fn load_shown(&mut self, tx: &mut Tx) {
        let source = self.selector.sources.current;
        self.load_scores();
        if self.library_ui.page_mode && source == ModelSource::HuggingFace {
            self.load_source(source, false);
            tx.focus("field", false);
        }
    }

    /// Read a source unless a fresh copy is here. `refresh` asks the source
    /// again, and still falls back to the saved copy when it cannot be read.
    pub(crate) fn load_source(&mut self, source: ModelSource, refresh: bool) {
        let Some(worker) = &self.worker else { return };
        let Some(held) = self.selector.sources.shelf_mut(source) else {
            return;
        };
        if !self.library_ui.interactive || held.loading || (held.fresh() && !refresh) {
            return;
        }
        let task = worker.task(move |store| {
            Event::Scores(Update::Listing(
                source,
                store
                    .model_source(source, refresh)
                    .map_err(|e| e.to_string()),
            ))
        });
        match task {
            Ok(()) => held.loading = true,
            Err(e) => held.error = Some(e.to_string()),
        }
    }

    /// While the page shows a source, read it again when its copy expires.
    pub(crate) fn refresh_source(&mut self, tx: &mut Tx) {
        let current = self.selector.sources.current;
        if self.panel != Some(crate::Panel::Models)
            || current != ModelSource::HuggingFace
            || !self.library_ui.page_mode
            || self.pending.quit
            || !self.library_ui.interactive
        {
            return;
        }
        self.load_source(current, false);
        if let Some(wait) = self.selector.sources.shelf(current).and_then(Shelf::due) {
            tx.wake_after(wait.max(Duration::from_secs(1)));
        }
    }

    pub(crate) fn accept_listing(
        &mut self,
        source: ModelSource,
        result: Result<SourceListing, String>,
    ) {
        let Some(held) = self.selector.sources.shelf_mut(source) else {
            return;
        };
        held.loading = false;
        held.checked = Some(Instant::now());
        match result {
            Ok(listing) => {
                held.error.clone_from(&listing.warning);
                held.listing = Some(listing);
            }
            Err(e) => held.error = Some(e),
        }
    }
}

#[cfg(test)]
mod tests;
