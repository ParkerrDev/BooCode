//! What lights up under the pointer. The place is kept, so a list that moves
//! below a resting pointer lights the row that is there now.
use super::view::View;
use crate::{
    act::Act,
    draw::{Area, Canvas},
    model::Page,
    over, stream,
};

/// Wider places are rows, whose quiet words stay quiet.
const BUTTON: u16 = 24;

/// Whether a click here does something a person would look for.
fn worth(act: &Act) -> bool {
    !matches!(
        act,
        Act::Redraw | Act::Pane(_) | Act::CloseOver | Act::Focus(_)
    )
}

impl View {
    /// The pointer moved without a button. True when that lights something
    /// else, so that resting and passing over nothing draw nothing.
    pub fn moved(&mut self, at: (u16, u16)) -> bool {
        self.mouse.over = Some(at);
        if let Some(sheet) = &mut self.sheet {
            return over::hover(sheet, at.0, at.1);
        }
        let lit = self.canvas.as_ref().and_then(|c| place(c, at));
        let mut changed = std::mem::replace(&mut self.mouse.lit, lit) != lit;
        let pane = self.talk_at(at);
        for (key, cache) in &mut self.caches {
            changed |= cache.hover((pane == Some(*key)).then_some(at));
        }
        changed
    }

    /// The window lost the keys, and the pointer may be anywhere.
    pub fn unlit(&mut self) {
        self.mouse.over = None;
        self.mouse.lit = None;
        for cache in self.caches.values_mut() {
            let _changed = cache.hover(None);
        }
    }

    /// The conversation that is under the pointer, with nothing over it.
    fn talk_at(&self, at: (u16, u16)) -> Option<crate::model::PaneKey> {
        if self.screen.page != Page::Threads || self.side(at).is_some() || self.places.over {
            return None;
        }
        let index = self.pane_at(at).filter(|index| !self.in_box(*index, at))?;
        self.screen.panes.get(index).map(|p| p.key)
    }

    /// Lights what is under the pointer in the frame that was just drawn.
    pub fn light(&mut self, canvas: &mut Canvas) {
        let free = self.sheet.is_none() && !self.mouse.holds();
        let at = self.mouse.over.filter(|_| free);
        self.mouse.lit = at.and_then(|at| place(canvas, at));
        if let Some(area) = self.mouse.lit {
            canvas.light(area, &self.look, area.w <= BUTTON);
        }
    }
}

fn place(canvas: &Canvas, (x, y): (u16, u16)) -> Option<Area> {
    let (_, act) = canvas.zone_at(x, y)?;
    worth(act).then(|| canvas.whole_zone(x, y)).flatten()
}

impl stream::Cache {
    /// Remembers where the pointer is. True when it is on another message.
    pub fn hover(&mut self, at: Option<(u16, u16)>) -> bool {
        let left = self.pointer.is_some() && at.is_none();
        let before = self.pointed;
        self.pointer = at;
        self.follow();
        if left {
            self.pointed = None;
        }
        self.pointed != before
    }
}
