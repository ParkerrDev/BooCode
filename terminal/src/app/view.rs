//! What is on the screen, and what of it changes without the store: where the
//! keys go, what is open and folded, how far a pane is scrolled.
use super::{
    lay::{self, Called, Places, Wish},
    mouse,
    select::Selection,
};
use crate::{
    act::{Act, Over, Waiting},
    aside,
    draw::{Area, Canvas, Ink, Look},
    model::{Entry, Focus, Page, PaneKey, Screen, Side},
    over::{self, Sheet},
    pages, rail, stream, write,
};
use std::{collections::HashMap, time::Instant};

pub struct View {
    pub screen: Screen,
    pub sheet: Option<Sheet>,
    pub usage: pages::Usage,
    pub changes: pages::Changes,
    pub look: Look,
    pub wish: Wish,
    pub size: (u16, u16),
    pub places: Places,
    /// The frame that was drawn last, which knows what can be clicked.
    pub canvas: Option<Canvas>,
    pub selection: Option<Selection>,
    /// Where each pane's box is.
    pub boxes: Vec<(usize, Area)>,
    /// Says something under the pane in use.
    pub notice: String,
    /// What each conversation looks like at its width.
    pub caches: HashMap<PaneKey, stream::Cache>,
    pub mouse: mouse::State,
    /// The last key changed what is written.
    pub typed: bool,
}

impl View {
    pub fn new(look: Look) -> Self {
        Self {
            screen: Screen::default(),
            sheet: None,
            usage: pages::Usage::default(),
            changes: pages::Changes::default(),
            look,
            wish: Wish::default(),
            size: (0, 0),
            places: Places::default(),
            canvas: None,
            selection: None,
            boxes: Vec::new(),
            notice: String::new(),
            caches: HashMap::new(),
            mouse: mouse::State::default(),
            typed: false,
        }
    }

    pub fn fits(&self) -> bool {
        lay::fits(self.size.0, self.size.1)
    }

    pub fn resize(&mut self, size: (u16, u16)) {
        if self.size != size {
            self.size = size;
            // What was called over the panes may stand beside them now.
            let (rail, aside) = lay::room(size.0);
            let gone = match self.wish.called {
                Some(Called::Rail) => rail,
                Some(Called::Aside) => aside,
                None => false,
            };
            if gone {
                self.wish.called = None;
            }
            self.selection = None;
        }
        self.settle();
    }

    /// Finds the places for everything again, and moves the keys away from a
    /// part that cannot be seen.
    pub fn settle(&mut self) {
        let count = self.screen.panes.len();
        self.screen.active = self.screen.active.min(count.saturating_sub(1));
        let wish = Wish {
            zoom: self.wish.zoom && count > 1,
            ..self.wish
        };
        self.places = lay::places(self.size, wish, count, self.screen.active);
        self.screen.zoom = wish.zoom;
        self.screen.rail_shown = self.places.rail.is_some();
        self.screen.aside_shown = self.places.aside.is_some();
        let gone = match self.screen.focus {
            Focus::Rail => !self.screen.rail_shown,
            Focus::Aside => !self.screen.aside_shown,
            Focus::Write | Focus::Stream => false,
        };
        if gone {
            self.screen.focus = Focus::Write;
        }
    }

    pub fn say(&mut self, words: impl Into<String>) {
        self.notice = words.into();
    }

    /// Draws everything on a new canvas.
    pub fn draw(&mut self) -> &Canvas {
        let (w, h) = self.size;
        let mut canvas = Canvas::new(w, h, self.look.text, self.look.ground);
        self.boxes.clear();
        if self.fits() {
            let whole = Area::new(0, 0, w, h);
            match self.screen.page {
                Page::Threads => self.draw_threads(&mut canvas),
                Page::Usage => {
                    pages::draw_usage(&mut canvas, whole, &self.usage, &self.look);
                    self.toast(&mut canvas);
                }
                Page::Changes => {
                    pages::draw_changes(&mut canvas, whole, &self.changes, &self.look);
                    self.toast(&mut canvas);
                }
            }
            if let Some(sheet) = &self.sheet {
                canvas.cursor = None;
                over::draw(&mut canvas, sheet, &self.look);
            }
            self.light(&mut canvas);
            if let Some(selection) = &self.selection {
                selection.draw(&mut canvas, &self.look);
            }
        } else {
            small(&mut canvas, &self.look);
        }
        self.canvas.insert(canvas)
    }

    fn draw_threads(&mut self, canvas: &mut Canvas) {
        for (index, area) in self.places.panes.clone() {
            self.draw_pane(canvas, index, area);
        }
        // What covers the panes keeps their clicks away.
        for area in [self.places.rail, self.places.aside].into_iter().flatten() {
            if self.places.over {
                canvas.cursor = None;
                canvas.fill(area, self.look.ground);
            }
            canvas.zone(area, Act::Redraw);
        }
        if let Some(area) = self.places.rail {
            rail::draw(canvas, area, &self.screen, &self.look);
        }
        if let Some(area) = self.places.aside {
            aside::draw(canvas, area, &self.screen, &self.look);
        }
    }

    fn draw_pane(&mut self, canvas: &mut Canvas, index: usize, area: Area) {
        let active = index == self.screen.active;
        let beside = area.x > self.places.rail.map_or(0, Area::right);
        let split = beside && !self.places.over && self.places.panes.len() > 1;
        let above = self.places.panes.iter().any(|(_, a)| a.y < area.y);
        let notice = if active {
            self.notice.clone()
        } else {
            String::new()
        };
        let Some(pane) = self.screen.panes.get_mut(index) else {
            return;
        };
        pane.notice = notice;
        canvas.zone(area, Act::Pane(pane.key));
        let mut area = area;
        if split {
            canvas.rule(area, self.look.line);
            area = area.left(1).1;
        }
        if above {
            let line = "─".repeat(usize::from(area.w));
            canvas.put(area.line(0), &line, Ink::new(self.look.line));
            area = area.top(1).1;
        }
        let low = write::height(pane, area.w, self.size.1);
        // The conversation keeps a few lines whatever is written.
        let low = low.min(area.h.saturating_sub(4));
        let (top, bottom) = area.top(area.h.saturating_sub(low));
        let focus = self.screen.focus;
        let cache = self.caches.entry(pane.key).or_default();
        let shown = stream::View {
            pane,
            look: &self.look,
            beat: self.screen.beat,
            now: Some(Instant::now()),
            focused: active && focus == Focus::Stream && self.sheet.is_none(),
            sides: (self.screen.rail_shown, self.screen.aside_shown),
        };
        pane.back = stream::draw(canvas, top, &shown, cache);
        let mine = active && focus == Focus::Write && self.sheet.is_none();
        let cursor = canvas.cursor;
        write::draw(canvas, bottom, pane, mine, &self.look);
        if !mine {
            canvas.cursor = cursor;
        }
        self.boxes.push((index, bottom));
    }

    /// A notice where no pane can show it.
    fn toast(&self, canvas: &mut Canvas) {
        if self.notice.is_empty() {
            return;
        }
        let area = Area::new(0, 0, self.size.0, self.size.1);
        let line = area.line(self.size.1.saturating_sub(1));
        canvas.fill(line, self.look.raised);
        canvas.put(line.inside(1, 0), &self.notice, Ink::new(self.look.text));
    }

    /// Carries out what only changes the screen. Everything else comes back.
    pub fn act(&mut self, act: Act) -> Option<Act> {
        if self.sheet.is_some() && closes(&act) {
            self.sheet = None;
        }
        match act {
            Act::Redraw => {}
            Act::Say(words) => self.notice = words,
            Act::Focus(focus) => self.focus(focus),
            Act::Page(Page::Threads) => self.screen.page = Page::Threads,
            Act::ToggleRail => self.toggle(Called::Rail),
            Act::ToggleAside => self.toggle(Called::Aside),
            Act::NextPane => self.next_pane(),
            Act::Pane(key) => self.show_pane(key),
            Act::Zoom => self.wish.zoom = !self.wish.zoom && self.screen.panes.len() > 1,
            Act::Resize { columns, rows } => self.grow(columns, rows),
            Act::CloseOver => self.close(),
            Act::Over(Over::Keys) => {
                let active = self.screen.panes.get(self.screen.active);
                let key = active.map_or_else(Default::default, |p| p.key);
                self.sheet = Some(over::keys(active.map(|p| p.thread), key));
            }
            Act::Fold { message, step } => self.fold(message, step),
            Act::FoldAll => self.fold_all(),
            Act::More { message, step } => {
                if let Some(pane) = self.screen.panes.get(self.screen.active) {
                    let cache = self.caches.entry(pane.key).or_default();
                    cache.more(message, step);
                }
            }
            Act::Recent(recent) => rail::sort(&mut self.screen.rail, recent),
            Act::Scroll(lines) => {
                let pane = self.screen.panes.get(self.screen.active);
                if let Some(key) = pane.map(|p| p.key) {
                    self.scroll_pane(key, lines);
                }
            }
            Act::Latest => {
                if let Some(pane) = self.screen.panes.get_mut(self.screen.active) {
                    pane.back = 0;
                }
            }
            Act::Period(at) => self.period(at),
            Act::Section(side) => self.section(side),
            Act::Put(words) => return self.put(&words),
            other => return Some(other),
        }
        self.settle();
        None
    }

    /// Marks a period of the usage, or no longer.
    fn period(&mut self, at: usize) {
        // The page counts back from the newest one.
        let last = self.usage.periods.len().saturating_sub(1);
        let back = last.saturating_sub(at);
        let marked = &mut self.usage.at;
        *marked = Some(back).filter(|back| *marked != Some(*back));
    }

    fn section(&mut self, side: Side) {
        let closed = &mut self.screen.aside.closed;
        let before = closed.len();
        closed.retain(|open| *open != side);
        if closed.len() == before {
            closed.push(side);
        }
    }

    fn put(&mut self, words: &str) -> Option<Act> {
        self.close();
        self.screen.focus = Focus::Write;
        let pane = self.screen.panes.get_mut(self.screen.active)?;
        if let Some(Act::Say(words)) = write::put(pane, words) {
            self.notice = words;
        }
        // The words are saved like typed ones.
        Some(Act::Redraw)
    }

    pub fn close(&mut self) {
        if self.sheet.take().is_none() {
            self.wish.called = None;
        }
    }

    fn focus(&mut self, focus: Focus) {
        let (for_rail, for_aside) = lay::room(self.size.0);
        self.wish.called = match focus {
            Focus::Rail if !for_rail => Some(Called::Rail),
            Focus::Aside if !for_aside => Some(Called::Aside),
            _ => None,
        };
        match focus {
            Focus::Rail => self.wish.rail = true,
            Focus::Aside => self.wish.aside = true,
            Focus::Write | Focus::Stream => {}
        }
        self.screen.focus = focus;
    }

    fn toggle(&mut self, part: Called) {
        let (for_rail, for_aside) = lay::room(self.size.0);
        let (beside, wish, focus) = match part {
            Called::Rail => (for_rail, &mut self.wish.rail, Focus::Rail),
            Called::Aside => (for_aside, &mut self.wish.aside, Focus::Aside),
        };
        if beside {
            *wish = !*wish;
        } else if self.wish.called == Some(part) {
            self.wish.called = None;
            self.screen.focus = Focus::Write;
        } else {
            // Called over the panes it also gets the keys.
            self.wish.called = Some(part);
            self.screen.focus = focus;
        }
    }

    fn next_pane(&mut self) {
        let count = self.screen.panes.len();
        let next = self.screen.active.saturating_add(1);
        self.screen.active = next.checked_rem(count).unwrap_or_default();
    }

    fn show_pane(&mut self, key: PaneKey) {
        if let Some(index) = self.screen.panes.iter().position(|p| p.key == key) {
            self.screen.active = index;
        }
        if matches!(self.screen.focus, Focus::Rail | Focus::Aside) {
            self.focus(Focus::Write);
        }
    }

    fn grow(&mut self, columns: i16, rows: i16) {
        let wish = &mut self.wish;
        if columns == 0 && rows == 0 {
            wish.columns = 50;
            wish.rows = 50;
        }
        wish.columns = wish.columns.saturating_add_signed(columns).clamp(20, 80);
        wish.rows = wish.rows.saturating_add_signed(rows).clamp(20, 80);
        self.notice = format!("Columns {}%, rows {}%", wish.columns, wish.rows);
    }

    fn fold(&mut self, message: i64, step: Option<usize>) {
        let Some(pane) = self.screen.panes.get_mut(self.screen.active) else {
            return;
        };
        for entry in &mut pane.entries {
            let Entry::Steps { id, steps, open } = entry else {
                continue;
            };
            if *id != message {
                continue;
            }
            match step {
                None => *open = !*open,
                Some(at) => {
                    if let Some(step) = steps.get_mut(at) {
                        step.open = !step.open;
                    }
                }
            }
        }
    }

    /// Opens every tool call, or folds them all when none is folded.
    fn fold_all(&mut self) {
        let Some(pane) = self.screen.panes.get_mut(self.screen.active) else {
            return;
        };
        let folded = pane
            .entries
            .iter()
            .any(|e| matches!(e, Entry::Steps { open: false, .. }));
        for entry in &mut pane.entries {
            if let Entry::Steps { open, .. } = entry {
                *open = folded;
            }
        }
    }
}

fn small(canvas: &mut Canvas, look: &Look) {
    let (w, h) = lay::SMALLEST;
    let area = canvas.area;
    let lines = [
        "Make this window".to_owned(),
        format!("{w} by {h} or larger"),
    ];
    let top = (area.h / 2).saturating_sub(1);
    for (words, y) in lines.iter().zip(top..) {
        let left = area.w.saturating_sub(crate::draw::columns(words)) / 2;
        canvas.put(area.line(y).left(left).1, words, Ink::new(look.muted));
    }
}

/// Whether a box is done once this was chosen in it.
fn closes(act: &Act) -> bool {
    !matches!(
        act,
        Act::Redraw
            | Act::Say(_)
            | Act::Put(_)
            | Act::CloseOver
            | Act::Over(_)
            | Act::Queued {
                what: Waiting::Drop | Waiting::Earlier | Waiting::Later,
                ..
            }
    )
}
