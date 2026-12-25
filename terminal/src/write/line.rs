//! The tools in the box: what can be added at the left, who answers and the
//! way to send at the right. Before the first message the access is spelled
//! out, afterwards its picture is enough.
use super::{fresh, working};
use crate::{
    act::{Act, Over},
    draw::{Area, Canvas, Icon, Ink, Look, brand, columns},
    model::Pane,
};

/// Columns between two tools, and the button at the end.
const GAP: u16 = 2;
const SEND: u16 = 3;
/// A full context window: the agent starts to forget.
const TIGHT: f32 = 0.9;
/// The least of a model's name that is still a name.
const NAME: u16 = 8;
/// Steps in which things leave a narrow box.
const STEPS: u8 = 5;

/// A picture, words, or both.
struct Tool {
    mark: String,
    paint: Ink,
    /// Between both. Many pictures reach into the column after them.
    gap: u16,
    words: String,
    ink: Ink,
    act: Option<Act>,
}

impl Tool {
    fn wide(&self) -> u16 {
        let both = !self.mark.is_empty() && !self.words.is_empty();
        let gap = if both { self.gap } else { 0 };
        columns(&self.mark)
            .saturating_add(gap)
            .saturating_add(columns(&self.words))
    }

    fn draw(&self, canvas: &mut Canvas, room: Area) {
        let mut words = room;
        if !self.mark.is_empty() {
            let end = canvas.put(room, &self.mark, self.paint);
            words = after(room, end.saturating_add(self.gap));
        }
        canvas.put(words, &self.words, self.ink);
        if let Some(act) = &self.act {
            canvas.zone(room, act.clone());
        }
    }
}

fn after(place: Area, x: u16) -> Area {
    place.left(x.saturating_sub(place.x)).1
}

pub fn or<'a>(words: &'a str, other: &'a str) -> &'a str {
    if words.is_empty() { other } else { words }
}

fn wide(tools: &[Tool]) -> u16 {
    let sum = |sum: u16, tool: &Tool| sum.saturating_add(tool.wide()).saturating_add(GAP);
    tools.iter().fold(0, sum)
}

fn picture(icon: Icon, over: Over, ink: Ink) -> Tool {
    Tool {
        mark: icon.words().to_owned(),
        paint: ink,
        gap: 2,
        words: String::new(),
        ink,
        act: Some(Act::Over(over)),
    }
}

/// What can be added and how far the agent may go.
fn left(pane: &Pane, step: u8, look: &Look) -> Vec<Tool> {
    let quiet = Ink::new(look.muted);
    let mut out = Vec::new();
    if step < 5 {
        out.push(picture(Icon::Attach, Over::Attach, quiet));
    }
    if step < 3 {
        out.push(picture(Icon::Prompts, Over::Prompts, quiet));
    }
    if pane.access.is_empty() {
        return out;
    }
    let ink = if pane.access.starts_with("Sudo") {
        Ink::new(look.warn)
    } else {
        quiet
    };
    let icon = if pane.access.starts_with("Project") {
        Icon::Guarded
    } else {
        Icon::Full
    };
    let mut access = picture(icon, Over::Access, ink);
    if fresh(pane) {
        access.words.clone_from(&pane.access);
    }
    out.push(access);
    out
}

/// How full the context is, who answers and how hard it thinks.
fn right(pane: &Pane, step: u8, look: &Look) -> Vec<Tool> {
    let quiet = Ink::new(look.muted);
    let words = |words: String, ink, act| Tool {
        mark: String::new(),
        paint: ink,
        gap: 1,
        words,
        ink,
        act,
    };
    let mut out = Vec::new();
    if let Some(share) = pane.context.filter(|_| step < 2) {
        let full = share >= TIGHT;
        let ink = if full { Ink::new(look.warn) } else { quiet };
        let long = if step < 1 { "% context" } else { "%" };
        out.push(words(format!("{}{long}", percent(share)), ink, None));
    }
    let (mark, color) = brand(&pane.card.agent);
    out.push(Tool {
        mark,
        paint: Ink::new(color.unwrap_or(look.text)),
        gap: 1,
        words: or(&pane.model, "Choose a model").to_owned(),
        ink: Ink::new(look.text),
        act: Some(Act::Over(Over::Models)),
    });
    if let Some(effort) = pane.effort.as_ref().filter(|_| step < 4) {
        let act = Some(Act::Over(Over::Efforts));
        out.push(words(effort.clone(), quiet, act));
    }
    out
}

pub fn draw(canvas: &mut Canvas, line: Area, pane: &Pane, look: &Look) {
    if line.h == 0 {
        return;
    }
    let (room, end) = line.left(line.w.saturating_sub(SEND));
    send(canvas, end, pane, look);
    let all = |step| (left(pane, step, look), right(pane, step, look));
    let fits = |(a, b): &(Vec<Tool>, Vec<Tool>)| wide(a).saturating_add(wide(b)) <= room.w;
    let (add, who) = (0..STEPS).map(all).find(fits).unwrap_or_else(|| all(STEPS));
    // A long name of a model gives way before anything is drawn over.
    let start = room
        .w
        .saturating_sub(wide(&who))
        .max(wide(&add).min(room.w.saturating_sub(NAME)));
    put(canvas, room.left(start).0, &add);
    put(canvas, room.left(start).1, &who);
}

fn put(canvas: &mut Canvas, mut room: Area, tools: &[Tool]) {
    for (at, tool) in tools.iter().enumerate() {
        let later = wide(tools.get(at.saturating_add(1)..).unwrap_or_default());
        let most = room.w.saturating_sub(later).saturating_sub(GAP);
        let (own, rest) = room.left(tool.wide().min(most));
        tool.draw(canvas, own);
        room = rest.left(GAP).1;
    }
}

/// Sends what is written, or stops the turn while nothing is.
fn send(canvas: &mut Canvas, end: Area, pane: &Pane, look: &Look) {
    let empty = pane.write.text.trim().is_empty() && pane.write.files.is_empty();
    let (sign, ink, act) = match (empty, working(pane)) {
        (true, true) => (" ■ ", Ink::new(look.text), Some(Act::Stop)),
        (true, false) => (" ↑ ", Ink::new(look.faint), None),
        (false, _) => (
            " ↑ ",
            Ink::new(look.ground).on(look.accent).bold(),
            Some(Act::Send { queue: false }),
        ),
    };
    if end.w < SEND {
        return;
    }
    canvas.put(end, sign, ink);
    if let Some(act) = act {
        canvas.zone(end, act);
    }
}

/// Where a new thread starts, in the edge above the box.
pub fn places(canvas: &mut Canvas, edge: Area, pane: &Pane, look: &Look) {
    let card = &pane.card;
    let here = or(&pane.here, "This computer");
    let computer = card.computer.as_deref().unwrap_or(here);
    let hue = if card.project.is_empty() {
        look.muted
    } else {
        look.hue(&card.project)
    };
    let all = [
        (
            Icon::Folder,
            or(&card.project, "No project"),
            hue,
            Over::Projects,
        ),
        (Icon::Computer, computer, look.muted, Over::Computers),
    ];
    let mut room = edge;
    for (icon, words, color, over) in all {
        let need = columns(words).saturating_add(7);
        let (own, rest) = room.left(need.min(room.w));
        if own.w < 11 {
            return;
        }
        let ink = Ink::new(color);
        canvas.put(own, &" ".repeat(usize::from(own.w)), ink);
        let inner = own.inside(1, 0);
        canvas.put(inner, icon.words(), ink);
        let (name, arrow) = inner.left(3).1.left(own.w.saturating_sub(7));
        canvas.put(name, words, ink);
        canvas.put(arrow.left(1).1, Icon::Open.words(), Ink::new(look.muted));
        canvas.zone(own, Act::Over(over));
        room = rest.left(1).1;
    }
}

/// Whole percents. Anything used is at least one, and only full is 100.
fn percent(share: f32) -> u8 {
    let share = if share.is_finite() { share } else { 0. };
    if share <= 0. {
        return 0;
    }
    let steps = (1_u8..=99).filter(|n| f32::from(*n) <= share * 100. + 0.5);
    if share >= 1. {
        100
    } else {
        steps.max().unwrap_or(1)
    }
}
