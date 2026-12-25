//! Messages that wait, on top of the box, and the files that go with the next.
use crate::{
    act::{Act, Over, Waiting},
    draw::{Area, Canvas, Icon, Ink, Look, columns},
    model::Pane,
};

/// Waiting messages shown at once, when the screen has the room.
const LINES: usize = 3;

/// How many of the waiting messages get a line, and whether one more line
/// says how many there are besides.
fn shown(pane: &Pane, screen: u16) -> (usize, bool) {
    let all = pane.queue.len();
    let room = if screen < 20 { 1 } else { LINES };
    if all <= room {
        (all, false)
    } else if room == 1 {
        (1, false)
    } else {
        (room.saturating_sub(1), true)
    }
}

/// Why a message may have arrived elsewhere, when it may.
fn doubt(pane: &Pane, at: usize) -> Option<&str> {
    let words = pane.doubts.get(at).map(String::as_str);
    words.filter(|words| !words.is_empty())
}

/// Waiting messages get an outline where the screen has the room.
fn framed(screen: u16) -> bool {
    screen >= 20
}

pub fn height(pane: &Pane, screen: u16) -> u16 {
    let (lines, more) = shown(pane, screen);
    if lines == 0 {
        return 0;
    }
    let unsure = (0..lines).filter(|at| doubt(pane, *at).is_some()).count();
    u16::try_from(lines.saturating_add(unsure))
        .unwrap_or(u16::MAX)
        .saturating_add(u16::from(more))
        .saturating_add(u16::from(framed(screen)))
}

/// Draws the messages that wait. `area` reaches one line into the box below,
/// where the outline of both meets.
pub fn draw(canvas: &mut Canvas, area: Area, pane: &Pane, edge: Ink, look: &Look) {
    let (lines, more) = shown(pane, canvas.area.h);
    if lines == 0 || area.h < 2 {
        return;
    }
    let area = if framed(canvas.area.h) {
        outline(canvas, area.inside(2, 0), edge, look)
    } else {
        area.top(area.h.saturating_sub(1)).0.inside(2, 0)
    };
    let mut at = 0_u16;
    for (index, words) in pane.queue.iter().enumerate().take(lines) {
        let besides = pane.queue.len().saturating_sub(1);
        let unsure = doubt(pane, index);
        let state = match unsure {
            Some(_) => "Unsure",
            None if pane.held => "Paused",
            None => "Queued",
        };
        let name = if lines == 1 && besides > 0 {
            format!("{state} {}", pane.queue.len())
        } else {
            state.to_owned()
        };
        waiting(canvas, area.line(at), (index, &name, words), look);
        at = at.saturating_add(1);
        if let Some(why) = unsure {
            again(canvas, area.line(at), (index, why), look);
            at = at.saturating_add(1);
        }
    }
    if more {
        let line = area.line(at);
        let words = format!("and {} more", pane.queue.len().saturating_sub(lines));
        let (_, rest) = line.left(9);
        canvas.put(rest, &words, Ink::new(look.muted));
        canvas.zone(line, Act::Over(Over::Queue));
    }
}

/// Three sides of a box that stands on the edge of the one below. Returns the
/// room in it.
fn outline(canvas: &mut Canvas, area: Area, edge: Ink, look: &Look) -> Area {
    let inner = canvas.frame(area, "", Ink::new(look.line));
    let foot = area.line(area.h.saturating_sub(1));
    let (corner, rest) = foot.left(1);
    canvas.put(corner, "┴", edge);
    let (flat, end) = rest.left(rest.w.saturating_sub(1));
    canvas.put(flat, &"─".repeat(usize::from(flat.w)), edge);
    canvas.put(end, "┴", edge);
    inner.inside(1, 0)
}

fn waiting(canvas: &mut Canvas, line: Area, (at, name, words): (usize, &str, &str), look: &Look) {
    let (line, cross) = line.left(line.w.saturating_sub(3));
    let next = canvas.put(line, name, Ink::new(look.muted));
    let used = next.saturating_sub(line.x).saturating_add(2).max(9);
    let words: String = words.split_whitespace().collect::<Vec<_>>().join(" ");
    canvas.put(line.left(used).1, &words, Ink::new(look.text));
    canvas.zone(line, Act::Over(Over::Queue));
    let act = Act::Queued {
        at,
        what: Waiting::Drop,
    };
    remove(canvas, cross, act, look);
}

/// Under a message that may have arrived: why, and the way to send it twice.
fn again(canvas: &mut Canvas, line: Area, (at, why): (usize, &str), look: &Look) {
    const WORDS: &str = "Send again";
    let line = line.left(line.w.saturating_sub(1)).0;
    let start = canvas.put_right(line, WORDS, Ink::new(look.accent));
    let act = Act::Queued {
        at,
        what: Waiting::Now,
    };
    let used = start.saturating_sub(line.x);
    canvas.zone(line.left(used).1, act);
    let room = line.left(used.saturating_sub(2)).0;
    // Below the words of the message, or from the start where that is tight.
    let below = room.left(9).1;
    let room = if columns(why) > below.w { room } else { below };
    canvas.put(room, why, Ink::new(look.muted));
}

/// A cross in the middle of three columns.
fn remove(canvas: &mut Canvas, place: Area, act: Act, look: &Look) {
    canvas.put(place.left(1).1, "×", Ink::new(look.muted));
    canvas.zone(place, act);
}

/// The names of the files in one line, each with a cross. What does not fit is
/// counted.
pub fn files(canvas: &mut Canvas, line: Area, files: &[String], look: &Look) {
    let mut left = line;
    for (at, path) in files.iter().enumerate() {
        let rest = files.len().saturating_sub(at).saturating_sub(1);
        let more = format!("+{rest}");
        let keep = if rest > 0 {
            columns(&more).saturating_add(1)
        } else {
            0
        };
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let room = left.w.saturating_sub(keep).saturating_sub(6);
        let wide = columns(name).min(room);
        if wide < columns(name).min(6) {
            let count = format!("+{}", rest.saturating_add(1));
            canvas.put(left, &count, Ink::new(look.muted));
            return;
        }
        canvas.put(left, Icon::Attach.words(), Ink::new(look.muted));
        let (word, after) = left.left(2).1.left(wide);
        canvas.put(word, name, Ink::new(look.text));
        let (cross, after) = after.left(3);
        remove(canvas, cross, Act::Detach(at), look);
        left = after.left(1).1;
    }
}
