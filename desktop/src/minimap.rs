//! Per-pane turn navigation. Only the hovered preview needs to parse message text.
mod controls;
use crate::{
    Studio,
    worker::{Event, History},
};
use num_traits::ToPrimitive;
use omarchycode::TurnPreview;
use rune::{El, IntersectionSpec, Tx, col};
use std::{collections::BTreeSet, rc::Rc};

#[derive(Clone, Default)]
pub struct State {
    size: [f32; 2],
    pub away: bool,
    pub visible: BTreeSet<i64>,
    hover: Option<i64>,
    focus: Option<i64>,
    loading: Option<i64>,
    pending: Option<i64>,
    preview: Option<(i64, Rc<TurnPreview>)>,
}

impl State {
    fn active(&self) -> Option<i64> {
        self.hover.or(self.focus)
    }
    fn current(&self, turns: &[i64]) -> Option<usize> {
        let top = self.visible.first()?;
        let first = turns.partition_point(|t| t < top);
        if turns.get(first).is_some_and(|id| self.visible.contains(id)) {
            Some(first)
        } else {
            first.checked_sub(1)
        }
    }
}

#[derive(Clone, Copy)]
struct Strip {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    marks: usize,
    persistent: bool,
}

fn pixels(n: usize) -> f32 {
    n.to_f32().unwrap_or_default()
}

impl Strip {
    fn new(count: usize, [w, h]: [f32; 2], column: f32) -> Option<Self> {
        if count < 2 || h < 44. || w < 64. {
            return None;
        }
        let gutter = ((w - column) * 0.5).floor().max(18.);
        let left = if gutter < 46. { 0. } else { 32. };
        let width = if left == 0. {
            8.
        } else {
            (gutter - left).min(40.)
        };
        let height = (pixels(count.saturating_sub(1)) * 8.).min((h - 236.).max(64.).min(h - 16.));
        let marks = count.min((height / 5.).floor().to_usize()?.saturating_add(1).max(2));
        Some(Self {
            left,
            top: ((h - height) * 0.5).round(),
            height,
            width,
            marks,
            persistent: gutter >= 48.,
        })
    }
    fn index(self, y: f32, count: usize) -> usize {
        let progress = (y / self.height).clamp(0., 1.);
        (progress * pixels(count.saturating_sub(1)))
            .round()
            .to_usize()
            .unwrap_or_default()
    }
    fn y(self, index: usize, count: usize) -> f32 {
        (pixels(index) / pixels(count.saturating_sub(1)).max(1.) * self.height).round()
    }
}

fn anchors(batch: &History) -> Rc<[i64]> {
    if batch.anchors.is_empty() {
        return batch
            .messages
            .iter()
            .take(128)
            .filter(|m| m.role == "user")
            .map(|m| m.id)
            .collect();
    }
    let mut all = batch.anchors.clone();
    all.extend(
        batch
            .messages
            .iter()
            .take(128)
            .filter(|m| m.role == "user")
            .map(|m| m.id),
    );
    all.sort_unstable();
    all.dedup();
    all.into()
}

impl Studio {
    pub fn observe_message(id: i64, message: i64, row: El) -> El {
        row.on_intersection(IntersectionSpec::new(), move |s: &mut Self, entry, tx| {
            let Some(read) = s.reading.get_mut(&id) else {
                return;
            };
            let visible = &mut read.map.visible;
            let changed = if entry.is_intersecting {
                visible.insert(message)
            } else {
                visible.remove(&message)
            };
            if !changed {
                tx.live_only();
            }
        })
    }

    pub fn with_minimap(&self, pane_number: u8, id: i64, batch: &History, stream: El) -> El {
        let turns = anchors(batch);
        let mut pane = col()
            .key(format!("timeline-{id}"))
            .grow(1.)
            .h(0.)
            .min_h(0.)
            .w_full()
            .on_layout_tx(move |s: &mut Self, [_, _, w, h], tx| {
                let map = &mut s.reading.entry(id).or_default().map;
                let [prev_w, prev_h] = map.size;
                if (prev_w - w).abs() < 0.01 && (prev_h - h).abs() < 0.01 {
                    tx.live_only();
                } else {
                    map.size = [w, h];
                }
            })
            .child(self.fade_foot(id, stream));
        if let Some(read) = self.reading.get(&id) {
            let [w, h] = read.map.size;
            if (read.map.away || batch.before.is_some()) && w > 192. && h > 90. {
                pane = pane.child(self.scroll_end(id, w, h - self.dock_height(pane_number)));
            }
            if let Some(strip) = Strip::new(turns.len(), read.map.size, self.column_width()) {
                pane = pane.child(self.minimap(id, batch, &turns, strip));
            }
        }
        pane
    }

    /// A glass window has no canvas color to fade into, so its messages fade
    /// themselves over the strip below the composer.
    fn fade_foot(&self, id: i64, stream: El) -> El {
        let height = self.reading.get(&id).map_or(0., |r| r.map.size[1]);
        if self.data.colors.window == crate::theme::Window::Glass && height > 90. {
            stream.mask_fade_y(0., 26. / height)
        } else {
            stream
        }
    }

    fn select_turn(&mut self, id: i64, target: i64, tx: &mut Tx) {
        let Some(history) = self.data.histories.get(&id) else {
            return;
        };
        let Some(read) = self.reading.get_mut(&id) else {
            return;
        };
        read.map.pending = None;
        if history.messages.iter().any(|m| m.id == target) {
            tx.scroll_key_to(format!("message-{target}"), 24.);
        } else if history.anchors.binary_search(&target).is_ok() {
            read.map.pending = Some(target);
            self.request_preview(id);
        }
    }

    fn request_preview(&mut self, id: i64) {
        let Some(read) = self.reading.get_mut(&id) else {
            return;
        };
        let nav = &mut read.map;
        let Some(anchor) = nav.pending.or(nav.active()) else {
            return;
        };
        if let Some((_, p)) = nav.preview.as_ref().filter(|(key, _)| *key == anchor) {
            let before = p.before;
            if nav.pending.take().is_some() {
                self.read_page(id, before);
                self.reading
                    .entry(id)
                    .or_default()
                    .landing
                    .set(Some(anchor));
            }
            return;
        }
        if nav.loading.is_some()
            || !self.data.histories.get(&id).is_some_and(|h| {
                h.anchors.binary_search(&anchor).is_ok()
                    && !h.messages.iter().any(|m| m.id == anchor)
            })
        {
            return;
        }
        if let Some(worker) = &self.worker
            && worker
                .task(move |store| Event::Preview(id, anchor, store.turn_preview(id, anchor).ok()))
                .is_ok()
        {
            nav.loading = Some(anchor);
        } else if nav.pending.take().is_some() {
            self.note = Some("Could not load this turn".into());
        }
    }

    pub fn accept_preview(&mut self, id: i64, anchor: i64, preview: Option<TurnPreview>) {
        let Some(read) = self.reading.get_mut(&id) else {
            return;
        };
        let nav = &mut read.map;
        if nav.loading != Some(anchor) {
            return;
        }
        nav.loading = None;
        if let Some(p) = preview {
            nav.preview = Some((anchor, Rc::new(p)));
        } else if nav.pending.or(nav.active()) == Some(anchor) {
            if nav.pending.take().is_some() {
                self.note = Some("Turn unavailable. Refresh this thread.".into());
            }
            return;
        }
        self.request_preview(id);
    }
}
