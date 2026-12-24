//! Refining a part of a prompt where it stands: select it, press Refine, and
//! only those words change. One undo brings them back.
use super::{Input, act};
use crate::{
    Studio,
    controls::{CAPTION, Icon, LABEL, button, small, spinning},
};
use omarchycode::{refine::Ask, switches::Switch};
use rune::{Cx, El, Transition, Tx, row, text};
use std::{
    cell::Cell,
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const HEIGHT: f32 = 32.;

/// A part being refined, or one that just was.
struct Part {
    pane: u8,
    range: Range<usize>,
    /// What is there now, by which it is found again.
    here: String,
    /// What was there before, once it was replaced.
    before: Option<String>,
    busy: Option<Arc<AtomicBool>>,
    error: Option<String>,
}

#[derive(Default)]
pub struct State {
    part: Option<Part>,
    /// Where the selection was last drawn.
    spot: Cell<Option<[f32; 2]>>,
}

impl State {
    pub fn busy(&self) -> bool {
        self.part.as_ref().is_some_and(|p| p.busy.is_some())
    }

    pub fn stop(&mut self) {
        if let Some(stop) = self.part.take().and_then(|p| p.busy) {
            stop.store(true, Ordering::Release);
        }
    }

    pub fn sample(pane: u8, range: Range<usize>, here: &str) -> Self {
        Self {
            part: Some(Part {
                pane,
                range,
                here: here.into(),
                before: Some(here.into()),
                busy: None,
                error: None,
            }),
            ..Self::default()
        }
    }
}

/// The selection without the space around it, once it is worth refining.
fn chosen(edit: &rune::TextEdit) -> Option<Range<usize>> {
    let (start, end) = edit.range();
    let all = edit.text.get(start..end)?;
    let inner = all.trim();
    inner.split_whitespace().nth(1)?;
    let skipped = all.len().checked_sub(all.trim_start().len())?;
    let start = start.checked_add(skipped)?;
    Some(start..start.checked_add(inner.len())?)
}

impl Studio {
    /// Whether a part of the prompt in use is selected.
    pub fn part_chosen(&self) -> bool {
        chosen(&self.active.draft).is_some()
    }

    /// Refines the selected part. False when nothing is selected.
    pub(super) fn refine_part(&mut self, tx: &mut Tx) -> bool {
        if self.refine.inline.busy() {
            return true;
        }
        let Some(range) = chosen(&self.active.draft) else {
            return false;
        };
        let draft = &self.active.draft;
        let Some(here) = draft.text.get(range.clone()).map(str::to_owned) else {
            return false;
        };
        let stop = Arc::new(AtomicBool::new(false));
        let aware = self.data.switch(Switch::RefineThread) != 0;
        let mut ask = Ask {
            prompt: crate::references::markdown_in(draft, range.clone()),
            whole: Some(crate::references::markdown(draft)),
            thread: self.active.target.thread.filter(|_| aware),
            with: self.refiner(),
            ..Ask::default()
        };
        self.refine.inline.part = Some(Part {
            pane: self.active.number,
            range,
            here,
            before: None,
            busy: Some(Arc::clone(&stop)),
            error: None,
        });
        self.focus_editor(tx);
        let mine = Arc::clone(&stop);
        self.ask_still(
            move |store| {
                if let Some(model) = store.refine_model()? {
                    ask.with = model;
                }
                Ok(store.refine(&ask, &stop))
            },
            move |s, answer, tx| {
                let part = s.refine.inline.part.as_mut();
                let Some(part) = part.filter(|p| {
                    let busy = p.busy.as_ref();
                    busy.is_some_and(|b| Arc::ptr_eq(b, &mine))
                }) else {
                    return;
                };
                part.busy = None;
                match answer.and_then(|text| text) {
                    Ok(text) => s.put_part(&text, tx),
                    Err(error) => part.error = Some(error.to_string()),
                }
                tx.animated();
            },
        );
        true
    }

    /// Puts other words where the part stands. What was there is remembered.
    fn put_part(&mut self, words: &str, tx: &mut Tx) {
        let Some((number, here, range)) = self
            .refine
            .inline
            .part
            .as_ref()
            .map(|p| (p.pane, p.here.clone(), p.range.clone()))
        else {
            return;
        };
        let workspace = self.data.workspace;
        self.follow_typing();
        let Some(pane) = self.pane_mut(number) else {
            return;
        };
        let draft = &mut pane.draft;
        let same = draft.text.get(range.clone()) == Some(here.as_str());
        // Typing elsewhere in the prompt may have moved it.
        let start = if same {
            Some(range.start)
        } else {
            draft.text.find(&here)
        };
        let Some(start) = start else {
            self.refine.inline.part = None;
            self.note = Some("The text changed, so it stays as it is.".into());
            return;
        };
        draft.set_selection(start, start.saturating_add(here.len()));
        crate::references::insert(draft, words.trim(), workspace);
        let end = draft.range().1;
        draft.set_selection(start, end);
        let now = draft.text.get(start..end).unwrap_or_default().to_owned();
        if let Some(part) = &mut self.refine.inline.part {
            part.range = start..end;
            part.here = now;
            part.before = Some(here);
            part.error = None;
        }
        self.draft_changed(tx);
        self.focus_pane(number, tx);
    }

    /// Back to the words from before.
    pub(super) fn undo_part(&mut self, tx: &mut Tx) {
        let before = self
            .refine
            .inline
            .part
            .as_ref()
            .and_then(|p| p.before.clone());
        if let Some(before) = before {
            self.put_part(&before, tx);
            self.refine.inline.part = None;
        }
    }

    /// The part on show: the one at work, or the one still selected.
    fn part_shown(&self) -> Option<&Part> {
        let part = self.refine.inline.part.as_ref()?;
        let pane = self.pane(part.pane)?;
        let still = chosen(&pane.draft).as_ref() == Some(&part.range)
            && pane.draft.text.get(part.range.clone()) == Some(part.here.as_str());
        (part.pane == self.active.number && (still || part.busy.is_some())).then_some(part)
    }

    /// The small bar over a selection in the prompt.
    pub fn with_part(&self, layout: El, cx: &Cx<Self>) -> El {
        if self.panel.is_some() || self.extend.hides("refine") {
            return layout;
        }
        let key = self.active.prompt();
        let first = cx.field_selection_rects(&key).first().copied();
        let spot = &self.refine.inline.spot;
        if let Some([x, y, ..]) = first {
            spot.set(Some([x, y]));
        }
        let part = self.part_shown();
        let asked = part.is_some() || (first.is_some() && self.part_chosen());
        let (Some([x, y]), Some([left, top, width, tall])) = (spot.get(), cx.window_layout(&key))
        else {
            return layout;
        };
        if !asked {
            return layout;
        }
        let bar = self.part_bar(part);
        let x = x.min(left + width - 190.).max(left);
        let y = y.clamp(top.max(0.), top + tall.max(0.)) - HEIGHT - 6.;
        layout.child(self.paced(bar.absolute(x, y.max(4.)), Transition::opacity()))
    }

    fn part_bar(&self, part: Option<&Part>) -> El {
        let c = self.data.colors;
        let named = |key: &str, label: &'static str, icon: Icon, input| {
            button(key, label, c, act(input))
                .h(24.)
                .px(7.)
                .gap(5.)
                .child(icon.draw(14., c.muted))
                .child(text(label).font(LABEL).color(c.text))
        };
        let end = |label, input| small("refine-part-stop", label, Icon::X, c, act(input)).w(24.);
        let bar = c
            .popover(row().key("refine-part"))
            .role("toolbar")
            .label("Refine selection")
            .h(HEIGHT)
            .padding(4.)
            .gap(2.)
            .center_y()
            .keeps_text_selection();
        match part {
            Some(p) if p.busy.is_some() => bar
                .child(row().px(5.).child(spinning(13., c.muted)))
                .child(text("Refining").font(LABEL).color(c.muted))
                .child(end("Stop", Input::StopPart)),
            Some(p) if p.error.is_some() => bar
                .child(
                    text(p.error.clone().unwrap_or_default())
                        .font(CAPTION)
                        .color(c.error)
                        .px(6.)
                        .max_w(320.)
                        .truncate(),
                )
                .child(named(
                    "refine-part",
                    "Try again",
                    Icon::Refresh,
                    Input::Open,
                )),
            Some(p) if p.before.is_some() => bar
                .child(named(
                    "refine-part-undo",
                    "Undo",
                    Icon::UndoEdit,
                    Input::UndoPart,
                ))
                .child(named("refine-part-again", "Again", Icon::Wand, Input::Open)),
            _ => bar.child(named("refine-part-go", "Refine", Icon::Wand, Input::Open)),
        }
    }
}

#[cfg(test)]
mod tests;
