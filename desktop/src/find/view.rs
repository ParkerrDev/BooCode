use super::{Input, Row, State, Status, index::Hit};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, button, small},
};
use rune::{Color, El, Key, row, text, text_input};
use rune_kit_core::{MarkdownStyle, markdown::Highlight};
use std::ops::Range;

#[derive(Clone, Copy, Default)]
pub struct Marks<'a> {
    hits: &'a [Hit],
    selected: Option<usize>,
}

impl<'a> Marks<'a> {
    pub fn quote(hit: &'a Hit) -> Self {
        Self {
            hits: std::slice::from_ref(hit),
            selected: Some(0),
        }
    }
    pub fn markdown(&self) -> impl Iterator<Item = (Vec<Range<usize>>, Highlight)> {
        self.hits.iter().enumerate().map(|(n, hit)| {
            let mark = if Some(n) == self.selected {
                Highlight::current().key("current-match")
            } else {
                Highlight::new()
            };
            (hit.ranges.clone(), mark)
        })
    }

    pub fn plain(self, el: El, dark: bool) -> El {
        if self.hits.is_empty() {
            return el;
        }
        let colors = MarkdownStyle::neutral(dark).find_highlight_colors();
        el.text_highlights(self.hits.iter().enumerate().filter_map(|(n, hit)| {
            let current = Some(n) == self.selected;
            let mark = colors.highlight(hit.ranges.first()?.clone(), current);
            Some(if current {
                mark.key("current-match")
            } else {
                mark
            })
        }))
    }
}

impl State {
    pub fn marks(&self, row: Row, version: i64) -> Marks<'_> {
        let hits = &self.results.hits;
        let start = hits.partition_point(|h| h.row < row);
        let end = hits.partition_point(|h| h.row <= row);
        let Some(group) = hits
            .get(start..end)
            .filter(|group| group.first().is_some_and(|h| h.version == version))
        else {
            return Marks::default();
        };
        // Keep highlight geometry bounded for repetitive output while retaining every stop.
        let selected = (start..end)
            .contains(&self.selected)
            .then(|| self.selected.saturating_sub(start));
        let lo = selected
            .unwrap_or_default()
            .saturating_sub(128)
            .min(group.len().saturating_sub(256));
        let hi = group.len().min(lo.saturating_add(256));
        Marks {
            hits: group.get(lo..hi).unwrap_or_default(),
            selected: selected.map(|i| i.saturating_sub(lo)),
        }
    }

    fn label(&self) -> String {
        let count = self.results.hits.len();
        if self.field.text.trim().is_empty() {
            return String::new();
        }
        if self.status == Status::Failed {
            return "Failed".into();
        }
        if self.query != self.field.text.trim()
            || (count == 0 && (self.running.is_some() || self.status == Status::Pending))
        {
            return "Searching…".into();
        }
        let active = self.selected.saturating_add(1).min(count);
        let suffix = if self.results.partial { "+" } else { "" };
        format!("{active}/{count}{suffix}")
    }
}

impl Studio {
    fn query_input(&self) -> El {
        let c = self.data.colors;
        text_input(&self.find.field, LABEL)
            .key("thread-query")
            .single_line()
            .max_len(200)
            .spellcheck(false)
            .label("Find in thread")
            .placeholder("Find in thread", c.muted)
            .color(c.text)
            .min_w(0.)
            .grow(1.)
            .shrink()
            .on_edit(|s: &mut Self| &mut s.find.field)
            .on_input_key(|s: &mut Self, e, tx| {
                let input = match e.key {
                    Key::Escape => Input::Close,
                    Key::Enter => Input::Step(e.mods.shift),
                    _ => return false,
                };
                s.thread_find(input, tx);
                true
            })
    }

    fn find_bar(&self) -> El {
        let c = self.data.colors;
        let label = self.find.label();
        let warn = self.find.status == Status::Failed || label == "0/0";
        let mut count = text(label)
            .font(CAPTION)
            .color(if warn { c.error } else { c.muted })
            .help(if self.find.results.partial {
                "Results limited. Narrow your search."
            } else {
                "Match position"
            });
        if self.find.query != self.find.field.text.trim() {
            count = count
                .key("find-edited")
                .on_mount(|_: &mut Self, tx| tx.request_poll());
        }
        let bar = row()
            .key("thread-find")
            .role("search")
            .label("Find in thread")
            .w_full()
            .max_w(366.)
            .h(38.)
            .pl(12.)
            .pr(4.)
            .gap(4.)
            .center_y()
            .fill(c.surface)
            .border(1., c.line)
            .radius(c.soft(12.))
            .shadow(4., 16., Color::BLACK.alpha(0.3))
            .child(self.query_input())
            .child(count);
        self.find_controls(bar)
    }

    fn find_controls(&self, mut bar: El) -> El {
        let c = self.data.colors;
        let empty = self.find.results.hits.is_empty();
        if self.find.status == Status::Failed {
            bar = bar.child(
                button("find-retry", "Retry", c, Action::Find(Input::Retry))
                    .h(28.)
                    .child(text("Retry").font(CAPTION).color(c.signal)),
            );
        } else {
            for (key, name, icon, back) in [
                ("find-prev", "Previous match", Icon::Up, true),
                ("find-next", "Next match", Icon::Down, false),
            ] {
                bar = bar.child(
                    small(key, name, icon, c, Action::Find(Input::Step(back)))
                        .w(26.)
                        .h(28.)
                        .disabled(empty)
                        .opacity(if empty { 0.45 } else { 1. }),
                );
            }
        }
        bar = bar.child(
            small(
                "find-close",
                "Close find",
                Icon::X,
                c,
                Action::Find(Input::Close),
            )
            .w(28.)
            .h(28.),
        );
        bar
    }

    pub fn thread_find_bar(&self) -> El {
        row()
            .key("thread-find-row")
            .w_full()
            .px(12.)
            .pt(12.)
            .justify_end()
            .child(self.find_bar())
    }
}
