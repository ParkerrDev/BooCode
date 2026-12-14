//! The model page for Slopalytics and Hugging Face: search, rank by any
//! column, open one model's numbers in a popup and compare two. Every number
//! says where it came from and when; a number the source leaves out reads
//! "not reported". Numbers are muted gray; green marks the winner of a
//! comparison and red is kept for errors.
use super::{
    chart::{brand, graph},
    sources::{Shelf, Step, ranked},
};
use crate::{
    Action, Panel, Studio,
    controls::{CAPTION, CODE, Icon, LABEL, button, scroll, small},
    picker::Input,
};
use num_traits::ToPrimitive;
use omarchycode::{
    ModelSource, SourceEntry, SourceListing, SourceMetric, SourceReading, source_number,
};
use rune::{Align, Color, El, Side, col, row, text};

/// Rows shown at once; the filter narrows the rest.
const ROWS: usize = 60;
/// The color of a comparison's winning number, and nothing else.
pub(super) const WIN: u32 = 0x004f_c27a;

fn act(step: Step) -> Action {
    Action::Pick(Input::Sources(step))
}

/// A number with its unit, or the plain words when the source gives none.
pub(super) fn shown(metric: &SourceMetric, reading: Option<&SourceReading>) -> String {
    reading.map_or_else(
        || "not reported".into(),
        |r| format!("{} {}", source_number(r.value), metric.unit),
    )
}

/// The source and the date its numbers describe. A source that dates nothing
/// is named with the day P3 Code read it instead.
fn stamp(listing: &SourceListing, full: bool) -> String {
    let read = listing
        .retrieved
        .split_once('T')
        .map_or(listing.retrieved.as_str(), |(d, _)| d);
    match (listing.published.is_empty(), full) {
        (true, _) => format!("{} · read {read}", listing.source.name()),
        (false, false) => format!("{} · data {}", listing.source.name(), listing.date()),
        (false, true) => format!(
            "{} · data {} · read {read}",
            listing.source.name(),
            listing.date()
        ),
    }
}

/// A number alone, or the plain words when the source gives none.
fn figure(reading: Option<&SourceReading>) -> String {
    reading.map_or_else(|| "not reported".into(), |r| source_number(r.value))
}

/// Where one number came from: its column's origin and its own note.
pub(super) fn provenance(metric: &SourceMetric, reading: Option<&SourceReading>) -> String {
    match reading.filter(|r| !r.note.is_empty()) {
        Some(r) => format!("{} · {}", metric.origin, r.note),
        None => metric.origin.clone(),
    }
}

/// The maker's brand color where the scores already use one, else gray.
/// One maker's teal becomes light gray, as on Slopalytics, because green means a win.
fn tone(entry: &SourceEntry, c: crate::theme::Colors) -> Color {
    let known = match entry.maker.as_str() {
        "Anthropic" => "Claude",
        "OpenAI" | "openai" => return c.text.alpha(0.72),
        "Google" | "google" => "Gemini",
        "xAI" => "Grok",
        "Alibaba" | "Qwen" => "Qwen",
        _ => return c.muted,
    };
    brand(known)
}

/// Which of two readings wins, if both exist and differ: `Some(true)` when
/// the first does.
pub(super) fn winner(metric: &SourceMetric, a: Option<f64>, b: Option<f64>) -> Option<bool> {
    let (a, b) = (a?, b?);
    let order = a.total_cmp(&b);
    if order.is_eq() {
        return None;
    }
    Some(order.is_gt() == metric.higher)
}

impl Studio {
    pub(super) fn source_switch(&self) -> El {
        let c = self.data.colors;
        let current = self.selector.sources.current;
        let mut switch = row().gap(2.).padding(2.).radius(9.).fill(c.rail);
        for source in ModelSource::ALL {
            let on = source == current;
            switch = switch.child(
                button(
                    format!("source-{source:?}"),
                    source.name(),
                    c,
                    act(Step::Source(source)),
                )
                .h(28.)
                .px(10.)
                .fill(if on { c.tint } else { Color::TRANSPARENT })
                .help(format!("Read model numbers from {}", source.name()))
                .child(
                    text(source.name())
                        .font(LABEL)
                        .color(if on { c.text } else { c.muted }),
                ),
            );
        }
        row().child(switch)
    }

    pub(super) fn browse_source(&self, source: ModelSource) -> El {
        let held = self.selector.sources.shelf(source);
        let content = col()
            .grow(1.)
            .min_h(0.)
            .gap(8.)
            .child(self.browse_tools(source, held));
        match held.and_then(|s| s.listing.as_ref()) {
            Some(listing) => content
                .child(self.column_bar(listing))
                .child(self.browse_results(listing)),
            None => content.child(self.source_state(source, held)),
        }
    }

    fn browse_tools(&self, source: ModelSource, held: Option<&Shelf>) -> El {
        let c = self.data.colors;
        let loading = held.is_some_and(|s| s.loading);
        row()
            .center_y()
            .gap(6.)
            .child(
                self.field(&format!("Filter {} models", source.name()), false)
                    .grow(1.)
                    .shrink()
                    .min_w(0.),
            )
            .child(
                small(
                    "source-reload",
                    "Read again",
                    Icon::Refresh,
                    c,
                    act(Step::Reload),
                )
                .disabled(loading),
            )
            .child(
                small(
                    "source-copy",
                    "Copy results",
                    Icon::Copy,
                    c,
                    act(Step::Copy),
                )
                .disabled(held.and_then(|s| s.listing.as_ref()).is_none()),
            )
            .child(small(
                "source-website",
                match source {
                    ModelSource::Analysis => "Open Artificial Analysis in browser",
                    ModelSource::Slopalytics => "Open Slopalytics in browser",
                    ModelSource::HuggingFace => "Open Hugging Face in browser",
                },
                Icon::Expand,
                c,
                act(Step::Visit(source.website().into())),
            ))
    }

    fn source_state(&self, source: ModelSource, held: Option<&Shelf>) -> El {
        let c = self.data.colors;
        let state = col().gap(8.).padding(6.);
        if let Some(error) = held.and_then(|s| s.error.as_ref()) {
            return state
                .child(
                    text(format!("Could not read {}. {error}", source.name()))
                        .font(LABEL)
                        .color(c.error)
                        .wrap_anywhere(),
                )
                .child(
                    row().child(
                        button("source-retry", "Try again", c, act(Step::Reload))
                            .h(28.)
                            .fill(c.tint)
                            .child(text("Try again").font(CAPTION).color(c.text)),
                    ),
                );
        }
        let words = if held.is_some_and(|s| s.loading) {
            format!("Reading {}…", source.name())
        } else {
            format!("{} has not been read yet.", source.name())
        };
        state.child(text(words).font(LABEL).color(c.muted))
    }

    fn column_bar(&self, listing: &SourceListing) -> El {
        let c = self.data.colors;
        let mut bar = row().gap(3.).flex_wrap();
        for (index, metric) in listing.metrics.iter().enumerate().take(16) {
            let on = index == self.selector.sources.metric;
            bar = bar.child(
                button(
                    format!("column-{index}"),
                    metric.label.clone(),
                    c,
                    act(Step::Column(index)),
                )
                .h(28.)
                .px(7.)
                .help(format!(
                    "{} · {}\n{}",
                    metric.label, metric.unit, metric.origin
                ))
                .fill(if on { c.tint } else { c.rail })
                .child(text(metric.label.clone()).font(LABEL).color(if on {
                    c.text
                } else {
                    c.muted
                })),
            );
        }
        bar
    }

    fn browse_results(&self, listing: &SourceListing) -> El {
        let c = self.data.colors;
        let sources = &self.selector.sources;
        let metric = sources.metric;
        let rows = ranked(listing, metric, &self.field.text);
        let max = rows
            .iter()
            .take(ROWS)
            .filter_map(|e| e.reading(metric))
            .fold(0., |m: f64, r| m.max(r.value));
        let mut list = scroll("source-results")
            .gap(2.)
            .child(self.source_legend(listing));
        if let Some(warning) = &listing.warning {
            list = list.child(
                text(warning.clone())
                    .font(CAPTION)
                    .color(c.error)
                    .wrap_anywhere(),
            );
        }
        for limit in listing.limits.iter().take(6) {
            list = list.child(
                text(limit.clone())
                    .font(CAPTION)
                    .color(c.muted)
                    .wrap()
                    .px(6.),
            );
        }
        if let Some(pin) = &sources.pin {
            list = list.child(self.source_hint(pin));
        }
        if rows.is_empty() {
            list = list.child(text("No models matched.").font(LABEL).color(c.text).px(6.));
        }
        let mut place = 0_usize;
        for (index, entry) in rows.iter().take(ROWS).enumerate() {
            let rank = entry.reading(metric).map(|_| {
                place = place.saturating_add(1);
                place
            });
            list = list.child(self.listing_row((index, rank), entry, listing, max));
        }
        list
    }

    fn source_legend(&self, listing: &SourceListing) -> El {
        let c = self.data.colors;
        let metric = listing.metrics.get(self.selector.sources.metric);
        let title = metric.map_or_else(String::new, |m| {
            let order = if m.higher {
                "highest first"
            } else {
                "lowest first"
            };
            format!("{}, {order} · {}", m.label, m.unit)
        });
        let published = if listing.published.is_empty() {
            "not dated by the source".to_owned()
        } else {
            listing.published.clone()
        };
        let source = format!(
            "Data {published}\nRead {}\n{}",
            listing.retrieved,
            listing.origin.join("\n")
        );
        let caption = |v: String| {
            text(v)
                .font(CAPTION)
                .color(c.muted)
                .min_w(0.)
                .shrink()
                .truncate()
        };
        row()
            .center_y()
            .gap(6.)
            .px(6.)
            .h(28.)
            .child(caption(title).grow(1.))
            .child(
                caption(stamp(listing, false))
                    .key("source-date")
                    .help(source),
            )
    }

    fn source_hint(&self, pin: &str) -> El {
        let c = self.data.colors;
        row()
            .center_y()
            .gap(8.)
            .px(6.)
            .child(
                text(format!("Compare {pin} with…"))
                    .font(LABEL)
                    .color(c.text)
                    .grow(1.)
                    .shrink()
                    .truncate(),
            )
            .child(small(
                "source-clear",
                "Clear comparison",
                Icon::X,
                c,
                act(Step::Compare),
            ))
    }

    /// The ranked value and the tooltip that names its source and date.
    fn row_words(listing: &SourceListing, entry: &SourceEntry, column: usize) -> (String, String) {
        let reading = entry.reading(column);
        let value = reading.map_or_else(|| "not reported".into(), |r| source_number(r.value));
        let about = listing.metrics.get(column).map_or_else(String::new, |m| {
            format!(
                "{}: {} · {}",
                m.label,
                shown(m, reading),
                provenance(m, reading)
            )
        });
        (value, format!("{}\n{about}", entry.name))
    }

    /// One row: `place` is its position in the list and its rank, when ranked.
    fn listing_row(
        &self,
        place: (usize, Option<usize>),
        entry: &SourceEntry,
        listing: &SourceListing,
        max: f64,
    ) -> El {
        let c = self.data.colors;
        let (index, rank) = place;
        let column = self.selector.sources.metric;
        let reading = entry.reading(column);
        let (value, about) = Self::row_words(listing, entry, column);
        let open = self.selector.sources.open.as_ref() == Some(&entry.name);
        let item = button(
            format!("source-row-{index}"),
            format!("{} · {value}", entry.name),
            c,
            act(Step::Entry(entry.name.clone())),
        )
        .w_full()
        .min_w(0.)
        .h(33.)
        .gap(7.)
        .px(6.)
        .help(about)
        .child(
            text(rank.map_or_else(String::new, |r| r.to_string()))
                .font(CODE)
                .w(26.)
                .color(c.muted),
        )
        .child(
            text(entry.name.clone())
                .font(LABEL)
                .color(c.text)
                .w(290.)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
        .child(
            text(entry.maker.clone())
                .font(CAPTION)
                .color(c.muted)
                .w(104.)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
        .child(
            graph(
                reading.and_then(|r| r.value.to_f32()),
                max.to_f32().unwrap_or(0.),
                tone(entry, c),
                8.,
            )
            .min_w(24.)
            .grow(1.),
        )
        .child(text(value).font(CODE).color(c.muted).min_w(58.))
        .child(Icon::Chevron.draw(13., c.muted));
        if open { item.fill(c.tint) } else { item }
    }

    /// One model's numbers, in a popup over the list, beside the pinned one.
    pub(crate) fn source_popup(&self) -> Option<El> {
        let sources = &self.selector.sources;
        if self.panel != Some(Panel::Models) || sources.current == ModelSource::Analysis {
            return None;
        }
        let name = sources.open.as_ref()?;
        let listing = sources.listing()?;
        let index = ranked(listing, sources.metric, &self.field.text)
            .iter()
            .take(ROWS)
            .position(|e| &e.name == name)?;
        let entry = sources.find(name)?;
        let pin = sources
            .pin
            .as_ref()
            .filter(|p| *p != name)
            .and_then(|p| sources.find(p));
        let c = self.data.colors;
        Some(
            col()
                .key("source-popup")
                .w(620.)
                .padding(12.)
                .gap(8.)
                .fill(c.surface.mix(c.text, 0.012))
                .radius(10.)
                .border(1., c.text.alpha(0.16))
                .anchored_fit(format!("source-row-{index}"), Side::Bottom, Align::End, 4.)
                .modal_tx(true, |s: &mut Self, _| s.selector.sources.open = None)
                .child(self.popup_title(entry, pin))
                .child(self.popup_cells(listing, entry, pin))
                .child(self.popup_footer(listing, entry)),
        )
    }

    fn popup_title(&self, entry: &SourceEntry, pin: Option<&SourceEntry>) -> El {
        let c = self.data.colors;
        let mut title = col()
            .gap(2.)
            .child(text(entry.name.clone()).font(LABEL).color(c.text).wrap())
            .child(
                text(format!("{} · {}", entry.maker, entry.detail))
                    .font(CAPTION)
                    .color(c.muted)
                    .wrap(),
            );
        if let Some(other) = pin {
            title = title.child(
                text(format!("Below each number: {}", other.name))
                    .font(CAPTION)
                    .color(c.muted)
                    .wrap(),
            );
        }
        title
    }

    fn popup_cells(
        &self,
        listing: &SourceListing,
        entry: &SourceEntry,
        pin: Option<&SourceEntry>,
    ) -> El {
        let mut cells = row().gap(8.).flex_wrap();
        for (i, metric) in listing.metrics.iter().enumerate().take(16) {
            cells = cells.child(self.popup_cell(i, metric, entry, pin));
        }
        // The footer stays in view however many numbers the source reports.
        col()
            .key("source-popup-cells")
            .w_full()
            .max_h(330.)
            .scroll(rune::ScrollSpec::default())
            .child(cells)
    }

    /// One column: label, unit, the open model's number, the pinned model's
    /// number below it, and where each came from.
    fn popup_cell(
        &self,
        i: usize,
        metric: &SourceMetric,
        entry: &SourceEntry,
        pin: Option<&SourceEntry>,
    ) -> El {
        let c = self.data.colors;
        let mine = entry.reading(i);
        let theirs = pin.map(|p| p.reading(i));
        let won = theirs.and_then(|t| winner(metric, mine.map(|r| r.value), t.map(|r| r.value)));
        let paint = |first: bool| match won {
            Some(w) if w == first => Color::srgb(WIN),
            _ => c.muted,
        };
        let caption = |words: String| text(words).font(CAPTION).color(c.muted).truncate();
        let mut about = format!(
            "{} · {}\n{}",
            metric.label,
            metric.unit,
            provenance(metric, mine)
        );
        if let Some(other) = theirs {
            about = format!("{about}\nBelow: {}", provenance(metric, other));
        }
        let mut cell = col()
            .key(format!("source-cell-{i}"))
            .gap(2.)
            .w(142.)
            .help(about)
            .child(caption(metric.label.clone()))
            .child(caption(metric.unit.clone()));
        let lines = [Some(mine), theirs].into_iter().flatten().enumerate();
        for (n, reading) in lines {
            cell = cell.child(
                text(figure(reading))
                    .font(CODE)
                    .color(paint(n == 0))
                    .truncate(),
            );
            if let Some(note) = reading.map(|r| &r.note).filter(|n| !n.is_empty()) {
                cell = cell.child(caption(note.clone()));
            }
        }
        cell
    }

    fn popup_footer(&self, listing: &SourceListing, entry: &SourceEntry) -> El {
        let c = self.data.colors;
        let pinned = self.selector.sources.pin.is_some();
        let compare = if pinned {
            "Clear comparison"
        } else {
            "Compare with…"
        };
        row()
            .center_y()
            .gap(6.)
            .child(
                text(stamp(listing, true))
                    .font(CAPTION)
                    .color(c.muted)
                    .grow(1.)
                    .shrink()
                    .truncate(),
            )
            .child(
                button("source-compare", compare, c, act(Step::Compare))
                    .h(27.)
                    .fill(c.tint)
                    .child(text(compare).font(CAPTION).color(c.text)),
            )
            .child(small(
                "source-page",
                "Open this model's page",
                Icon::Expand,
                c,
                act(Step::Visit(entry.url.clone())),
            ))
    }
}
