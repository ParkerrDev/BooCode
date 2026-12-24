//! The two lines of a thread, and what goes when there is no room.
use super::Paint;
use crate::{
    act::Act,
    draw::{Area, Canvas, Ink, Look, columns, spinner},
    model::{Card, State},
};
use unicode_segmentation::UnicodeSegmentation;

/// Columns a branch keeps before something else has to go.
const BRANCH: u16 = 8;
const BETWEEN: &str = " · ";

pub fn mark(state: State, beat: usize, look: &Look) -> (&'static str, u32) {
    match state {
        State::Working => (spinner(beat), look.accent),
        State::Waiting => ("!", look.warn),
        State::Fresh => ("●", look.good),
        State::Failed => ("×", look.bad),
        State::Idle | State::Draft => (" ", look.faint),
    }
}

/// Idle threads step back, what changed stands out.
fn title(card: &Card, on: bool, look: &Look) -> Ink {
    let ink = Ink::new(look.text);
    if on || !matches!(card.state, State::Idle | State::Draft) {
        ink.bold()
    } else {
        ink
    }
}

/// The part of a card at the right of its margin.
fn body(line: Area) -> Area {
    let (_, rest) = line.left(3);
    rest.left(rest.w.saturating_sub(1)).0
}

pub fn first(canvas: &mut Canvas, line: Area, card: &Card, paint: &Paint, on: bool) {
    let look = paint.look;
    let agents = paint.agents_work(card);
    let (sign, color) = match card.state {
        State::Idle | State::Fresh | State::Draft if agents => ("○", look.accent),
        state => mark(state, paint.beat, look),
    };
    canvas.put(line.left(1).1.left(1).0, sign, Ink::new(color));
    let room = body(line);
    let rename = paint.rail.rename.as_ref().filter(|r| r.thread == card.id);
    if let Some(rename) = rename {
        field(canvas, room, &rename.write, look);
    } else {
        canvas.put(room, &card.title, title(card, on, look));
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

/// What a second line has, the most useful first.
struct Facts<'a> {
    left: Vec<(&'a str, Ink)>,
    right: Vec<(String, Ink)>,
}

impl Facts<'_> {
    /// Columns it needs when the branch is as short as it can be.
    fn need(&self, branch: Option<usize>) -> u16 {
        let gap = columns(BETWEEN);
        let left = self.left.iter().enumerate().map(|(n, (words, _))| {
            let wide = columns(words);
            let wide = if branch == Some(n) {
                wide.min(BRANCH)
            } else {
                wide
            };
            wide.saturating_add(if n > 0 { gap } else { 0 })
        });
        let right = self
            .right
            .iter()
            .map(|(words, _)| columns(words).saturating_add(1));
        left.chain(right).fold(0, u16::saturating_add)
    }
}

/// Takes facts away until the rest fits: issues first, then the branch, the
/// pull request, the tasks, the computer. Project and time stay.
fn facts<'a>(card: &'a Card, look: &Look, room: u16) -> Facts<'a> {
    let muted = Ink::new(look.muted);
    let draft = card.state == State::Draft;
    let mut keep = [true; 5];
    let mut found = Facts {
        left: Vec::new(),
        right: Vec::new(),
    };
    for step in 0..=keep.len() {
        let [issue, branch, pull, tasks, computer] = keep;
        let some = |on: bool, words: Option<&'a str>, ink| {
            words.filter(|w| on && !w.is_empty()).map(|w| (w, ink))
        };
        let place = some(branch, card.branch.as_deref(), muted);
        let place = if draft {
            Some(("Draft", muted.italic()))
        } else {
            place
        };
        let left = [
            some(true, Some(&card.project), Ink::new(look.hue(&card.project))),
            some(computer, card.computer.as_deref(), muted),
            place,
        ];
        let done = card.tasks.map(|(done, all)| format!("{done}/{all}"));
        let right = [
            done.filter(|_| tasks).map(|t| (t, muted)),
            card.issue.clone().filter(|_| issue).map(|t| (t, muted)),
            card.pull
                .clone()
                .filter(|_| pull)
                .map(|t| (t, Ink::new(look.good))),
            Some((card.time.clone(), muted)).filter(|(t, _)| !t.is_empty()),
        ];
        found = Facts {
            left: left.into_iter().flatten().collect(),
            right: right.into_iter().flatten().collect(),
        };
        let last = found.left.len().checked_sub(1).filter(|_| branch);
        if found.need(last) <= room {
            break;
        }
        if let Some(gone) = keep.get_mut(step) {
            *gone = false;
        }
    }
    found
}

pub fn second(canvas: &mut Canvas, line: Area, card: &Card, look: &Look) {
    let mut room = body(line);
    let found = facts(card, look, room.w);
    // Two columns between the facts at the right, where nothing is cut for it.
    let more = u16::try_from(found.right.len()).unwrap_or_default();
    let gap = if found.need(None).saturating_add(more) <= room.w {
        2
    } else {
        1
    };
    for (words, ink) in found.right.iter().rev() {
        let x = canvas.put_right(room, words, *ink);
        room.w = x.saturating_sub(room.x).saturating_sub(gap);
    }
    for (n, (words, ink)) in found.left.iter().enumerate() {
        if n > 0 {
            let end = canvas.put(room, BETWEEN, Ink::new(look.faint));
            room = room.left(end.saturating_sub(room.x)).1;
        }
        let end = canvas.put(room, words, *ink);
        room = room.left(end.saturating_sub(room.x)).1;
    }
}

/// An agent below its thread, or a thread that is done with: one line.
pub fn single(canvas: &mut Canvas, line: Area, card: &Card, paint: &Paint, inner: bool) {
    let look = paint.look;
    let mut room = body(line);
    let (sign, color) = mark(card.state, paint.beat, look);
    if inner {
        let sign = if card.state == State::Idle {
            "✓"
        } else {
            sign
        };
        canvas.put(room.left(1).0, sign, Ink::new(color));
        room = room.left(2).1;
    } else {
        canvas.put(line.left(1).1.left(1).0, sign, Ink::new(color));
    }
    let x = canvas.put_right(room, &card.time, Ink::new(look.muted));
    room.w = x.saturating_sub(room.x).saturating_sub(1);
    let rename = paint.rail.rename.as_ref().filter(|r| r.thread == card.id);
    if let Some(rename) = rename {
        field(canvas, room, &rename.write, look);
    } else {
        canvas.put(room, &card.title, Ink::new(look.muted));
    }
}

pub fn open(card: &Card) -> Act {
    Act::Open {
        thread: card.id,
        beside: false,
    }
}
