use super::{
    Desk, Outbox, Rect,
    transcript::{Location, Transcript},
};
use anyhow::{Context, Result, ensure};
use crossterm::event::KeyCode;
use omarchycode::{Client, MAX_PROMPT_BYTES, Session, Store};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(super) const MAX_PANES: usize = 4;
const MAX_DRAFTS: usize = 64;
const RECOVERED_BYTES: usize = MAX_PROMPT_BYTES.saturating_mul(2).saturating_add(1);

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Entry {
    pub draft: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<omarchycode::DraftFile>,
    #[serde(default, skip_serializing_if = "Outbox::is_empty")]
    pub outbox: Outbox,
    #[serde(flatten)]
    at: Location,
}

#[derive(Clone, Serialize, Deserialize)]
struct Layout {
    order: Vec<i64>,
    focus: i64,
    zoom: bool,
    columns: u16,
    rows: u16,
    drafts: BTreeMap<i64, Entry>,
}

impl Layout {
    fn validate(&self) -> Result<()> {
        ensure!(
            self.order.len() <= MAX_PANES
                && self.drafts.len() <= MAX_DRAFTS.saturating_add(MAX_PANES)
                && self.drafts.values().all(|entry| {
                    entry.draft.len() <= RECOVERED_BYTES
                        && entry.at.valid()
                        && entry.outbox.valid()
                        && entry.files.len() <= omarchycode::MAX_FILES
                }),
            "Invalid terminal session"
        );
        ensure!(
            self.drafts
                .values()
                .filter(|d| !d.draft.is_empty() || !d.files.is_empty() || !d.outbox.is_empty())
                .count()
                <= MAX_DRAFTS,
            "Too many pending drafts. Send or clear a draft first"
        );
        Ok(())
    }
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            order: vec![],
            focus: 0,
            zoom: false,
            columns: 50,
            rows: 50,
            drafts: BTreeMap::new(),
        }
    }
}

pub struct Grid {
    session: Session,
    saved: Layout,
}

impl Grid {
    pub fn load(store: &Store) -> Result<Self> {
        let session = Session::reserve(store, Client::Terminal)?;
        let saved: Layout = session.load()?.unwrap_or_default();
        saved.validate()?;
        Ok(Self { session, saved })
    }

    pub fn resize(&mut self, key: KeyCode) -> String {
        let p = &mut self.saved;
        match key {
            KeyCode::Left => p.columns = p.columns.saturating_sub(5).max(20),
            KeyCode::Right => p.columns = p.columns.saturating_add(5).min(80),
            KeyCode::Up => p.rows = p.rows.saturating_sub(5).max(20),
            KeyCode::Down => p.rows = p.rows.saturating_add(5).min(80),
            _ => {
                p.columns = 50;
                p.rows = 50;
            }
        }
        format!(
            "Columns {}%   Rows {}%   Ctrl+B then 0 resets",
            p.columns, p.rows
        )
    }
}

impl Desk {
    pub(super) fn geometry(&self, (w, height): (u16, u16)) -> Result<Vec<(usize, Rect)>> {
        let total = self.panes.len();
        ensure!((1..=MAX_PANES).contains(&total), "Select up to four panes");
        let total = u16::try_from(total)?;
        let h = height.saturating_sub(1);
        let mut layout = vec![];
        let cols = if w >= 100 && total >= 2 { 2 } else { 1 };
        let rows = total.div_ceil(cols);
        if self.zoom || h < rows.saturating_mul(3) {
            return Ok(vec![(self.active, Rect { x: 0, y: 0, w, h })]);
        }
        for i in 0..total {
            let col = i.checked_rem(cols).context("Invalid column")?;
            let row = i.checked_div(cols).context("Invalid row")?;
            let (x, width) = span(w, col, cols, self.grid.saved.columns, 28);
            let (y, height) = span(h, row, rows, self.grid.saved.rows, 4);
            let last = i.saturating_add(1) == total;
            let width = if last && col == 0 { w } else { width };
            layout.push((
                usize::from(i),
                Rect {
                    x,
                    y,
                    w: width.saturating_sub(1),
                    h: height,
                },
            ));
        }
        Ok(layout)
    }
}

fn span(total: u16, index: u16, count: u16, ratio: u16, min: u16) -> (u16, u16) {
    if count == 2 && total >= min.saturating_mul(2) {
        let size = u32::from(total).saturating_mul(u32::from(ratio)) / 100;
        let split = u16::try_from(size)
            .unwrap_or(total / 2)
            .clamp(min, total.saturating_sub(min));
        if index == 0 {
            (0, split)
        } else {
            (split, total.saturating_sub(split))
        }
    } else {
        let part = total.checked_div(count).unwrap_or_default();
        let start = index.saturating_mul(part);
        let length = if index.saturating_add(1) == count {
            total.saturating_sub(start)
        } else {
            part
        };
        (start, length)
    }
}

impl Desk {
    pub fn restore(&mut self, args: &[String]) -> Result<()> {
        let previous = &self.grid.saved;
        let needs_drafts = previous.order.iter().any(|id| {
            previous
                .drafts
                .get(id)
                .is_some_and(|s| !s.draft.is_empty() || !s.files.is_empty() || !s.outbox.is_empty())
        });
        let ids = if !args.is_empty() {
            args.iter()
                .map(|arg| self.store.thread_argument(arg))
                .collect::<omarchycode::Result<Vec<i64>>>()?
        } else if self.grid.session.primary && !needs_drafts {
            self.store.layout()?
        } else {
            previous.order.clone()
        };
        if ids.is_empty() {
            if let Some(t) = self.store.snapshot()?.threads.first() {
                self.attach(t.id)?;
            } else {
                self.create(false)?;
            }
        }
        for id in ids {
            if let Err(error) = self.attach(id) {
                if !args.is_empty() {
                    return Err(error.context(format!("Cannot open thread {id}")));
                }
                self.notice = format!("Cannot restore thread {id}. {error}");
            }
        }
        ensure!(
            !self.panes.is_empty(),
            "{}. Pass a thread ID to open another pane",
            self.notice
        );
        if args.is_empty()
            && let Some(position) = self
                .panes
                .iter()
                .position(|p| p.id == self.grid.saved.focus)
        {
            self.active = position;
            self.zoom = self.grid.saved.zoom && self.panes.len() > 1;
        }
        if args.is_empty() {
            Ok(())
        } else {
            self.persist()
        }
    }

    pub fn persist(&self) -> Result<()> {
        if self.grid.session.primary {
            self.store
                .save_layout(&self.panes.iter().map(|p| p.id).collect::<Vec<_>>())?;
        }
        Ok(())
    }

    pub fn restore_pane(&mut self, id: i64) -> Result<(Entry, Transcript)> {
        let drafts = &mut self.grid.saved.drafts;
        let location = drafts
            .get(&id)
            .map(|entry| entry.at.clone())
            .unwrap_or_default();
        let history = Transcript::load(&self.store, id, location)?;
        let entry = drafts.remove(&id).unwrap_or_default();
        Ok((entry, history))
    }

    pub(super) fn save_due_draft(&mut self) {
        const WARNING: &str = " Draft changes are only in this terminal. Retrying.";
        if !self.draft_save.wait().is_some_and(|wait| wait.is_zero()) {
            return;
        }
        if let Err(error) = self.save() {
            self.draft_save.failed();
            self.notice = format!("{WARNING} {error}");
        } else if self.notice.starts_with(WARNING) {
            self.notice.clear();
        }
    }

    pub fn save(&self) -> Result<()> {
        let mut layout = self.grid.saved.clone();
        layout
            .drafts
            .retain(|_, v| !v.draft.is_empty() || !v.files.is_empty() || !v.outbox.is_empty());
        layout.order = self.panes.iter().map(|p| p.id).collect();
        layout.focus = self.panes.get(self.active).context("No active pane")?.id;
        layout.zoom = self.zoom;
        for p in &self.panes {
            if p.draft.is_empty()
                && p.files.is_empty()
                && p.outbox.is_empty()
                && p.history.at.following()
            {
                continue;
            }
            layout.drafts.insert(
                p.id,
                Entry {
                    draft: p.draft.clone(),
                    files: p.files.clone(),
                    outbox: p.outbox.clone(),
                    at: p.history.at.clone(),
                },
            );
        }
        layout.validate()?;
        self.grid.session.save(&layout)?;
        self.draft_save.saved();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::span;
    #[test]
    fn splits_tile_the_terminal_without_gaps_and_clamp_on_shrink() {
        for length in [18, 49, 100, 125, 381, 65535] {
            for ratio in [0, 20, 50, 80, 100] {
                let (start, width) = span(length, 0, 2, ratio, 28);
                let (next, last) = span(length, 1, 2, ratio, 28);
                assert_eq!(start, 0);
                assert_eq!(width, next);
                assert_eq!(width.checked_add(last), Some(length));
                if length >= 56 {
                    assert!(width >= 28 && last >= 28);
                }
            }
        }
    }
}
