//! The line under the box. Before the first message it names every choice,
//! afterwards it only says what they are.
use super::fresh;
use crate::{
    act::{Act, Over},
    draw::{Area, Canvas, Ink, Look, columns},
    model::Pane,
};

const GAP: u16 = 3;
/// A full context window: the agent starts to forget.
const TIGHT: f32 = 0.9;

struct Part {
    name: &'static str,
    value: String,
    act: Act,
}

impl Part {
    fn new(name: &'static str, value: &str, over: Over) -> Self {
        Self {
            name,
            value: value.to_owned(),
            act: Act::Over(over),
        }
    }

    fn wide(&self, named: bool) -> u16 {
        let name = if named {
            columns(self.name).saturating_add(1)
        } else {
            0
        };
        name.saturating_add(columns(&self.value))
    }
}

fn or<'a>(words: &'a str, other: &'a str) -> &'a str {
    if words.is_empty() { other } else { words }
}

fn everything(pane: &Pane) -> Vec<Part> {
    let card = &pane.card;
    let here = or(&pane.here, "This one");
    let computer = card.computer.as_deref().unwrap_or(here);
    let effort = pane.effort.as_deref().unwrap_or("Default");
    vec![
        Part::new("Project", or(&card.project, "None"), Over::Projects),
        Part::new("Computer", computer, Over::Computers),
        Part::new("Model", or(&pane.model, "Choose one"), Over::Models),
        Part::new("Effort", effort, Over::Efforts),
        Part::new("Access", &pane.access, Over::Access),
    ]
}

/// Which parts go on which line, side by side as far as they fit.
fn flow(parts: &[Part], width: u16, named: bool) -> Vec<Vec<&Part>> {
    let mut out: Vec<Vec<&Part>> = vec![Vec::new()];
    let mut used = 0_u16;
    for part in parts {
        let wide = part.wide(named);
        let need = used.saturating_add(wide);
        if used > 0 && need > width {
            out.push(Vec::new());
            used = 0;
        }
        if let Some(line) = out.last_mut() {
            line.push(part);
        }
        used = used.saturating_add(wide).saturating_add(GAP);
    }
    out
}

/// The lines of a new thread, without their names if the screen is low.
fn lines(parts: &[Part], width: u16, screen: u16) -> (Vec<Vec<&Part>>, bool) {
    let named = flow(parts, width, true);
    if named.len() <= usize::from((screen / 4).max(1)) {
        (named, true)
    } else {
        (flow(parts, width, false), false)
    }
}

pub fn height(pane: &Pane, width: u16, screen: u16) -> u16 {
    // A notice takes the place of the first line, so the box does not move.
    if !fresh(pane) {
        return 1;
    }
    let parts = everything(pane);
    u16::try_from(lines(&parts, width, screen).0.len()).unwrap_or(1)
}

pub fn draw(canvas: &mut Canvas, area: Area, pane: &Pane, look: &Look) {
    if !pane.notice.is_empty() {
        canvas.put(area.line(0), &pane.notice, Ink::new(look.text));
    } else if fresh(pane) {
        let parts = everything(pane);
        let (lines, named) = lines(&parts, area.w, canvas.area.h);
        for (at, line) in (0..area.h).zip(lines) {
            let mut left = area.line(at);
            for part in line {
                left = one(canvas, left, (part, named), look).left(GAP).1;
            }
        }
    } else {
        small(canvas, area.line(0), pane, look);
    }
}

/// Draws a part and returns the room after it.
fn one(canvas: &mut Canvas, place: Area, (part, named): (&Part, bool), look: &Look) -> Area {
    let mut left = place;
    if named {
        let next = canvas.put(left, part.name, Ink::new(look.muted));
        left = after(left, next.saturating_add(1));
    }
    let next = canvas.put(left, &part.value, Ink::new(look.text));
    let (zone, rest) = place.left(next.saturating_sub(place.x));
    canvas.zone(zone, part.act.clone());
    rest
}

fn after(place: Area, x: u16) -> Area {
    place.left(x.saturating_sub(place.x)).1
}

/// Model, effort, access and what is left of the context, as far as they fit.
fn small(canvas: &mut Canvas, line: Area, pane: &Pane, look: &Look) {
    let mut parts = vec![Part::new(
        "",
        or(&pane.model, "Choose a model"),
        Over::Models,
    )];
    if let Some(effort) = &pane.effort {
        parts.push(Part::new("", effort, Over::Efforts));
    }
    parts.push(Part::new("", &pane.access, Over::Access));
    let help = Part::new("", "? help", Over::Keys);
    let empty = pane.write.text.is_empty() && pane.ask.is_none();
    let wide = |parts: &[Part]| {
        parts.iter().fold(0_u16, |sum, part| {
            sum.saturating_add(part.wide(false)).saturating_add(GAP)
        })
    };
    let used = pane.context.map(|share| (share, percent(share)));
    let context = used.map(|(share, n)| (share, [format!("{n}% context"), format!("{n}%")]));
    let need = wide(&parts);
    let mut room = line.w;
    if let Some((share, words)) = &context {
        let free = line.w.saturating_sub(need);
        if let Some(words) = words.iter().find(|w| columns(w) <= free) {
            let bad = *share >= TIGHT;
            let ink = Ink::new(if bad { look.warn } else { look.muted });
            room = canvas.put_right(line, words, ink).saturating_sub(line.x);
        }
    }
    let with_help = need
        .saturating_add(columns(&help.value))
        .saturating_add(GAP);
    if empty && with_help <= room {
        parts.push(help);
    }
    let count = parts.len();
    let mut left = line.left(room).0;
    for (at, part) in parts.iter().enumerate() {
        let ink = Ink::new(if part.act == Act::Over(Over::Keys) {
            look.faint
        } else {
            look.muted
        });
        let later = wide(parts.get(at.saturating_add(1)..).unwrap_or_default());
        // A long model name gives way, so the access level is always read.
        let own = left.w.saturating_sub(later).max(1);
        let next = canvas.put(left.left(own).0, &part.value, ink);
        let (zone, rest) = left.left(next.saturating_sub(left.x));
        canvas.zone(zone, part.act.clone());
        left = rest;
        if at.saturating_add(1) < count {
            canvas.put(left, " · ", Ink::new(look.faint));
            left = left.left(GAP).1;
        }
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
