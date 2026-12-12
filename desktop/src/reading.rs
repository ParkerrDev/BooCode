use crate::Studio;
use rune::{El, ScrollSource, Tx};
use serde::{Deserialize, Serialize};
use std::{cell::Cell, collections::VecDeque, rc::Rc};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Reading {
    pub before: Option<i64>,
    pub newer: VecDeque<i64>,
    position: Rc<Cell<Option<f32>>>,
}

impl Reading {
    fn key(&self, id: i64) -> String {
        match self.before {
            Some(cursor) => format!("thread-{id}/before-{cursor}"),
            None => format!("thread-{id}/conversation"),
        }
    }

    pub fn observe(&self, id: i64, stream: El) -> El {
        let position = self.position.clone();
        let restore = position.get();
        let key = self.key(id);
        stream
            .key(key.clone())
            .scroll_anchor()
            .on_mount(move |_: &mut Studio, tx| {
                if let Some(y) = restore {
                    tx.scroll_to_instant(key.clone(), 0., y);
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
    pub fn windows(&self) -> Vec<(i64, Option<i64>)> {
        self.ids()
            .into_iter()
            .map(|id| (id, self.reading.get(&id).and_then(|r| r.before)))
            .collect()
    }

    pub fn read_page(&mut self, id: i64, before: Option<i64>) {
        let reading = self.reading.entry(id).or_default();
        if let Some(next) = before {
            if let Some(current) = reading.before {
                if reading.newer.back() == Some(&next) {
                    reading.newer.pop_back();
                } else if current > next {
                    if reading.newer.len() >= 256 {
                        reading.newer.pop_front();
                    }
                    reading.newer.push_back(current);
                }
            }
        } else {
            reading.newer.clear();
        }
        reading.before = before;
        reading.position = Rc::default();
        self.refresh();
    }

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
        let reading = self.reading.entry(id).or_default();
        *reading = Reading::default();
        tx.scroll_to_bottom_instant(reading.key(id));
    }
}
