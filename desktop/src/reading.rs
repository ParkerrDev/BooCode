use crate::Studio;
use rune::{El, ScrollSource, Tx};
use serde::{Deserialize, Serialize};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Serialize, Deserialize)]
pub struct Reading {
    count: usize,
    position: Rc<Cell<Option<f32>>>,
}

impl Default for Reading {
    fn default() -> Self {
        Self {
            count: 128,
            position: Rc::default(),
        }
    }
}

impl Reading {
    pub fn count(&self) -> usize {
        self.count.clamp(128, 4096)
    }
    pub fn earlier(&mut self) {
        self.count = self.count.saturating_add(128).min(4096);
    }
    pub fn key(id: i64) -> String {
        format!("thread-{id}/conversation")
    }

    pub fn observe(&self, id: i64, stream: El) -> El {
        let position = self.position.clone();
        let restore = position.get();
        stream
            .key(Self::key(id))
            .scroll_anchor()
            .on_mount(move |_: &mut Studio, tx| {
                if let Some(y) = restore {
                    tx.scroll_to_instant(Self::key(id), 0., y);
                }
            })
            .on_scroll_offset(move |at| {
                if matches!(
                    at.source,
                    ScrollSource::Direct | ScrollSource::Momentum | ScrollSource::EdgeReturn
                ) {
                    let [_, y] = at.offset;
                    let [_, max] = at.max;
                    position.set((y + 1. < max).then_some(y.max(0.)));
                }
            })
    }
}

impl Studio {
    pub fn track_threads(&mut self) {
        let ids = self.ids();
        if self.reading.len() > 256 {
            self.reading.retain(|id, _| ids.contains(id));
        }
        for id in ids.into_iter().take(crate::layout::SLOTS.len()) {
            self.reading.entry(id).or_default();
        }
    }

    pub fn follow(&mut self, id: i64, tx: &mut Tx) {
        self.reading.entry(id).or_default().position.set(None);
        tx.scroll_to_bottom_instant(Reading::key(id));
    }
}
