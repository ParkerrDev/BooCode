//! The pointer in the box: a click places the cursor and a drag selects.
//! Crosses and answers are zones of the canvas.
use super::{
    ask,
    edit::Step,
    text::{settle, word_end, word_start},
    wrap::at_column,
};
use crate::{act::Act, model::Pane};
use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

/// `None` when the pointer is not in the box, and no drag began there.
pub fn mouse(pane: &mut Pane, event: MouseEvent) -> Option<Act> {
    if pane.ask.is_some() {
        return None;
    }
    let inside = pane.write.memory.view.get().area;
    match event.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            if !inside.holds(event.column, event.row) {
                pane.write.memory.drag = None;
                return None;
            }
            let extend = event.modifiers.contains(KeyModifiers::SHIFT);
            let from = settle(&pane.write.text, pane.write.at);
            pane.write.at = place(pane, event);
            pane.write.mark = extend.then_some(from);
            let anchor = if extend { from } else { pane.write.at };
            pane.write.memory.drag = Some(anchor);
        }
        MouseEventKind::Drag(MouseButton::Left) => {
            let from = pane.write.memory.drag?;
            pane.write.at = place(pane, event);
            pane.write.mark = Some(from);
        }
        MouseEventKind::Up(MouseButton::Left) => {
            pane.write.memory.drag.take()?;
        }
        _ => return None,
    }
    Some(Act::Redraw)
}

/// Selects the word the cursor is in, for a second click in the same place.
pub fn word(pane: &mut Pane) -> Option<Act> {
    let write = &mut pane.write;
    write.settle();
    let end = word_end(&write.text, write.at);
    let start = word_start(&write.text, end);
    // Between two words there is nothing to select.
    (start <= write.at && start < end).then_some(())?;
    (write.mark, write.at) = (Some(start), end);
    Some(Act::Redraw)
}

/// The wheel over the box or the question. `lines` is negative upwards. `None`
/// when all of it is on the screen, so the conversation may scroll instead.
pub fn wheel(pane: &mut Pane, lines: i32) -> Option<Act> {
    if pane.ask.is_some() {
        return ask::scroll(pane, lines).then_some(Act::Redraw);
    }
    let shown = usize::from(pane.write.memory.view.get().area.h);
    if pane.write.rows().len() <= shown {
        return None;
    }
    let step = if lines < 0 { Step::Up } else { Step::Down };
    for _ in 0..lines.unsigned_abs().min(20) {
        pane.write.go(step, false);
    }
    Some(Act::Redraw)
}

fn place(pane: &Pane, event: MouseEvent) -> usize {
    let write = &pane.write;
    let view = write.memory.view.get();
    let rows = write.rows();
    let line = if event.row < view.area.y {
        view.top.saturating_sub(1)
    } else {
        let down = event.row.saturating_sub(view.area.y).min(view.area.h);
        view.top.saturating_add(usize::from(down))
    };
    let last = rows.len().saturating_sub(1);
    let Some(row) = rows.get(line.min(last)) else {
        return 0;
    };
    let column = usize::from(event.column.saturating_sub(view.area.x));
    at_column(&write.text, *row, column)
}
