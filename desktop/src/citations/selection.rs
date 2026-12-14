use super::{Citation, Message, Pane, Studio};
use crate::find::formatted;
use omarchycode::{MAX_EXCERPT, QuoteSource};
use rune::{El, TextSelection};
use rune_kit_core::markdown::{self, Rendered};
use std::ops::Range;

pub(super) struct Selected {
    pub pane: u8,
    pub thread: i64,
    pub source: QuoteSource,
    pub key: String,
    pub start: Option<usize>,
    pub quote: Option<Citation>,
}

// A rendered paragraph can span several source segments, including emphasis
// and inline code. Preserve the first and last boundaries across blocks.
fn markdown_span(body: &str, selection: &TextSelection) -> Option<Range<usize>> {
    let document = Rendered::new(body);
    let blocks: Vec<_> = document.texts().take(65536).collect();
    let mut span = None::<Range<usize>>;
    let mut next = 0;
    for part in selection
        .texts()
        .iter()
        .filter(|t| t.is_selected())
        .take(MAX_EXCERPT)
    {
        let visible = |line: &str| {
            let range = part.range();
            if line.len() == part.len() && line.get(range.clone()) == Some(part.text()) {
                return Some(range);
            }
            let start = line.find(part.text())?;
            let end = start.checked_add(part.text().len())?;
            (line.rfind(part.text()) == Some(start)).then_some(start..end)
        };
        let fits = |line: &&str| visible(line).is_some();
        let block = part
            .path()
            .split('/')
            .rev()
            .take(24)
            .find_map(|s| s.strip_prefix('b')?.parse::<usize>().ok())
            .filter(|&n| n >= next && blocks.get(n).is_some_and(fits))
            .or_else(|| {
                let mut matches = blocks
                    .iter()
                    .enumerate()
                    .skip(next)
                    .filter(|(_, line)| fits(line));
                let (at, _) = matches.next()?;
                matches.next().is_none().then_some(at)
            })?;
        let ranges = document.source_ranges(body, block, visible(blocks.get(block)?)?);
        let end = ranges.last()?.end;
        match &mut span {
            Some(s) => s.end = end,
            None => span = Some(ranges.first()?.start..end),
        }
        next = block.saturating_add(1);
    }
    span
}

fn capture(selection: &TextSelection, body: &str, plain: bool) -> Option<Range<usize>> {
    if selection.truncated() || selection.texts().len() > MAX_EXCERPT {
        return None;
    }
    if formatted(body, plain) {
        markdown_span(body, selection)
    } else {
        let span = selection.texts().first()?.range();
        (body.get(span.clone())? == selection.text()).then_some(span)
    }
}

pub(super) fn locate(q: &Citation, m: &Message, plain: bool) -> Option<Vec<Range<usize>>> {
    if q.unchanged(m) {
        return Some(std::iter::once(q.span.clone()).collect());
    }
    if formatted(&m.body, plain) {
        let mut hits = markdown::find(&m.body, &q.text, markdown::Case::Sensitive).into_iter();
        let first = hits.next()?;
        return hits.next().is_none().then_some(first);
    }
    let start = m.body.find(&q.text)?;
    let end = start.checked_add(q.text.len())?;
    (m.body.rfind(&q.text) == Some(start)).then(|| std::iter::once(start..end).collect())
}

impl Studio {
    pub fn selectable_reply(body: El, pane: &Pane, message: &Message) -> El {
        let Some(thread) = pane.target.thread.filter(|_| message.role == "assistant") else {
            return body;
        };
        let source = QuoteSource::Message {
            message: message.id,
            version: message.version,
        };
        Self::selectable_source(
            body,
            pane.number,
            thread,
            source,
            format!("response-{}", message.id),
        )
    }

    pub fn selectable_stream(body: El, pane: &Pane, thread: i64, job: &crate::Job) -> El {
        let key = format!("live-reply-{thread}");
        let Some(turn) = job.live.turn.clone() else {
            return body.key(key);
        };
        Self::selectable_source(body, pane.number, thread, QuoteSource::Stream { turn }, key)
    }

    pub(super) fn source_text(&self, thread: i64, source: &QuoteSource) -> Option<&str> {
        match source {
            QuoteSource::Message { message, version } => self
                .data
                .histories
                .get(&thread)?
                .messages
                .iter()
                .find(|m| m.id == *message && m.version == *version && m.role == "assistant")
                .map(|m| m.body.as_str()),
            QuoteSource::Stream { turn } => self
                .jobs
                .get(&thread)
                .filter(|j| j.live.turn.as_ref() == Some(turn))
                .map(|j| j.live.reply.as_str()),
        }
    }

    fn selectable_source(body: El, n: u8, thread: i64, source: QuoteSource, key: String) -> El {
        body.key(key.clone())
            .selection_group(true)
            .on_selection_change(move |s: &mut Self, change, tx| {
                if s.citing
                    .selected
                    .as_ref()
                    .is_some_and(|sel| sel.source == source)
                {
                    s.citing.selected = None;
                } else if change.dragging() {
                    tx.live_only();
                }
                if change.dragging() || s.panel.is_some() {
                    return;
                }
                let Some(selected) = change.selection().filter(|v| !v.text().trim().is_empty())
                else {
                    return;
                };
                let Some(text) = s.source_text(thread, &source) else {
                    return;
                };
                let range = capture(selected, text, s.display.chat.plain);
                let start = range.as_ref().map(|r| r.start);
                let quote = range
                    .filter(|_| selected.text().len() <= MAX_EXCERPT * 4)
                    .and_then(|span| {
                        let q = Citation {
                            thread,
                            source: source.clone(),
                            prefix_hash: if matches!(source, QuoteSource::Stream { .. }) {
                                Citation::stream_prefix(text, span.end)
                            } else {
                                None
                            },
                            span,
                            text: selected.text().into(),
                            comment: String::new(),
                        };
                        q.validate().ok().map(|()| q)
                    });
                s.citing.selected = Some(Selected {
                    source: source.clone(),
                    key: key.clone(),
                    start,
                    pane: n,
                    thread,
                    quote,
                });
            })
    }
}
