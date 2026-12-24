//! Small lines above the box: attached files and messages that wait.
use crate::{
    act::{Act, Over, Waiting},
    draw::{Area, Canvas, Ink, Look, columns},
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

pub fn height(pane: &Pane, screen: u16) -> u16 {
    let (lines, more) = shown(pane, screen);
    let unsure = (0..lines).filter(|at| doubt(pane, *at).is_some()).count();
    u16::try_from(lines.saturating_add(unsure))
        .unwrap_or(u16::MAX)
        .saturating_add(u16::from(more))
        .saturating_add(u16::from(!pane.write.files.is_empty()))
}

pub fn draw(canvas: &mut Canvas, area: Area, pane: &Pane, look: &Look) {
    let (lines, more) = shown(pane, canvas.area.h);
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
        at = at.saturating_add(1);
    }
    if !pane.write.files.is_empty() {
        files(canvas, area.line(at), &pane.write.files, look);
    }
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
    canvas.put(room.left(9).1, why, Ink::new(look.muted));
}

/// A cross in the middle of three columns.
fn remove(canvas: &mut Canvas, place: Area, act: Act, look: &Look) {
    canvas.put(place.left(1).1, "×", Ink::new(look.muted));
    canvas.zone(place, act);
}

/// The names of the files in one line, each with a cross. What does not fit is
/// counted.
fn files(canvas: &mut Canvas, line: Area, files: &[String], look: &Look) {
    let mut left = line;
    canvas.put(left, "Files", Ink::new(look.muted));
    left = left.left(9).1;
    for (at, path) in files.iter().enumerate() {
        let rest = files.len().saturating_sub(at).saturating_sub(1);
        let more = format!("+{rest}");
        let keep = if rest > 0 {
            columns(&more).saturating_add(1)
        } else {
            0
        };
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let room = left.w.saturating_sub(keep).saturating_sub(4);
        let wide = columns(name).min(room);
        if wide < columns(name).min(6) {
            let count = format!("+{}", rest.saturating_add(1));
            canvas.put(left, &count, Ink::new(look.muted));
            return;
        }
        let (word, after) = left.left(wide);
        canvas.put(word, name, Ink::new(look.text));
        let (cross, after) = after.left(3);
        remove(canvas, cross, Act::Detach(at), look);
        left = after.left(1).1;
    }
}
