//! Draws a box.
use super::{
    Row, Sheet,
    place::{Kind, Line, Plan, Spot, bare, kind, lines, marks, plan, top},
};
use crate::{
    act::{Act, Over},
    draw::{Area, Canvas, Icon, Ink, Look, columns},
};

pub fn draw(canvas: &mut Canvas, sheet: &Sheet, look: &Look) {
    let screen = canvas.area;
    let kind = kind(&sheet.kind);
    let plan = plan(sheet, screen);
    canvas.cursor = None;
    // Beside the box closes it, and the box itself keeps what is below quiet.
    canvas.zone(screen, Act::CloseOver);
    canvas.zone(plan.area, Act::Redraw);
    canvas.fill(plan.area, look.ground);
    canvas.frame(plan.area, "", Ink::new(look.line));
    if !kind.title.is_empty() {
        let edge = plan.area.line(0).inside(2, 0);
        let title = format!(" {} ", kind.title);
        canvas.put(edge, &title, Ink::new(look.text).bold());
    }
    if plan.search.h > 0 {
        search(canvas, plan.search, (sheet, &kind), look);
        if plan.list.y > plan.search.bottom() {
            across(canvas, plan.area, plan.search.bottom(), look);
        }
    }
    if plan.foot.h > 1 {
        across(canvas, plan.area, plan.foot.y, look);
    }
    let lines = lines(sheet, plan.airy);
    let room = usize::from(plan.list.h);
    let first = top(&lines, sheet.at, (sheet.spot.get().top, room));
    sheet.spot.set(Spot {
        list: plan.list,
        top: first,
        page: room,
        airy: plan.airy,
    });
    if sheet.found().len() == 0 && !bare(&sheet.kind) && plan.list.h > 0 {
        let words = nothing(sheet, &kind);
        canvas.put(plan.list.line(0).inside(2, 0), &words, Ink::new(look.muted));
    }
    let found: Vec<&Row> = sheet.found().collect();
    for (at, line) in (0..plan.list.h).zip(lines.iter().skip(first)) {
        let place = plan.list.line(at);
        match line {
            Line::Gap => {}
            Line::Head(name) => head(canvas, place, (sheet, name), look),
            Line::Row(n) => {
                if let Some(row) = found.get(*n) {
                    one(canvas, place, (sheet, row, *n == sheet.at), look);
                }
            }
        }
    }
    below(canvas, &plan, lines.len().saturating_sub(first), look);
    foot(canvas, &plan, (sheet, &kind), look);
}

/// A line through the box that parts what is typed from what is found.
fn across(canvas: &mut Canvas, area: Area, y: u16, look: &Look) {
    let line = area.line(y.saturating_sub(area.y));
    let words = "─".repeat(usize::from(line.w.saturating_sub(2)));
    canvas.put(line, &format!("├{words}┤"), Ink::new(look.line));
}

/// How many lines there are under the last one shown.
fn below(canvas: &mut Canvas, plan: &Plan, lines: usize, look: &Look) {
    let rest = lines.saturating_sub(usize::from(plan.list.h));
    if rest > 0 {
        let edge = plan.area.line(plan.area.h.saturating_sub(1)).inside(2, 0);
        canvas.put_right(edge, " ↓ ", Ink::new(look.muted));
    }
}

fn nothing(sheet: &Sheet, kind: &Kind) -> String {
    let find = sheet.find.trim();
    if sheet.busy {
        "Looking…".to_owned()
    } else if find.is_empty() || (sheet.rows.is_empty() && !sheet.sorted) {
        kind.none.to_owned()
    } else {
        format!("Nothing matches {find}")
    }
}

/// `38`, or `4 of 38` while something is typed.
fn count(sheet: &Sheet) -> String {
    let all = sheet.rows.len();
    if all == 0 || bare(&sheet.kind) {
        return String::new();
    }
    let more = if sheet.more { "+" } else { "" };
    if sheet.find.trim().is_empty() || sheet.sorted {
        format!("{all}{more}")
    } else {
        format!("{} of {all}{more}", sheet.found().len())
    }
}

/// The line that is typed in. It scrolls sideways with the cursor.
fn search(canvas: &mut Canvas, line: Area, (sheet, kind): (&Sheet, &Kind), look: &Look) {
    let line = line.inside(2, 0);
    let count = count(sheet);
    let start = canvas.put_right(line, &count, Ink::new(look.muted));
    let room = start.saturating_sub(line.x).saturating_sub(2);
    let (mut field, _) = line.left(room);
    if !bare(&sheet.kind) {
        canvas.put(field, Icon::Search.words(), Ink::new(look.muted));
        field = field.left(3).1;
    }
    let start = field;
    if let Some(sign) = super::keys::sign(&sheet.kind) {
        canvas.put(field, sign, Ink::new(look.accent));
        field = field.left(1).1;
    }
    let text = &sheet.field.text;
    if text.is_empty() {
        canvas.put(field, kind.hint, Ink::new(look.muted));
        canvas.cursor = Some((field.x, field.y));
        return;
    }
    let before = text.get(..sheet.field.at).unwrap_or(text);
    // Start late enough that the cursor and what is before it are shown.
    let mut from = 0_usize;
    for (at, _) in text.char_indices() {
        from = at;
        if columns(before.get(at..).unwrap_or_default()) < field.w.max(1) {
            break;
        }
    }
    canvas.put(field, text.get(from..).unwrap_or(text), Ink::new(look.text));
    if from > 0 {
        // The cursor has moved on, and what is before it goes on to the left.
        canvas.put(start.left(1).0, "…", Ink::new(look.muted));
    }
    let column = columns(before.get(from..).unwrap_or_default());
    canvas.cursor = Some((field.x.saturating_add(column), field.y));
}

fn head(canvas: &mut Canvas, line: Area, (sheet, name): (&Sheet, &str), look: &Look) {
    let line = line.inside(2, 0);
    let end = canvas.put(line, name, Ink::new(look.muted));
    let note = sheet.notes.iter().find(|(group, _)| group == name);
    if let Some((_, words)) = note {
        let used = end.saturating_add(2).saturating_sub(line.x);
        canvas.put_right(line.left(used).1, words, Ink::new(look.muted));
    }
}

fn one(canvas: &mut Canvas, line: Area, (sheet, row, chosen): (&Sheet, &Row, bool), look: &Look) {
    if chosen {
        canvas.fill(line, look.raised);
    }
    canvas.zone(line, row.act.clone());
    let inner = line.inside(2, 0);
    let (mark, words) = inner.left(marks(sheet));
    if row.on {
        canvas.put(mark, "✓", Ink::new(look.accent));
    }
    let ink = Ink::new(look.text);
    let hint_width = columns(&row.hint).min(words.w / 2);
    let (rest, hint) = words.left(words.w.saturating_sub(hint_width));
    canvas.put_right(hint, &row.hint, Ink::new(look.muted));
    let gap = if hint_width > 0 { 2 } else { 0 };
    let rest = rest.left(rest.w.saturating_sub(gap)).0;
    let end = canvas.put(rest, &row.label, if chosen { ink.bold() } else { ink });
    let after = rest.left(end.saturating_add(2).saturating_sub(rest.x)).1;
    let detail = beside(sheet, row);
    // Less than a word of it says nothing.
    if after.w >= columns(&detail).min(8) {
        canvas.put(after, &detail, Ink::new(look.muted));
    }
}

/// The words beside a name. A search shows no groups, so the account of a
/// model stands here.
fn beside(sheet: &Sheet, row: &Row) -> String {
    let parts = [row.group.as_str(), row.detail.as_str()];
    let grouped = sheet.find.trim().is_empty() || sheet.kind != Over::Models;
    let parts = parts.into_iter().skip(usize::from(grouped));
    let parts: Vec<&str> = parts.filter(|words| !words.is_empty()).collect();
    parts.join(" · ")
}

/// What the keys do here, or all of the chosen row's words.
fn foot(canvas: &mut Canvas, plan: &Plan, (sheet, kind): (&Sheet, &Kind), look: &Look) {
    let area = plan.foot.inside(2, 0);
    if area.h == 0 {
        return;
    }
    let gap = u16::from(area.h > 1);
    let area = area.top(gap).1;
    let unsure = |row: &Row| sheet.kind == Over::Queue && !row.detail.is_empty();
    if !kind.foot.is_empty() {
        let words = if sheet.chosen().is_some_and(unsure) {
            "tab send again, del remove"
        } else {
            kind.foot
        };
        canvas.put(area.line(0), words, Ink::new(look.muted));
        return;
    }
    let Some(row) = sheet.chosen() else { return };
    let rows = crate::write::rows(&row.detail, usize::from(area.w));
    for (at, (from, to)) in (0..area.h).zip(rows) {
        // The last line takes the rest, which then ends in an ellipsis.
        let last = at.saturating_add(1) == area.h;
        let to = if last { row.detail.len() } else { to };
        let words = row.detail.get(from..to).unwrap_or_default();
        canvas.put(area.line(at), words.trim_end(), Ink::new(look.muted));
    }
}
