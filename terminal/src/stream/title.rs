//! The line above a conversation: its title, and where it works.
use super::{View, clean};
use crate::{
    draw::{Area, Canvas, Ink, Look, columns},
    model::Card,
};

/// Draws the project, the computer and the branch at the right, as many as
/// leave room for the title, and returns that room.
fn place(canvas: &mut Canvas, line: Area, card: &Card, look: &Look) -> Area {
    let muted = Ink::new(look.muted);
    let optional = |words: &Option<String>| (clean::line(words.as_deref().unwrap_or("")), muted);
    let tone = Ink::new(look.hue(&card.project));
    let mut parts = vec![
        optional(&card.branch),
        optional(&card.computer),
        (clean::line(&card.project), tone),
    ];
    parts.retain(|(words, _)| !words.is_empty());
    let wide = |parts: &[(String, Ink)]| {
        let widths = parts.iter().map(|(w, _)| columns(w).saturating_add(3));
        widths.fold(0_u16, u16::saturating_add)
    };
    let title = columns(&clean::line(&card.title));
    while parts.len() > 1 && wide(&parts).saturating_add(title) > line.w {
        // The branch goes first, the project last.
        parts.remove(0);
    }
    let mut left = line;
    for (n, (words, ink)) in parts.iter().enumerate() {
        if n > 0 {
            let x = canvas.put_right(left, " · ", Ink::new(look.faint));
            left.w = x.saturating_sub(left.x);
        }
        let x = canvas.put_right(left, words, *ink);
        left.w = x.saturating_sub(left.x);
    }
    left.w = left.w.saturating_sub(if parts.is_empty() { 0 } else { 2 });
    left
}

pub fn draw(canvas: &mut Canvas, line: Area, view: &View<'_>) {
    let card = &view.pane.card;
    let left = place(canvas, line, card, view.look);
    let title = clean::line(&card.title);
    canvas.put(left, &title, Ink::new(view.look.text).bold());
}
