//! What the pointer does. A click carries out what is drawn there, a drag
//! selects text and copies it, and the wheel moves what is under it.
use super::{select::Selection, view::View};
use crate::{
    act::{Act, Over},
    aside,
    draw::Area,
    model::{Entry, Focus, Page, PaneKey},
    over, pages, rail, stream, write,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use std::time::{Duration, Instant};

const TWICE: Duration = Duration::from_millis(400);
/// Lines for one step of the wheel.
const WHEEL: i32 = 3;

/// What the button that is down belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Held {
    #[default]
    Nothing,
    Box(usize),
    Talk(usize),
    Screen,
}

#[derive(Debug, Default)]
pub struct State {
    down: Option<(u16, u16)>,
    held: Held,
    last: Option<(Instant, (u16, u16), u8)>,
    /// Where a box opens that belongs to what was clicked.
    pub at: Option<(u16, u16)>,
    /// Where it was last, and what that lit.
    pub over: Option<(u16, u16)>,
    pub lit: Option<Area>,
}

impl State {
    /// A button is down.
    pub fn holds(&self) -> bool {
        self.down.is_some()
    }

    /// The first, second or third click in one place.
    fn clicks(&mut self, at: (u16, u16)) -> u8 {
        let again = self
            .last
            .filter(|(when, place, _)| *place == at && when.elapsed() < TWICE);
        let count = again.map_or(1, |(_, _, n)| if n >= 3 { 1 } else { n.saturating_add(1) });
        self.last = Some((Instant::now(), at, count));
        count
    }
}

impl View {
    pub fn pointer(&mut self, event: MouseEvent) -> Option<Act> {
        let at = (event.column, event.row);
        self.mouse.over = Some(at);
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.notice.clear();
                self.press(at, event)
            }
            MouseEventKind::Drag(MouseButton::Left) => self.drag(at, event),
            MouseEventKind::Up(MouseButton::Left) => self.let_loose(at, event),
            MouseEventKind::Down(MouseButton::Right) => self.menu(at),
            MouseEventKind::ScrollUp => self.wheel(at, WHEEL.saturating_neg()),
            MouseEventKind::ScrollDown => self.wheel(at, WHEEL),
            _ => None,
        }
    }

    fn hit(&self, (x, y): (u16, u16)) -> Option<Act> {
        self.canvas.as_ref()?.hit(x, y).cloned()
    }

    /// The list or the panel is here, beside or over the panes.
    pub fn side(&self, (x, y): (u16, u16)) -> Option<Focus> {
        let holds = |area: Option<Area>| area.is_some_and(|a| a.holds(x, y));
        if holds(self.places.rail) {
            Some(Focus::Rail)
        } else {
            holds(self.places.aside).then_some(Focus::Aside)
        }
    }

    pub fn pane_at(&self, (x, y): (u16, u16)) -> Option<usize> {
        let mut panes = self.places.panes.iter();
        panes.find(|(_, a)| a.holds(x, y)).map(|(i, _)| *i)
    }

    pub fn in_box(&self, index: usize, (x, y): (u16, u16)) -> bool {
        self.boxes.iter().any(|(i, a)| *i == index && a.holds(x, y))
    }

    fn press(&mut self, at: (u16, u16), event: MouseEvent) -> Option<Act> {
        let clicks = self.mouse.clicks(at);
        self.mouse.down = Some(at);
        self.mouse.at = Some(at);
        self.mouse.held = Held::Nothing;
        self.selection = None;
        for cache in self.caches.values_mut() {
            cache.clear();
        }
        if let Some(sheet) = &mut self.sheet {
            let _moved = over::hover(sheet, at.0, at.1);
            return Some(Act::Redraw);
        }
        if self.screen.page != Page::Threads {
            let whole = Area::new(0, 0, self.size.0, self.size.1);
            self.selection = Some(Selection::new(whole, at));
            self.mouse.held = Held::Screen;
            return Some(Act::Redraw);
        }
        if let Some(side) = self.side(at) {
            self.screen.focus = side;
            return Some(Act::Redraw);
        }
        if self.places.over {
            // Beside what was called over the panes: it goes away again.
            self.mouse.down = None;
            return Some(Act::CloseOver);
        }
        let index = self.pane_at(at)?;
        let key = self.screen.panes.get(index)?.key;
        self.press_pane(index, (at, clicks), event);
        // The keys go where the click was, whatever had them.
        Some(Act::Pane(key))
    }

    fn press_pane(&mut self, index: usize, (at, clicks): ((u16, u16), u8), event: MouseEvent) {
        let boxed = self.in_box(index, at);
        let Some(pane) = self.screen.panes.get_mut(index) else {
            return;
        };
        self.screen.focus = Focus::Write;
        if boxed {
            if write::mouse(pane, event).is_some() {
                self.mouse.held = Held::Box(index);
                if clicks == 2 {
                    let _word = write::word(pane);
                }
            }
            return;
        }
        self.caches
            .entry(pane.key)
            .or_default()
            .press(at.0, at.1, clicks);
        self.mouse.held = Held::Talk(index);
    }

    fn drag(&mut self, at: (u16, u16), event: MouseEvent) -> Option<Act> {
        match self.mouse.held {
            Held::Nothing => None,
            Held::Box(index) => write::mouse(self.screen.panes.get_mut(index)?, event),
            Held::Talk(index) => {
                let key = self.screen.panes.get(index)?.key;
                self.caches.get_mut(&key)?.drag(at.0, at.1)
            }
            Held::Screen => {
                self.selection.as_mut()?.drag(at);
                Some(Act::Redraw)
            }
        }
    }

    fn let_loose(&mut self, at: (u16, u16), event: MouseEvent) -> Option<Act> {
        let held = std::mem::take(&mut self.mouse.held);
        let down = self.mouse.down.take()?;
        match held {
            Held::Box(index) => return write::mouse(self.screen.panes.get_mut(index)?, event),
            Held::Talk(index) => {
                let pane = self.screen.panes.get(index)?;
                let cache = self.caches.get_mut(&pane.key)?;
                if cache.selects() {
                    return cache
                        .selection(pane)
                        .filter(|w| !w.is_empty())
                        .map(Act::Copy);
                }
            }
            Held::Screen => {
                let selection = self.selection?;
                if selection.from != selection.to {
                    let words = selection.text(self.canvas.as_ref()?);
                    return Some(if words.is_empty() {
                        Act::Redraw
                    } else {
                        Act::Copy(words)
                    });
                }
                self.selection = None;
            }
            Held::Nothing => {}
        }
        // What was pressed is done, unless the pointer left it.
        let act = self.hit(at)?;
        (self.hit(down).as_ref() == Some(&act)).then_some(act)
    }

    /// More about the thread or the message under the pointer.
    fn menu(&mut self, at: (u16, u16)) -> Option<Act> {
        if self.sheet.is_some() {
            return Some(Act::CloseOver);
        }
        if self.screen.page != Page::Threads {
            return None;
        }
        self.mouse.at = Some(at);
        if let Some(Act::Open { thread, .. }) = self.hit(at) {
            return Some(Act::Over(Over::Menu {
                thread,
                message: None,
            }));
        }
        if self.side(at).is_some() {
            return None;
        }
        let index = self.pane_at(at)?;
        self.screen.active = index;
        let message = (!self.in_box(index, at)).then(|| self.message_at(index, at));
        let pane = self.screen.panes.get(index)?;
        Some(Act::Over(Over::Menu {
            thread: pane.thread,
            message: message.flatten(),
        }))
    }

    fn message_at(&self, index: usize, (x, y): (u16, u16)) -> Option<i64> {
        let pane = self.screen.panes.get(index)?;
        let spot = self.caches.get(&pane.key)?.spot(x, y)?;
        // The line that offers older messages comes first.
        let entry = spot.slot.checked_sub(usize::from(pane.older))?;
        match pane.entries.get(entry)? {
            Entry::Said { id, .. } | Entry::Reply { id, .. } => Some(*id).filter(|id| *id > 0),
            _ => None,
        }
    }

    /// `lines` is negative upwards.
    fn wheel(&mut self, at: (u16, u16), lines: i32) -> Option<Act> {
        if let Some(sheet) = &mut self.sheet {
            return over::wheel(sheet, lines.signum());
        }
        if self.screen.page != Page::Threads {
            self.wheel_page(lines);
            return Some(Act::Redraw);
        }
        match self.side(at) {
            Some(Focus::Rail) => {
                rail::scroll(&mut self.screen.rail, lines);
                return Some(Act::Redraw);
            }
            Some(_) => {
                aside::scroll(&mut self.screen.aside, lines);
                return Some(Act::Redraw);
            }
            None => {}
        }
        let index = self.pane_at(at)?;
        let boxed = self.in_box(index, at);
        let pane = self.screen.panes.get_mut(index)?;
        if boxed && let Some(act) = write::wheel(pane, lines) {
            return Some(act);
        }
        let key = pane.key;
        if index == self.screen.active {
            // At the top this also brings older messages.
            return Some(Act::Scroll(lines.saturating_neg()));
        }
        self.scroll_pane(key, lines.saturating_neg());
        Some(Act::Redraw)
    }

    fn wheel_page(&mut self, lines: i32) {
        let code = if lines < 0 {
            KeyCode::Up
        } else {
            KeyCode::Down
        };
        let key = KeyEvent::new(code, KeyModifiers::NONE);
        for _ in 0..lines.unsigned_abs() {
            let _moved = match self.screen.page {
                Page::Usage => pages::usage_key(&mut self.usage, key),
                Page::Changes => pages::changes_key(&mut self.changes, key),
                Page::Threads => None,
            };
        }
    }

    /// Up is positive.
    pub fn scroll_pane(&mut self, key: PaneKey, lines: i32) {
        let mut panes = self.screen.panes.iter_mut();
        let Some(pane) = panes.find(|p| p.key == key) else {
            return;
        };
        let by = usize::try_from(lines.unsigned_abs()).unwrap_or(usize::MAX);
        pane.back = if lines > 0 {
            pane.back.saturating_add(by)
        } else {
            pane.back.saturating_sub(by)
        };
    }

    /// Lets go of what belonged to panes that are closed.
    pub fn forget(&mut self) {
        let open: Vec<PaneKey> = self.screen.panes.iter().map(|p| p.key).collect();
        self.caches
            .retain(|key, _: &mut stream::Cache| open.contains(key));
    }
}
