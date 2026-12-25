//! The pages that take the whole screen: what was used, and what changed.
use super::{App, clock};
use crate::{
    model::Page,
    pages::{Kinds, Usage, Used},
};
use anyhow::Result;
use omarchycode::{
    Store, names,
    seat::Place,
    statistics::{Point, Range},
};

/// What the last days used, as the store knows it.
fn usage(store: &Store, days: u32) -> Result<Usage> {
    let range = Range::ALL.into_iter().find(|r| r.days() == days);
    let report = store.usage_statistics(range.unwrap_or_default(), clock::unix())?;
    let programs = report.providers.iter().map(|p| Used {
        name: program(&p.harness),
        program: p.harness.clone(),
        cost: p.cost_usd,
        tokens: p.tokens.processed(),
        series: series(&p.series),
    });
    let models = report.models.iter().map(|m| {
        let name = m.model.as_deref();
        Used {
            name: name.map_or_else(|| program(&m.harness), names::model_name),
            program: m.harness.clone(),
            cost: m.cost_usd,
            tokens: m.tokens.processed(),
            series: series(&m.series),
        }
    });
    let kinds = report.tokens();
    let (meters, notes) = super::board::limits(store, &store.snapshot()?.providers)?;
    Ok(Usage {
        days: report.range.days(),
        programs: programs.collect(),
        models: models.collect(),
        threads: report.threads,
        replies: report.replies,
        kinds: Kinds {
            input: kinds.uncached,
            cached: kinds.cached,
            written: kinds.cache_write,
            output: kinds.output,
        },
        meters,
        notes,
        periods: report.periods,
        ..Usage::default()
    })
}

fn series(points: &[Point]) -> Vec<(f64, u64)> {
    points.iter().map(|p| (p.cost_usd, p.tokens)).collect()
}

/// What the program of an account is called.
fn program(command: &str) -> String {
    let known = [
        ("claude", "Claude Code"),
        ("codex", "Codex"),
        ("opencode", "OpenCode"),
        ("grok", "Grok"),
        ("agy", "Antigravity"),
        ("muse", "Muse Code"),
        ("bs", "Brainshell"),
        ("tasto", "ChatGPT"),
    ];
    let name = known.iter().find(|(id, _)| *id == command);
    name.map_or_else(
        || super::desk::effort_name(command),
        |(_, name)| (*name).to_owned(),
    )
}

impl App {
    pub fn open_page(&mut self, page: Page) {
        self.open_page_at(page, 0);
    }

    /// At this file of the changes.
    pub fn open_page_at(&mut self, page: Page, at: usize) {
        self.view.sheet = None;
        if page == Page::Threads {
            self.close_page();
            return;
        }
        self.view.screen.page = page;
        self.versions.open = None;
        let place = if page == Page::Usage {
            Place::Usage
        } else {
            Place::Changes
        };
        // The page also opens when another terminal shows it.
        self.seat = self.store.sit(place).ok().flatten();
        if page == Page::Usage {
            self.read_usage(self.view.usage.days);
        } else if let Ok(id) = self.active_id() {
            self.view.changes.at = at;
            self.view.changes.top = 0;
            self.loader.beside(id);
        }
    }

    /// Reads this many of the last days.
    pub fn read_usage(&mut self, days: u32) {
        let days = if days == 0 { 30 } else { days };
        self.errand(move |store| {
            let read = usage(store, days);
            Box::new(move |app| {
                let old = std::mem::take(&mut app.view.usage);
                let same = old.days == days;
                app.view.usage = Usage {
                    tokens: old.tokens,
                    at: old.at.filter(|_| same),
                    top: if same { old.top } else { 0 },
                    ..read?
                };
                Ok(())
            })
        });
    }

    pub fn close_page(&mut self) {
        self.view.screen.page = Page::Threads;
        self.seat = None;
        if self.versions.open.take().is_some()
            && let Ok(id) = self.active_id()
        {
            self.loader.beside(id);
        }
    }
}
