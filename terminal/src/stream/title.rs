//! The line above a conversation: where it works, its title, and what opens
//! the parts of the window that are hidden.
use super::{View, clean};
use crate::{
    act::{Act, Over},
    draw::{Area, Canvas, Icon, Ink, Look, columns},
    model::Pane,
};

/// Columns between two parts.
const GAP: u16 = 2;

/// Nothing was said yet, so its place can still be chosen.
pub fn blank(pane: &Pane) -> bool {
    pane.entries.is_empty() && pane.started.is_none() && !pane.older && pane.ask.is_none()
}

/// One thing the line says about where the thread works.
pub struct Fact {
    icon: Option<Icon>,
    words: String,
    ink: Ink,
    act: Option<Act>,
}

/// Columns of a picture and the room after it.
fn room(icon: Option<Icon>) -> u16 {
    icon.map_or(0, Icon::room)
}

impl Fact {
    pub fn wide(&self) -> u16 {
        columns(&self.words).saturating_add(room(self.icon))
    }

    /// Draws it and returns the room after it.
    pub fn draw(&self, canvas: &mut Canvas, line: Area, look: &Look) -> Area {
        if let Some(icon) = self.icon {
            canvas.put(line.left(1).0, icon.words(), Ink::new(look.muted));
        }
        let words = line.left(room(self.icon)).1;
        let end = canvas.put(words, &self.words, self.ink);
        let used = end.saturating_sub(line.x);
        if let Some(act) = &self.act {
            canvas.zone(line.left(used).0, act.clone());
        }
        line.left(used.saturating_add(GAP)).1
    }
}

/// The project, the computer and the branch. In a new thread the first two
/// can be chosen here.
pub fn facts(pane: &Pane, look: &Look) -> Vec<Fact> {
    let card = &pane.card;
    let new = blank(pane);
    let muted = Ink::new(look.muted);
    let plain = |words: &str| clean::line(words);
    let project = plain(&card.project);
    let ink = Ink::new(look.hue(&card.project));
    let computer = card.computer.as_deref().unwrap_or(&pane.here);
    let branch = card.branch.as_deref().unwrap_or_default();
    let over = |over| new.then_some(Act::Over(over));
    let mut all = vec![
        Fact {
            icon: None,
            words: project,
            ink,
            act: over(Over::Projects),
        },
        Fact {
            icon: Some(Icon::Computer),
            words: plain(computer),
            ink: muted,
            act: over(Over::Computers),
        },
        Fact {
            icon: Some(Icon::Branch),
            words: plain(branch),
            ink: muted,
            act: None,
        },
    ];
    all.retain(|fact| !fact.words.is_empty());
    all
}

/// Takes facts away until the title has its room: the branch goes first, the
/// project last.
fn fitting(mut all: Vec<Fact>, title: u16, line: u16) -> Vec<Fact> {
    // A long title is cut before everything else goes.
    let need = title.min((line / 2).max(16));
    let used = |all: &[Fact]| {
        let widths = all.iter().map(|f| f.wide().saturating_add(GAP));
        widths.fold(0_u16, u16::saturating_add)
    };
    while !all.is_empty() && used(&all).saturating_add(need) > line {
        all.pop();
    }
    all
}

/// The buttons for the list and the panel, where those are hidden. Only the
/// panes at the edges of the window have them. Returns the room between.
fn sides(canvas: &mut Canvas, line: Area, view: &View<'_>) -> Area {
    let ink = Ink::new(view.look.muted);
    let (rail, aside) = view.sides;
    let mut room = line;
    if !rail && line.x == 0 {
        let (button, rest) = room.left(3);
        canvas.put(button.left(1).1, Icon::Rail.words(), ink);
        canvas.zone(button, Act::ToggleRail);
        room = rest;
    }
    if !aside && line.right() == canvas.area.w {
        let (rest, button) = room.left(room.w.saturating_sub(3));
        canvas.put(button.left(1).1, Icon::Aside.words(), ink);
        canvas.zone(button, Act::ToggleAside);
        room = rest;
    }
    room.inside(if line.w >= 60 { 2 } else { 1 }, 0)
}

pub fn draw(canvas: &mut Canvas, line: Area, view: &View<'_>) {
    if line.h == 0 {
        return;
    }
    let look = view.look;
    let mut room = sides(canvas, line, view);
    let title = clean::line(&view.pane.card.title);
    let all = facts(view.pane, look);
    for fact in fitting(all, columns(&title), room.w) {
        room = fact.draw(canvas, room, look);
    }
    let end = canvas.put(room, &title, Ink::new(look.text).bold());
    if !blank(view.pane) && view.pane.thread > 0 {
        let place = room.left(end.saturating_sub(room.x)).0;
        let menu = Over::Menu {
            thread: view.pane.thread,
            message: None,
        };
        canvas.zone(place, Act::Over(menu));
    }
}
