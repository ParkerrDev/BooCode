//! What changed: the files at the left and the diff of one of them.
use super::{
    Changes, Hint, back, card,
    diff::{self, Kind, Line, Tone},
    hints,
};
use crate::{
    act::Act,
    aside::{changed, plus},
    draw::{Area, Canvas, Ink, Look, columns},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_segmentation::UnicodeSegmentation;

/// From this width on, the files stand beside the diff.
const WIDE: u16 = 100;
const FILES: u16 = 36;
/// Columns for the line number and the sign.
const GUTTER: u16 = 8;

/// One row of the screen: a line of the diff, or more of one that is long.
struct Row {
    line: usize,
    from: usize,
    to: usize,
}

fn clean(text: &str) -> String {
    text.replace('\t', "    ")
}

/// Cuts a line where the screen ends.
fn wrap(out: &mut Vec<Row>, (line, text): (usize, &str), wide: u16) {
    let wide = wide.max(2);
    if text.len() <= usize::from(wide) {
        out.push(Row {
            line,
            from: 0,
            to: text.len(),
        });
        return;
    }
    let (mut from, mut used) = (0, 0_u16);
    for (at, part) in text.grapheme_indices(true) {
        let need = columns(part);
        if used.saturating_add(need) > wide {
            out.push(Row { line, from, to: at });
            (from, used) = (at, 0);
        }
        used = used.saturating_add(need);
    }
    out.push(Row {
        line,
        from,
        to: text.len(),
    });
}

struct Paint<'a> {
    look: &'a Look,
    path: &'a str,
}

impl Paint<'_> {
    /// A line that is not code.
    fn aside(&self, canvas: &mut Canvas, area: Area, line: &Line) {
        let muted = Ink::new(self.look.muted);
        let room = area.left(GUTTER).1;
        if line.kind == Kind::Jump {
            canvas.put(area.left(4).1, "⋯", Ink::new(self.look.faint));
            canvas.put(room, line.text, muted.italic());
        } else {
            canvas.put(room, line.text, muted);
        }
    }

    fn code(&self, canvas: &mut Canvas, area: Area, (line, row): (&Line, &Row), text: &str) {
        let look = self.look;
        let (sign, color) = match line.kind {
            Kind::Added => ("+", Some(look.good)),
            Kind::Removed => ("-", Some(look.bad)),
            _ => ("", None),
        };
        let (gutter, room) = area.left(GUTTER);
        if row.from == 0 {
            let number = line.number.map_or_else(String::new, |n| n.to_string());
            let faint = Ink::new(color.map_or(look.faint, |c| look.soft(c, 70)));
            canvas.put_right(gutter.left(5).0, &number, faint);
            canvas.put(gutter.left(6).1, sign, Ink::new(color.unwrap_or(look.text)));
        }
        let mut at = 0_usize;
        let mut room = room;
        for (tone, part) in diff::tones(self.path, text) {
            let end = at.saturating_add(part.len());
            let from = row.from.max(at).saturating_sub(at);
            let to = row.to.min(end).saturating_sub(at);
            at = end;
            let Some(part) = part.get(from..to.max(from)).filter(|p| !p.is_empty()) else {
                continue;
            };
            let ink = match tone {
                Tone::Plain => Ink::new(color.unwrap_or(look.text)),
                Tone::Comment => Ink::new(look.muted),
                Tone::Text => Ink::new(look.string),
                Tone::Word => Ink::new(look.key),
            };
            let x = canvas.put(room, part, ink);
            room = room.left(x.saturating_sub(room.x)).1;
        }
    }
}

fn read(canvas: &mut Canvas, area: Area, changes: &Changes, look: &Look) {
    let Some(file) = changes.files.get(changes.at) else {
        changes.high.set((0, 0));
        return;
    };
    let lines = diff::lines(&changes.diff, &file.path);
    let texts: Vec<String> = lines.iter().map(|l| clean(l.text)).collect();
    let mut rows = Vec::new();
    let wide = area.w.saturating_sub(GUTTER);
    for (at, (text, line)) in texts.iter().zip(&lines).enumerate() {
        let code = !matches!(line.kind, Kind::Jump | Kind::Note);
        wrap(&mut rows, (at, text), if code { wide } else { u16::MAX });
    }
    if rows.is_empty() {
        let words = "Git does not follow this file yet, so there is nothing to compare.";
        let room = area.left(2).1;
        canvas.put(room, words, Ink::new(look.muted));
    }
    let high = usize::from(area.h);
    changes.high.set((rows.len(), high));
    let top = changes.top.min(rows.len().saturating_sub(high));
    let paint = Paint {
        look,
        path: &file.path,
    };
    for (y, row) in (0..area.h).zip(rows.iter().skip(top)) {
        let (Some(line), Some(text)) = (lines.get(row.line), texts.get(row.line)) else {
            continue;
        };
        match line.kind {
            Kind::Jump | Kind::Note => paint.aside(canvas, area.line(y), line),
            _ => paint.code(canvas, area.line(y), (line, row), text),
        }
    }
}

/// How far the file was read, at the right of the last line.
fn read_so_far(canvas: &mut Canvas, line: Area, changes: &Changes, look: &Look) -> Area {
    let (rows, high) = changes.high.get();
    if rows <= high {
        return line;
    }
    let top = changes.top.min(rows.saturating_sub(high));
    let shown = top.saturating_add(high).saturating_mul(100);
    let words = format!("{}%", shown.checked_div(rows).unwrap_or(100));
    let x = canvas.put_right(line, &words, Ink::new(look.muted));
    line.left(x.saturating_sub(line.x).saturating_sub(2)).0
}

fn files(canvas: &mut Canvas, area: Area, changes: &Changes, look: &Look) {
    let room = usize::from(area.h);
    let most = changes.files.len().saturating_sub(room);
    let top = changes.at.saturating_sub(room / 2).min(most);
    let shown = (top..).zip(changes.files.iter().skip(top));
    for (y, (at, file)) in (0..area.h).zip(shown) {
        let line = area.line(y);
        if at == changes.at {
            canvas.put(line, "▌", Ink::new(look.accent));
        }
        let inner = line.left(2).1;
        let inner = inner.left(inner.w.saturating_sub(1)).0;
        changed(canvas, inner, file, look);
        if at == changes.at {
            let room = plus(canvas, inner, (file.added, file.removed), look);
            let name = file.path.rsplit('/').next().unwrap_or_default();
            canvas.put(room, name, Ink::new(look.text).bold());
        }
        canvas.zone(line, Act::File(at));
    }
}

/// The title, and how much changed in all.
fn head(canvas: &mut Canvas, line: Area, changes: &Changes, look: &Look) {
    let sum = |of: fn(&crate::model::Changed) -> usize| {
        changes.files.iter().map(of).fold(0, usize::saturating_add)
    };
    let rest = plus(canvas, line, (sum(|f| f.added), sum(|f| f.removed)), look);
    let count = changes.files.len();
    let words = format!("{count} file{}", if count == 1 { "" } else { "s" });
    let x = canvas.put_right(rest, &words, Ink::new(look.muted));
    let title = line.left(x.saturating_sub(line.x).saturating_sub(2)).0;
    let words = if changes.title.is_empty() {
        "Changes"
    } else {
        &changes.title
    };
    back(canvas, title, words, look);
}

/// The outline of what is read, with the name of the file and how much of it
/// changed in the upper edge. Returns the room in it.
fn frame(canvas: &mut Canvas, area: Area, changes: &Changes, look: &Look) -> Area {
    let Some(file) = changes.files.get(changes.at) else {
        return area;
    };
    let at = changes.at.saturating_add(1);
    let name = format!("{at}/{}  {}", changes.files.len(), file.path);
    // A low window has no lines to spare for an outline.
    if area.h < 12 {
        let (line, rest) = area.top(1);
        let room = plus(canvas, line, (file.added, file.removed), look);
        canvas.put(room, &name, Ink::new(look.text).bold());
        return rest;
    }
    card(canvas, area, "", look);
    let edge = area.line(0).inside(2, 0);
    let count = |sign: char, n: usize| match n {
        0 => String::new(),
        n => format!("{sign}{n} "),
    };
    let blank = count('+', file.added) + &count('-', file.removed);
    if !blank.is_empty() {
        canvas.put_right(edge, &format!(" {blank}"), Ink::new(look.muted));
        let inside = edge.inside(1, 0);
        plus(canvas, inside, (file.added, file.removed), look);
    }
    let room = edge.w.saturating_sub(columns(&blank)).saturating_sub(2);
    let ink = Ink::new(look.text).bold();
    canvas.put(edge.left(room).0, &format!(" {name} "), ink);
    area.inside(1, 1)
}

pub fn draw(canvas: &mut Canvas, area: Area, changes: &Changes, look: &Look) {
    canvas.fill(area, look.ground);
    let gap = u16::from(area.h >= 16);
    head(canvas, area.line(0).inside(1, 0), changes, look);
    let (rest, foot) = area.top(area.h.saturating_sub(1));
    let body = rest.top(gap.saturating_add(1)).1;
    let body = body.top(body.h.saturating_sub(gap)).0;
    if changes.files.is_empty() {
        changes.high.set((0, 0));
        let room = body.left(1).1;
        canvas.put(
            room,
            "Nothing changed in this folder.",
            Ink::new(look.muted),
        );
    } else {
        let body = body.inside(1, 0);
        let page = if area.w >= WIDE {
            let (list, right) = body.left(FILES);
            card(canvas, list, "Files", look);
            files(canvas, list.inside(1, 1), changes, look);
            right.left(1).1
        } else {
            body
        };
        let page = frame(canvas, page, changes, look);
        read(canvas, page, changes, look);
    }
    let all = [
        Hint("esc", "close", Some(KeyCode::Esc)),
        Hint("n", "next file", Some(KeyCode::Char('n'))),
        Hint("p", "previous", Some(KeyCode::Char('p'))),
        Hint("↑↓", "scroll", None),
        Hint("space", "read on", Some(KeyCode::Char(' '))),
    ];
    let foot = read_so_far(canvas, foot.inside(1, 0), changes, look);
    hints(canvas, foot, &all, look);
}

/// Goes to another file and starts at its beginning.
fn turn(changes: &mut Changes, at: usize) {
    let at = at.min(changes.files.len().saturating_sub(1));
    if changes.at != at {
        changes.at = at;
        changes.top = 0;
    }
}

pub fn key(changes: &mut Changes, key: KeyEvent) -> Option<Act> {
    if key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return None;
    }
    let (rows, high) = changes.high.get();
    let most = rows.saturating_sub(high);
    let top = changes.top.min(most);
    let page = high.saturating_sub(2).max(1);
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => changes.top = top.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => changes.top = top.saturating_add(1).min(most),
        KeyCode::PageUp | KeyCode::Char('b') => changes.top = top.saturating_sub(page),
        // At the end of a file it goes on with the next one.
        KeyCode::Char(' ') if top >= most => turn(changes, changes.at.saturating_add(1)),
        KeyCode::Char(' ') | KeyCode::PageDown => changes.top = top.saturating_add(page).min(most),
        KeyCode::Home | KeyCode::Char('g') => changes.top = 0,
        KeyCode::End | KeyCode::Char('G') => changes.top = most,
        KeyCode::Right | KeyCode::Tab | KeyCode::Char('n' | 'l') => {
            turn(changes, changes.at.saturating_add(1));
        }
        KeyCode::Left | KeyCode::BackTab | KeyCode::Char('p' | 'h') => {
            turn(changes, changes.at.saturating_sub(1));
        }
        _ => return None,
    }
    Some(Act::Redraw)
}
