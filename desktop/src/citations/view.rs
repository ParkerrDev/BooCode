use super::{Citation, Input, Message, Pane, Studio};
use crate::{
    Action,
    controls::{CAPTION, Icon, LABEL, button, named, small},
    find::{Marks, Row},
};
use rune::{Color, Cx, El, Key, ScrollSpec, col, row, text, text_input};

fn summary(source: &str) -> String {
    source
        .chars()
        .take(160)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

impl Studio {
    pub fn with_selection(&self, layout: El, cx: &Cx<Self>) -> El {
        self.citing.actions.set([None; 3]);
        let Some(sel) = &self.citing.selected else {
            return layout;
        };
        if self.panel.is_some()
            || self
                .pane(sel.pane)
                .is_none_or(|p| p.target.thread != Some(sel.thread))
        {
            return layout;
        }
        let timeline = cx.window_layout(&format!("timeline-{}", sel.thread));
        let source = cx.layout(&sel.key);
        let rects = cx.selection_rects();
        let (Some([x, y, w, h]), Some([left, ..])) = (timeline, source) else {
            return layout;
        };
        let Some([_, top, _, height]) = rects
            .iter()
            .copied()
            .find(|[a, b, r, d]| *a < x + w && a + r > x && *b < y + h && b + d > y)
        else {
            return layout;
        };
        let py = if top >= y + 42. {
            top - 42.
        } else {
            (top + height + 4.).min(y + h - 38.)
        };
        let read = self.speech.enabled()
            && sel.start.is_some()
            && matches!(sel.source, omarchycode::QuoteSource::Message { .. });
        let enabled = sel.quote.is_some();
        let width = if read { 385. } else { 240. };
        let compact = w < width;
        let limit = if compact { 184. } else { width };
        let px = left.min(x + w - limit).max(x + 4.);
        self.citing.actions.set([
            enabled.then_some("cite-selection"),
            (enabled && self.space()).then_some("cite-side"),
            read.then_some("read-here"),
        ]);
        layout.child(
            self.selection_bar(enabled, read, compact)
                .absolute(px, py.max(y)),
        )
    }

    fn selection_bar(&self, enabled: bool, read: bool, compact: bool) -> El {
        let c = self.data.colors;
        let mut bar = row()
            .key("selection-actions")
            .role("toolbar")
            .label("Selection actions")
            .h(38.)
            .padding(4.)
            .gap(2.)
            .center_y()
            .fill(c.surface)
            .border(1., c.line)
            .radius(c.soft(10.))
            .shadow(4., 14., Color::BLACK.alpha(0.28))
            .keeps_text_selection();
        let action = |key: &'static str, label: &'static str, icon: Icon, input: Input| {
            let press = Action::Citation(input);
            if compact {
                small(key, label, icon, c, press).h(30.)
            } else {
                named(key, label, icon, c, press).h(30.)
            }
            .focus_ring(1.5, -1., c.signal)
            .focus_ring_always()
        };
        if enabled {
            bar = bar.child(
                action("cite-selection", "Cite", Icon::Quote, Input::Cite(false))
                    .help("Cite selection in composer"),
            );
            if self.space() {
                bar = bar.child(action(
                    "cite-side",
                    "Ask in side chat",
                    Icon::Prompt,
                    Input::Cite(true),
                ));
            }
        } else {
            bar = bar.child(text("Shorten selection").font(LABEL).color(c.muted).px(8.));
        }
        if read {
            bar = bar.child(action(
                "read-here",
                "Read from here",
                Icon::Speaker,
                Input::Read,
            ));
        }
        bar
    }

    pub fn draft_quotes(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let mut list = col()
            .w_full()
            .max_h(110.)
            .scroll(ScrollSpec::default())
            .key(format!("quotes-{n}"))
            .gap(4.);
        for (i, q) in pane
            .quotes
            .iter()
            .take(omarchycode::MAX_CITATIONS)
            .enumerate()
        {
            let key = format!("quote-{n}-{i}");
            let edit = Action::Citation(Input::Edit(n, i));
            let remove = Action::Citation(Input::Remove(n, i));
            let mut line = row().key(key.clone()).w_full().center_y().gap(2.).child(
                self.excerpt(&key, &q.quote, Input::Source(n, None, i))
                    .grow(1.),
            );
            let (label, symbol) = if q.editing {
                ("Done", Icon::Check)
            } else {
                ("Edit comment", Icon::Edit)
            };
            line = line
                .child(
                    small(format!("{key}-edit"), label, symbol, c, edit)
                        .w(30.)
                        .h(30.),
                )
                .child(
                    small(format!("{key}-remove"), "Remove quote", Icon::X, c, remove)
                        .w(30.)
                        .h(30.),
                );
            list = list.child(line);
            if q.editing {
                list = list.child(self.quote_comment(n, i, &q.comment));
            } else if !q.comment.text.trim().is_empty() {
                list = list.child(
                    text(summary(&q.comment.text))
                        .pl(26.)
                        .font(CAPTION)
                        .truncate()
                        .color(c.text),
                );
            }
        }
        list
    }

    fn excerpt(&self, key: &str, q: &Citation, input: Input) -> El {
        let c = self.data.colors;
        let label = summary(&q.text);
        button(
            format!("{key}-source"),
            format!("Show source for {label}"),
            c,
            Action::Citation(input),
        )
        .h(30.)
        .min_w(0.)
        .shrink()
        .fill(c.text.alpha(0.055))
        .gap(6.)
        .help(q.text.clone())
        .child(Icon::Quote.draw(15., c.signal))
        .child(
            text(label)
                .color(c.text)
                .font(LABEL)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
    }

    fn quote_comment(&self, n: u8, index: usize, field: &rune::TextEdit) -> El {
        let c = self.data.colors;
        text_input(field, LABEL)
            .key(format!("quote-comment-{n}-{index}"))
            .w_full()
            .px(9.)
            .py(5.)
            .color(c.text)
            .radius(c.soft(7.))
            .fill(c.background)
            .placeholder("Add a comment…", c.muted)
            .label("Quote comment")
            .max_len(omarchycode::MAX_EXCERPT)
            .wrap_anywhere()
            .on_edit_opt(move |s: &mut Self| {
                s.pane_mut(n)?.quotes.get_mut(index).map(|q| &mut q.comment)
            })
            .on_input_change(move |s: &mut Self, _| s.limit_quote_comment(n, index))
            .on_input_key(move |s: &mut Self, e, tx| {
                match e.key {
                    Key::Enter if e.mods.shift => {
                        if let Some(q) = s.pane_mut(n).and_then(|p| p.quotes.get_mut(index)) {
                            q.comment.insert("\n");
                        }
                        s.limit_quote_comment(n, index);
                    }
                    Key::Enter | Key::Escape => s.citation_input(Input::Edit(n, index), tx),
                    _ => return false,
                }
                true
            })
    }

    fn limit_quote_comment(&mut self, n: u8, index: usize) {
        let Some(q) = self.pane_mut(n).and_then(|p| p.quotes.get_mut(index)) else {
            return;
        };
        let mut units = 0usize;
        let overflow = q
            .comment
            .text
            .char_indices()
            .take(omarchycode::MAX_EXCERPT + 1)
            .find(|(_, ch)| {
                units = units.saturating_add(ch.len_utf16());
                units > omarchycode::MAX_EXCERPT
            });
        if let Some((end, _)) = overflow
            && let Some(prefix) = q.comment.text.get(..end)
        {
            q.comment.amend_text(prefix.to_owned());
            self.note = Some("The comment reached the 8,000 character limit.".into());
        }
    }

    pub fn quoted_bubble(&self, mut line: El, pane: &Pane, m: &Message) -> El {
        let mut body = m.body.as_str();
        let marks = self.find.marks(Row::Saved(m.id), m.version);
        if !m.citations.is_empty()
            && !self.find.open_in(pane.target.thread)
            && let Ok(prefix) = Citation::prefix(&m.citations)
            && let Some(rest) = body.strip_prefix(&prefix)
        {
            body = rest;
            for (i, q) in m
                .citations
                .iter()
                .take(omarchycode::MAX_CITATIONS)
                .enumerate()
            {
                let key = format!("sent-quote-{}-{i}", m.id);
                let action = Input::Source(pane.number, Some(m.id), i);
                line = line.child(
                    row()
                        .w_full()
                        .pl(28.)
                        .justify_end()
                        .child(self.excerpt(&key, q, action).max_w(640.)),
                );
                if !q.comment.trim().is_empty() {
                    line = line.child(self.user_bubble(q.comment.trim(), Marks::default()));
                }
            }
        }
        if body.is_empty() {
            line
        } else {
            line.child(self.user_bubble(body, marks))
        }
    }
}
