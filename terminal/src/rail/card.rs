//! A thread in the list, as the desktop's card has it: its name and time,
//! then where it runs, and what goes when there is no room.
use super::{Paint, rows::Row};
use crate::{
    act::Act,
    draw::{Area, Canvas, Icon, Ink, Look, brand, columns, spinner},
    model::{Card, State},
};
use unicode_segmentation::UnicodeSegmentation;

/// Columns a branch keeps before something else has to go.
const BRANCH: u16 = 9;

/// The part of a line inside a border, or where a border would be.
pub fn flat(line: Area) -> Area {
    let (_, rest) = line.left(3);
    rest.left(rest.w.saturating_sub(3)).0
}

/// The border of a card has the color of its project, brighter when open.
fn edge(card: &Card, paint: &Paint, on: bool) -> u32 {
    let look = paint.look;
    let open = paint.open == Some(card.id);
    let hue = if card.project.is_empty() {
        look.muted
    } else {
        look.hue(&card.project)
    };
    if on {
        look.accent
    } else if open {
        hue
    } else {
        look.soft(hue, 34)
    }
}

/// Any line of a card, its border included.
pub fn draw(canvas: &mut Canvas, line: Area, row: Row, paint: &Paint) {
    let Some(card) = row.card().and_then(|at| paint.card(at)) else {
        return;
    };
    let on = paint.on.is_some_and(|stop| row.of(stop, paint.rail));
    let lead = paint.on.map(|stop| super::holds(stop, row.card()));
    let color = Ink::new(edge(card, paint, lead == Some(true)));
    let (_, frame) = line.left(1);
    let frame = frame.left(frame.w.saturating_sub(1)).0;
    let across = "─".repeat(usize::from(frame.w.saturating_sub(2)));
    match row {
        Row::Top(_) => {
            canvas.put(frame, &format!("╭{across}╮"), color);
        }
        Row::Bottom(_) => {
            canvas.put(frame, &format!("╰{across}╯"), color);
        }
        Row::Thin(_) => {
            if on || paint.open == Some(card.id) {
                canvas.put(frame, "▌", color);
            }
        }
        _ if paint.boxed => {
            canvas.put(frame, "│", color);
            canvas.put_right(frame, "│", color);
        }
        _ => {
            canvas.put(frame, "▌", color);
        }
    }
    let room = flat(line);
    let mut act = open(card);
    match row {
        Row::Title(_) => first(canvas, room, card, paint, on),
        Row::Facts(_) => second(canvas, room, card, paint),
        Row::Thin(_) => thin(canvas, room, card, paint),
        Row::More(_, count) => {
            let words = format!("{count} more");
            canvas.put(room.left(2).1, &words, Ink::new(paint.look.muted));
        }
        Row::Agent(at, _) => {
            if let Some(agent) = paint.card(at) {
                inner(canvas, room, agent, (paint, on));
                act = open(agent);
            }
        }
        _ => {}
    }
    canvas.zone(line, act);
}

/// How it stands with a thread, at the right of its name.
fn status(card: &Card, paint: &Paint) -> Vec<(String, Ink)> {
    let look = paint.look;
    let time = (card.time.clone(), Ink::new(look.muted));
    let mark = |sign: &str, color| vec![(format!("{sign} "), Ink::new(color)), time.clone()];
    match card.state {
        State::Working => mark(spinner(paint.beat), look.accent),
        State::Waiting => vec![("Approval".to_owned(), Ink::new(look.warn))],
        State::Failed => vec![("Failed".to_owned(), Ink::new(look.bad))],
        _ if paint.agents_work(card) => mark(spinner(paint.beat), look.muted),
        State::Fresh => mark("●", look.good),
        State::Draft => vec![("Draft".to_owned(), Ink::new(look.muted).italic())],
        State::Idle => vec![time],
    }
}

/// Writes these against the right edge and returns what is left before them.
fn right(canvas: &mut Canvas, mut room: Area, words: &[(String, Ink)], gap: u16) -> Area {
    for (words, ink) in words.iter().rev().filter(|(w, _)| !w.is_empty()) {
        let x = canvas.put_right(room, words, *ink);
        room.w = x.saturating_sub(room.x).saturating_sub(gap);
    }
    room
}

fn first(canvas: &mut Canvas, room: Area, card: &Card, paint: &Paint, on: bool) {
    let look = paint.look;
    let room = right(canvas, room, &status(card, paint), 0);
    let room = room.left(room.w.saturating_sub(1)).0;
    let ink = Ink::new(look.text);
    let bold = on || paint.open == Some(card.id) || card.state == State::Fresh;
    title(
        canvas,
        room,
        card,
        (paint, if bold { ink.bold() } else { ink }),
    );
}

/// The name, or the field in which it is being changed.
fn title(canvas: &mut Canvas, room: Area, card: &Card, (paint, ink): (&Paint, Ink)) {
    let rename = paint.rail.rename.as_ref().filter(|r| r.thread == card.id);
    match rename {
        Some(rename) => field(canvas, room, &rename.write, paint.look),
        None => {
            canvas.put(room, &card.title, ink);
        }
    }
}

/// The title as a field, moved so that the cursor can be seen.
fn field(canvas: &mut Canvas, room: Area, write: &crate::model::Write, look: &Look) {
    let before = write.text.get(..write.at).unwrap_or_default();
    let most = room.w.saturating_sub(1);
    let mut hidden = 0_usize;
    let mut wide = columns(before);
    for part in before.graphemes(true) {
        if wide <= most {
            break;
        }
        hidden = hidden.saturating_add(part.len());
        wide = wide.saturating_sub(columns(part));
    }
    let shown = write.text.get(hidden..).unwrap_or_default();
    canvas.fill(room, look.ground);
    canvas.put(room, shown, Ink::new(look.text).under());
    canvas.cursor = Some((room.x.saturating_add(wide), room.y));
}

/// What a second line has, from the left and from the right.
#[derive(Default)]
struct Facts {
    left: Vec<(String, Ink)>,
    right: Vec<(String, Ink)>,
    /// The last one at the left is a branch, which can be cut.
    cut: bool,
}

impl Facts {
    /// Columns it needs when the branch is as short as it can be.
    fn need(&self) -> u16 {
        let last = self.left.len().checked_sub(1).filter(|_| self.cut);
        let left = self.left.iter().enumerate().map(|(n, (words, _))| {
            let wide = columns(words);
            let wide = if last == Some(n) {
                wide.min(BRANCH)
            } else {
                wide
            };
            wide.saturating_add(2)
        });
        let right = self.right.iter();
        let right = right.map(|(words, _)| columns(words).saturating_add(1));
        let all = left.chain(right).fold(0, u16::saturating_add);
        all.saturating_sub(1)
    }
}

/// Takes facts away until the rest fits: issues first, then the pull request,
/// the branch, the tasks, the computer. What works in it stays.
fn facts(card: &Card, paint: &Paint, room: u16) -> Facts {
    let look = paint.look;
    let muted = Ink::new(look.muted);
    let with = |icon: Icon, words: &str| (icon.with(words), muted);
    let here = paint.rail.computer.as_str();
    let computer = card.computer.as_deref().unwrap_or(here);
    let project = Some(card.project.as_str()).filter(|p| paint.rail.recent && !p.is_empty());
    let (mark, color) = brand(&card.agent);
    let mut keep = [true; 5];
    let mut found = Facts::default();
    for step in 0..=keep.len() {
        let [issue, pull, branch, tasks, device] = keep;
        let place = card.branch.as_deref().filter(|_| branch);
        let left = [
            project.map(|p| (p.to_owned(), Ink::new(look.hue(p)))),
            (device && !computer.is_empty()).then(|| with(Icon::Computer, computer)),
            place.map(|b| with(Icon::Branch, b)),
        ];
        let done = card.tasks.map(|(done, all)| format!("{done}/{all}"));
        let number = card.pull.clone().filter(|_| pull);
        let right = [
            done.filter(|_| tasks).map(|t| (t, muted)),
            card.issue.clone().filter(|_| issue).map(|t| (t, muted)),
            number.map(|t| (t, Ink::new(look.good))),
            (!mark.is_empty()).then(|| (mark.clone(), Ink::new(color.unwrap_or(look.text)))),
        ];
        found = Facts {
            left: left.into_iter().flatten().collect(),
            right: right.into_iter().flatten().collect(),
            cut: place.is_some(),
        };
        if found.need() <= room {
            break;
        }
        if let Some(gone) = keep.get_mut(step) {
            *gone = false;
        }
    }
    found
}

fn second(canvas: &mut Canvas, room: Area, card: &Card, paint: &Paint) {
    let found = facts(card, paint, room.w);
    let mut room = right(canvas, room, &found.right, 1);
    for (words, ink) in &found.left {
        let end = canvas.put(room, words, *ink);
        room = room.left(end.saturating_sub(room.x).saturating_add(2)).1;
    }
}

/// An agent inside the card of its thread.
fn inner(canvas: &mut Canvas, room: Area, card: &Card, (paint, on): (&Paint, bool)) {
    let look = paint.look;
    let (sign, color) = match card.state {
        State::Working => (spinner(paint.beat), look.accent),
        State::Waiting => ("!", look.warn),
        State::Failed => ("×", look.bad),
        State::Idle | State::Fresh | State::Draft => ("✓", look.muted),
    };
    canvas.put(room.left(1).0, sign, Ink::new(color));
    let time = [(card.time.clone(), Ink::new(look.muted))];
    let room = right(canvas, room.left(2).1, &time, 1);
    let ink = if on || paint.open == Some(card.id) {
        Ink::new(look.text).bold()
    } else {
        Ink::new(look.muted)
    };
    title(canvas, room, card, (paint, ink));
}

/// A thread that is done with, on one line.
fn thin(canvas: &mut Canvas, room: Area, card: &Card, paint: &Paint) {
    let muted = Ink::new(paint.look.muted);
    let time = [(card.time.clone(), muted)];
    let room = right(canvas, room, &time, 1);
    title(canvas, room, card, (paint, muted));
}

fn open(card: &Card) -> Act {
    Act::Open {
        thread: card.id,
        beside: false,
    }
}
