use omarchycode::{Message, Store};
use rune_kit_core::{markdown, search::Fold};
use std::{
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const LIMIT: usize = 8192;
const BYTE_LIMIT: usize = 64 * 1024 * 1024;
const BLOCK: usize = 65_536;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Row {
    Saved(i64),
    Prompt,
    Reply,
}

pub fn formatted(source: &str, plain: bool) -> bool {
    !plain
        && source.len() <= BLOCK
        && source.contains(['*', '#', '`', '[', '_', '~', '>', '-', '|'])
}

#[derive(Debug)]
pub struct Hit {
    pub row: Row,
    pub before: Option<i64>,
    pub version: i64,
    pub ranges: Vec<Range<usize>>,
}

#[derive(Default, Debug)]
pub struct Matches {
    pub hits: Vec<Hit>,
    pub partial: bool,
    pub reply_only: bool,
    pub(super) page: Option<Box<crate::worker::History>>,
}

impl Matches {
    pub fn update_reply(&mut self, next: Self) {
        let tail = self.hits.partition_point(|h| h.row != Row::Reply);
        self.hits.truncate(tail);
        let remaining = LIMIT.saturating_sub(tail);
        self.partial |= next.partial || next.hits.len() > remaining;
        self.hits.extend(next.hits.into_iter().take(remaining));
    }
}

pub struct Scan {
    pub query: String,
    pub thread: i64,
    pub plain: bool,
    pub cancel: Arc<AtomicBool>,
    pub live: Option<(String, String)>,
}

impl Scan {
    pub fn reply(&self) -> Matches {
        let mut matches = Matches {
            reply_only: true,
            ..Matches::default()
        };
        if let Some((_, reply)) = &self.live {
            self.add(&mut matches, (Row::Reply, None, 0), reply, self.plain);
        }
        matches
    }

    pub fn run(&self, store: &Store, landing: bool) -> omarchycode::Result<Matches> {
        let mut matches = Matches::default();
        let mut bytes = 0usize;
        let more = store.visit_desktop_pages(self.thread, |before, page| {
            bytes = page
                .iter()
                .fold(bytes, |total, m| total.saturating_add(m.body.len()));
            self.page(&mut matches, before, page);
            !matches.partial && bytes < BYTE_LIMIT && !self.cancel.load(Ordering::Relaxed)
        })?;
        matches.partial |= more;
        matches.hits.sort_by_key(|hit| hit.row);
        // A single offscreen hit has a known destination. Fetch its full
        // page here so the UI can scroll there without another worker round trip.
        if landing
            && !matches.partial
            && !self.cancel.load(Ordering::Relaxed)
            && let [hit] = matches.hits.as_slice()
            && hit.before.is_some()
            && let Row::Saved(id) = hit.row
            && let Ok(page) = crate::worker::History::read(store, self.thread, hit.before)
            && page
                .messages
                .iter()
                .any(|m| m.id == id && m.version == hit.version)
        {
            matches.page = Some(Box::new(page));
        }
        Ok(matches)
    }

    pub fn page(&self, result: &mut Matches, before: Option<i64>, messages: &[Message]) {
        if before.is_none()
            && let Some((prompt, reply)) = &self.live
        {
            if messages
                .last()
                .is_none_or(|m| m.role != "user" || m.body != *prompt)
            {
                self.add(result, (Row::Prompt, None, 0), prompt, true);
            }
            self.add(result, (Row::Reply, None, 0), reply, self.plain);
        }
        for m in messages.iter().take(128) {
            if result.partial || self.cancel.load(Ordering::Relaxed) {
                break;
            }
            self.add(
                result,
                (Row::Saved(m.id), before, m.version),
                &m.body,
                self.plain || matches!(m.role.as_str(), "user" | "error"),
            );
        }
    }

    fn add(&self, result: &mut Matches, key: (Row, Option<i64>, i64), src: &str, plain: bool) {
        let (row, before, version) = key;
        let mut record = |ranges| {
            if result.hits.len() == LIMIT {
                result.partial = true;
                return false;
            }
            result.hits.push(Hit {
                row,
                before,
                version,
                ranges,
            });
            true
        };
        let fold = Fold::default();
        if formatted(src, plain) {
            for ranges in markdown::find(src, &self.query, markdown::Case::Folded(fold))
                .into_iter()
                .take(BLOCK)
            {
                if !record(ranges) {
                    break;
                }
            }
        } else {
            self.literal(src, record);
        }
    }

    // Overlap adjacent chunks so a query can span the boundary without double counting.
    fn literal(&self, src: &str, mut record: impl FnMut(Vec<Range<usize>>) -> bool) {
        let mut next = 0usize;
        for start in (0..src.len()).step_by(BLOCK) {
            if self.cancel.load(Ordering::Relaxed) {
                return;
            }
            let lo = src.floor_char_boundary(start).max(next);
            let cutoff = src.floor_char_boundary(start.saturating_add(BLOCK));
            let end = src.floor_char_boundary(cutoff.saturating_add(2048));
            let Some(chunk) = src.get(lo..end) else {
                continue;
            };
            for span in Fold::default()
                .find(chunk, &self.query)
                .into_iter()
                .take(BLOCK)
            {
                let at = lo.saturating_add(span.start);
                if at >= cutoff {
                    break;
                }
                next = lo.saturating_add(span.end);
                if !record(std::iter::once(at..next).collect()) {
                    return;
                }
            }
        }
    }
}
