use super::{
    Breakdown, Input, Metric, chart, percent, period_label, period_title, provider_color,
    provider_label, range_label, tokens, usd,
};
use crate::{
    Action, Studio,
    controls::{Icon, button},
    theme::Colors,
};
use num_traits::ToPrimitive;
use omarchycode::statistics::{ProviderTotals, Range, Statistics, Tokens};
use rune::{Color, El, TextStyle, col, el, row, text};

const SMALL: TextStyle = TextStyle::new(12., 420.);
const BODY: TextStyle = TextStyle::new(14., 420.);
const STRONG: TextStyle = TextStyle::new(14., 560.);
const HEADING: TextStyle = TextStyle::new(14., 560.);
const VALUE: TextStyle = TextStyle::new(16., 560.);
const HERO: TextStyle = TextStyle::new(36., 620.);

fn act(input: Input) -> Action {
    Action::Statistics(input)
}

/// T3's segmented toggle group.
fn segmented<T: Copy + PartialEq>(
    c: Colors,
    (key, label): (&str, &str),
    options: &[(T, &'static str)],
    current: T,
    action: fn(T) -> Action,
) -> El {
    let mut bar = row()
        .key(key.to_owned())
        .label(label.to_owned())
        .padding(2.)
        .gap(2.)
        .radius(c.soft(9.))
        .fill(c.text.alpha(0.06));
    for (value, name) in options.iter().take(8) {
        let active = *value == current;
        let slug = name.to_ascii_lowercase().replace(' ', "-");
        let mut item = button(format!("{key}-{slug}"), *name, c, action(*value))
            .h(26.)
            .px(10.)
            .radius(c.soft(7.));
        if active {
            item = item.fill(c.background).border(1., c.line);
        }
        let tone = if active { c.text } else { c.muted };
        bar = bar.child(item.child(text(*name).font(SMALL).color(tone)));
    }
    bar
}

/// "Dec 7 to Dec 13", or the first and last hour of the past day.
fn window(s: &Statistics) -> String {
    let (Some(first), Some(last)) = (s.periods.first(), s.periods.last()) else {
        return String::new();
    };
    format!("{} to {}", period_title(first), period_title(last))
}

fn share(part: f64, whole: f64) -> Option<f64> {
    (whole > 0.).then_some(part / whole)
}

fn float(n: u64) -> f64 {
    f64::from(u32::try_from(n / 1000).unwrap_or(u32::MAX)) * 1000.
        + f64::from(u32::try_from(n % 1000).unwrap_or(0))
}

fn reported_only(p: &ProviderTotals) -> bool {
    p.tokens.processed() == 0 && p.unreported > 0
}

fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn chart_title(hourly: bool, cost: bool) -> &'static str {
    match (hourly, cost) {
        (true, false) => "Hourly processed tokens",
        (true, true) => "Hourly cost",
        (false, false) => "Daily processed tokens",
        (false, true) => "Daily cost",
    }
}

impl Studio {
    /// T3's metric tabs and the refresh button, which refreshes limits on
    /// the Limits tab and statistics on the others.
    fn usage_tabs(&self) -> El {
        let c = self.data.colors;
        let state = &self.accounts.statistics;
        let metrics = Metric::ALL.map(|m| (m, m.label()));
        let (label, refresh) = if state.metric == Metric::Limits {
            ("Refresh limits", Action::Refresh)
        } else {
            ("Refresh usage", act(Input::Refresh))
        };
        row()
            .gap(8.)
            .center_y()
            .child(segmented(
                c,
                ("usage-metric", "Usage metric"),
                &metrics,
                state.metric,
                |m| act(Input::Metric(m)),
            ))
            .child(crate::controls::small(
                "refresh-usage",
                label,
                Icon::Refresh,
                c,
                refresh,
            ))
    }

    /// The Usage header: window, period (not for limits), metric and refresh.
    pub fn usage_toggles(&self, narrow: bool) -> El {
        let c = self.data.colors;
        let state = &self.accounts.statistics;
        let tabs = self.usage_tabs();
        if state.metric == Metric::Limits {
            return tabs;
        }
        // T3 lets the window label give way first, so the period never moves.
        let shown = match &state.report {
            Some(Ok(report)) => window(report),
            _ => String::new(),
        };
        let label = text(shown)
            .font(SMALL)
            .color(c.muted)
            .min_w(0.)
            .shrink()
            .truncate();
        let ranges = Range::ALL.map(|r| (r, range_label(r)));
        let period = segmented(
            c,
            ("usage-range", "Usage period"),
            &ranges,
            state.range,
            |r| act(Input::Range(r)),
        );
        if narrow {
            return col()
                .gap(8.)
                .child(label)
                .child(row().child(period))
                .child(tabs);
        }
        row()
            .gap(8.)
            .center_y()
            .min_w(0.)
            .shrink()
            .child(label)
            .child(period)
            .child(tabs)
    }

    /// Cost or tokens for the chosen range, as T3's Usage page lays them out.
    pub fn statistics_page(&self, list: El, narrow: bool) -> El {
        let c = self.data.colors;
        let state = &self.accounts.statistics;
        let s = match &state.report {
            None => return list.child(text("Loading usage…").font(BODY).color(c.muted)),
            Some(Err(error)) => {
                return list.child(text(error.clone()).font(BODY).color(c.error).wrap());
            }
            Some(Ok(s)) => s,
        };
        // T3 dims the figures it keeps on screen while a newer read runs.
        let figures = col()
            .key("usage-statistics")
            .gap(28.)
            .opacity(if state.loading { 0.4 } else { 1. })
            .child(self.overview(s, narrow))
            .child(self.totals(s, narrow))
            .children(type_bar(c, &s.tokens(), "usage-types"))
            .child(self.breakdown(s, narrow));
        list.child(figures)
    }

    fn overview(&self, s: &Statistics, narrow: bool) -> El {
        let c = self.data.colors;
        let cost = self.accounts.statistics.metric == Metric::Cost;
        let mut left = col().gap(20.).child(self.hero(s, cost));
        for p in ranked(s, cost).iter().take(16) {
            left = left.child(self.provider_row(s, p, cost));
        }
        let title = chart_title(s.range.hourly(), cost);
        let right = col()
            .gap(12.)
            .grow(1.)
            .min_w(0.)
            .child(text(title).font(HEADING).color(c.text))
            .child(self.usage_chart(s, cost, title));
        if narrow {
            col().gap(24.).child(left).child(right)
        } else {
            row().gap(24.).child(left.w(288.)).child(right)
        }
    }

    fn hero(&self, s: &Statistics, cost: bool) -> El {
        let c = self.data.colors;
        let (figure, tone) = match (cost, s.cost_usd()) {
            (true, Some(total)) => (usd(total), c.text),
            (true, None) => ("Unpriced".to_owned(), c.muted),
            (false, _) => (tokens(s.tokens().processed()), c.text),
        };
        let mut line = vec![plural(s.threads, "thread", "threads")];
        if cost {
            line.push(if s.unpriced() > 0 && s.cost_usd().is_some() {
                "Partial cost".into()
            } else {
                "Reported by providers".into()
            });
        }
        let mut sub = row()
            .gap(4.)
            .center_y()
            .child(text(line.join(" · ")).font(SMALL).color(c.muted));
        let (unpriced, unreported) = (s.unpriced(), s.unreported());
        let mut notes = Vec::new();
        if unreported > 0 {
            notes.push(format!(
                "{} reported no tokens.",
                plural(unreported, "reply", "replies")
            ));
        }
        if cost && unpriced > 0 {
            notes.push(format!(
                "Excludes {} with no reported cost.",
                plural(unpriced, "model report", "model reports")
            ));
        }
        if !notes.is_empty() {
            let note = notes.join(" ");
            sub = sub.child(
                el().key("usage-unreported")
                    .label(note.clone())
                    .help(note)
                    .child(Icon::Info.draw(12., c.muted)),
            );
        }
        col()
            .gap(4.)
            .child(text(figure).font(HERO).color(tone))
            .child(sub)
    }

    fn provider_row(&self, s: &Statistics, p: &ProviderTotals, cost: bool) -> El {
        let c = self.data.colors;
        let total_tokens = float(s.tokens().processed());
        let processed = float(p.tokens.processed());
        let (value, tone) = match (cost, p.cost_usd) {
            _ if reported_only(p) => ("Not reported".to_owned(), c.muted),
            (true, Some(v)) => (usd(v), c.text),
            (true, None) => ("Unpriced".to_owned(), c.muted),
            (false, _) => (tokens(p.tokens.processed()), c.text),
        };
        let detail = if reported_only(p) {
            format!(
                "{} · tokens not reported",
                plural(p.replies, "reply", "replies")
            )
        } else if cost {
            let part = p
                .cost_usd
                .and_then(|v| share(v, s.cost_usd().unwrap_or_default()));
            let lead = part.map_or_else(
                || "Unpriced".to_owned(),
                |x| format!("{} of cost", percent(x)),
            );
            format!("{lead} · {} tokens", tokens(p.tokens.processed()))
        } else {
            let part = share(processed, total_tokens).map_or_else(String::new, percent);
            let spend = p.cost_usd.map_or_else(|| "unpriced".to_owned(), usd);
            format!("{part} of tokens · {spend}")
        };
        let head = row()
            .gap(8.)
            .center_y()
            .child(
                el().w(8.)
                    .h(8.)
                    .radius(4.)
                    .fill(provider_color(c, &p.harness)),
            )
            .child(self.provider_mark(&p.harness, 16.))
            .child(
                text(provider_label(&p.harness))
                    .font(BODY)
                    .color(c.text)
                    .truncate()
                    .shrink(),
            )
            .child(
                text(plural(p.threads, "thread", "threads"))
                    .font(SMALL)
                    .color(c.muted),
            )
            .child(el().grow(1.))
            .child(text(value).font(STRONG).color(tone));
        col()
            .key(format!("usage-provider-{}", p.harness))
            .gap(4.)
            .child(head)
            .child(text(detail).font(SMALL).color(c.muted))
    }

    fn usage_chart(&self, s: &Statistics, cost: bool, title: &str) -> El {
        let c = self.data.colors;
        if cost && s.cost_usd().is_none() {
            return text("No reported cost in this period.")
                .font(BODY)
                .color(c.muted)
                .wrap();
        }
        let series: Vec<_> = s
            .providers
            .iter()
            .take(64)
            .filter(|p| p.tokens.processed() > 0 || p.cost_usd.is_some() || p.unpriced > 0)
            .map(|p| chart::Series {
                name: provider_label(&p.harness),
                color: provider_color(c, &p.harness),
                points: &p.series,
            })
            .collect();
        chart::chart(
            c,
            (&series, &s.periods),
            cost,
            "usage-chart",
            format!("{title} by provider"),
        )
    }

    fn totals(&self, s: &Statistics, narrow: bool) -> El {
        let c = self.data.colors;
        let t = s.tokens();
        // T3 prices cache savings from its own model price list. Providers
        // report no such figure and P3 Code keeps no prices, so it says so.
        let figures = [
            ("Processed tokens", Some(tokens(t.processed()))),
            ("Cached input", Some(tokens(t.cached))),
            ("Uncached input", Some(tokens(t.uncached))),
            ("Output", Some(tokens(t.output))),
            ("Cache savings", None),
        ];
        let unknown =
            "No provider reports what its cache saved, and BooCode does not estimate prices";
        let mut grid = if narrow {
            col().gap(12.)
        } else {
            row().gap(24.)
        };
        for (label, value) in figures {
            let known = value.is_some();
            let (value, tone) =
                value.map_or_else(|| ("Not reported".to_owned(), c.muted), |v| (v, c.text));
            let mut cell = col()
                .key(format!(
                    "usage-total-{}",
                    label.to_ascii_lowercase().replace(' ', "-")
                ))
                .gap(2.)
                .grow(1.)
                .w(0.)
                .min_w(if narrow { 120. } else { 0. })
                .child(text(label).font(SMALL).color(c.muted))
                .child(text(value).font(VALUE).color(tone));
            if !known {
                cell = cell.help(unknown);
            }
            grid = grid.child(cell);
        }
        col()
            .key("usage-totals")
            .gap(8.)
            .child(text("Totals").font(HEADING).color(c.text))
            .child(grid)
            .children(first_requests(c, s))
    }

    fn breakdown(&self, s: &Statistics, narrow: bool) -> El {
        let c = self.data.colors;
        let state = &self.accounts.statistics;
        let time = if s.range.hourly() { "Hour" } else { "Day" };
        let head = row()
            .center_y()
            .child(text("Breakdown").font(HEADING).color(c.text))
            .child(el().grow(1.))
            .child(segmented(
                c,
                ("usage-breakdown", "Usage breakdown"),
                &[(Breakdown::Model, "Model"), (Breakdown::Time, time)],
                state.breakdown,
                |b| act(Input::Breakdown(b)),
            ));
        let table = match state.breakdown {
            Breakdown::Model => self.model_table(s, narrow),
            Breakdown::Time => tables::time_table(c, s, time),
        };
        col().gap(12.).child(head).child(table)
    }
}

/// Providers in T3's order: by the chosen metric, unpriced and unreported last.
fn ranked(s: &Statistics, cost: bool) -> Vec<&ProviderTotals> {
    let mut list: Vec<&ProviderTotals> = s.providers.iter().collect();
    if cost {
        list.sort_by(|a, b| {
            b.cost_usd
                .unwrap_or(-1.)
                .total_cmp(&a.cost_usd.unwrap_or(-1.))
                .then(b.tokens.processed().cmp(&a.tokens.processed()))
        });
    }
    list
}

fn first_requests(c: Colors, s: &Statistics) -> Option<El> {
    let parts: Vec<String> = s
        .first
        .iter()
        .map(|f| {
            let launch = if f.lean {
                "BooCode's lean launch"
            } else {
                "the harness's own launch"
            };
            format!(
                "{} average on {launch} ({})",
                tokens(f.average),
                plural(f.replies, "reply", "replies")
            )
        })
        .collect();
    (!parts.is_empty()).then(|| {
        text(format!("First request: {}", parts.join(" · ")))
            .key("usage-first-request")
            .font(SMALL)
            .color(c.muted)
            .wrap()
    })
}

/// T3's "Tokens by type" bar and legend. Thinking shows only where reported.
fn type_bar(c: Colors, t: &Tokens, key: &str) -> Option<El> {
    let ink = |share: f32| c.text.mix(c.background, 1. - share);
    let thinking = t.reasoning;
    let rest = t.output.saturating_sub(thinking);
    let segments = [
        ("Input", t.uncached, ink(0.6)),
        ("Cache read", t.cached, ink(0.3)),
        ("Cache write", t.cache_write, ink(0.72)),
        ("Thinking", thinking, ink(0.44)),
        (
            if thinking > 0 {
                "Other output"
            } else {
                "Output"
            },
            rest,
            ink(1.),
        ),
    ];
    let total = float(t.processed());
    if total <= 0. {
        return None;
    }
    let mut bar = row().h(8.).gap(2.);
    let mut legend = row().gap(16.).flex_wrap();
    for (label, value, color) in segments.into_iter().filter(|s| s.1 > 0) {
        let grow = (float(value) / total * 100.).to_f32().unwrap_or(0.);
        bar = bar.child(el().grow(grow).min_w(4.).h(8.).radius(2.).fill(color));
        legend = legend.child(swatch(c, label, &tokens(value), color));
    }
    Some(
        col()
            .key(key.to_owned())
            .gap(10.)
            .child(text("Tokens by type").font(HEADING).color(c.text))
            .child(bar.radius(c.soft(4.)))
            .child(legend),
    )
}

fn swatch(c: Colors, label: &str, value: &str, color: Color) -> El {
    row()
        .gap(6.)
        .center_y()
        .child(el().w(8.).h(8.).radius(2.).fill(color))
        .child(text(label.to_owned()).font(SMALL).color(c.muted))
        .child(text(value.to_owned()).font(SMALL).color(c.text))
}

mod details;
mod tables;
