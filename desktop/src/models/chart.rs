use crate::{
    Action, Studio,
    controls::{CAPTION, CODE, Icon, LABEL, button, scroll, small},
};
use num_traits::ToPrimitive;
use omarchycode::{Comparison, Ranking, Variant};
use rune::{Color, El, col, el, row, text};

const METRICS: [Ranking; 7] = [
    Ranking::Intelligence,
    Ranking::Frontier,
    Ranking::Terminal,
    Ranking::Speed,
    Ranking::Latency,
    Ranking::Input,
    Ranking::Output,
];

pub(super) fn unit(metric: Ranking) -> &'static str {
    match metric {
        Ranking::Intelligence => "points",
        Ranking::Frontier => "2.0 · %",
        Ranking::Terminal => "4.1 · %",
        Ranking::Speed => "tokens/s",
        Ranking::Latency => "seconds",
        Ranking::Input | Ranking::Output => "USD / 1M tokens",
    }
}

pub(super) fn number(metric: Ranking, v: &Variant) -> Option<f32> {
    let [index, speed, _, answer, input, output] = &v.measurements;
    let [frontier, terminal] = v.tasks;
    let n = match metric {
        Ranking::Intelligence => index,
        Ranking::Frontier => return (frontier? * 100.).to_f32(),
        Ranking::Terminal => return (terminal? * 100.).to_f32(),
        Ranking::Speed => speed,
        Ranking::Latency => answer,
        Ranking::Input => input,
        Ranking::Output => output,
    };
    n.parse::<f32>().ok().filter(|n| n.is_finite() && *n >= 0.)
}

fn score(n: Option<f32>) -> String {
    match n {
        None => "n/a".into(),
        Some(n) if n > 0. && n < 0.01 => n.to_string(),
        Some(n) => format!("{n:.2}"),
    }
}

pub(super) fn graph(n: Option<f32>, max: f32, color: Color, height: f32) -> El {
    let mut track = row().h(height).radius(3.).fill(color.alpha(0.12));
    if let Some(value) = n
        && max > 0.
    {
        let width = (value / max).clamp(0., 1.);
        track = track
            .child(el().w(0.).grow(width).h(height).radius(3.).fill(color))
            .child(el().w(0.).grow(1. - width));
    }
    track
}

pub(super) fn brand(name: &str) -> Color {
    Color::srgb(match name.split([' ', '-']).next().unwrap_or("") {
        "GPT" | "ChatGPT" => 0x0042_c5a3,
        "Claude" => 0x00e0_8d65,
        "Gemini" => 0x006c_9dff,
        "Grok" => 0x009c_b0cb,
        "Qwen" | "Qwen4" => 0x00a6_8bf3,
        _ => 0x00c0_a656,
    })
}

impl Studio {
    pub(super) fn ranking_bar(&self) -> El {
        let c = self.data.colors;
        let mut bar = row().gap(3.).flex_wrap();
        for rank in METRICS {
            let selected = rank == self.ranking;
            let label = rank.label();
            bar = bar.child(
                button(format!("rank-{rank:?}"), label, c, Action::Rank(rank))
                    .h(28.)
                    .px(7.)
                    .help(format!("{} · {}", rank.title(), unit(rank)))
                    .disabled(self.pending.benchmark.is_some())
                    .fill(if selected { c.tint } else { c.rail })
                    .child(
                        text(label)
                            .color(if selected { c.text } else { c.muted })
                            .font(LABEL),
                    ),
            );
        }
        row()
            .gap(6.)
            .child(bar.grow(1.).min_w(0.).shrink())
            .child(self.view_switch())
    }

    pub(super) fn measurements(&self, result: &Comparison) -> El {
        let c = self.data.colors;
        let mut list = scroll("results").gap(2.);
        let max = result
            .variants
            .iter()
            .take(50)
            .filter_map(|v| number(self.ranking, v))
            .fold(0., f32::max);
        if let Some(note) = &result.warning {
            list = list.child(
                text(note.clone())
                    .color(c.error)
                    .font(CAPTION)
                    .wrap_anywhere(),
            );
        }
        list = list.child(self.legend(result));
        if self.selector.map && !result.variants.is_empty() {
            list = list.child(self.map(result));
            if let Some((index, v)) = self
                .variant
                .and_then(|i| Some((i, result.variants.get(i)?)))
            {
                list = list.child(self.matchup(v).key(format!("variant-details-{index}")));
            }
            return list;
        }
        if result.variants.is_empty() {
            list = list.child(
                text("No measured models matched.")
                    .font(LABEL)
                    .color(c.text),
            );
        }
        for (index, variant) in result.variants.iter().take(50).enumerate() {
            list = list.child(self.measurement(index, variant, max));
            if self.variant == Some(index) {
                list = list.child(
                    self.matchup(variant)
                        .key(format!("variant-details-{index}")),
                );
            }
        }
        list
    }

    fn legend(&self, result: &Comparison) -> El {
        let c = self.data.colors;
        let stamp = result
            .retrieved
            .split_once('T')
            .map_or(result.retrieved.as_str(), |(date, _)| date);
        let title = format!("{} · {}", self.ranking.title(), unit(self.ranking));
        let source = format!("{}\n{} · Performance v3", result.source, result.retrieved);
        let info = format!("Index {} · {stamp}", result.version);
        let caption = |v| {
            text(v)
                .font(CAPTION)
                .color(c.muted)
                .min_w(0.)
                .shrink()
                .truncate()
        };
        let title = if self.selector.map {
            format!(
                "Intelligence against {} · {}",
                super::map::across(self.ranking).label().to_lowercase(),
                unit(super::map::across(self.ranking))
            )
        } else {
            title
        };
        row()
            .center_y()
            .gap(6.)
            .px(6.)
            .h(28.)
            .child(caption(title).grow(1.))
            .child(caption(info).help(source))
    }

    fn measurement(&self, index: usize, v: &Variant, max: f32) -> El {
        let c = self.data.colors;
        let selected = self.variant == Some(index);
        let name = &v.name;
        let rank = index.saturating_add(1);
        let n = number(self.ranking, v);
        let label = score(n);
        let full = format!("{rank}. {name} · {label} {}", unit(self.ranking));
        let item = button(
            format!("variant-{index}"),
            full.clone(),
            c,
            Action::PickVariant(index),
        )
        .w_full()
        .min_w(0.)
        .h(33.)
        .gap(7.)
        .px(6.)
        .help(format!("{}\n{}", full, v.url))
        .child(text(rank.to_string()).font(CODE).w(20.).color(c.muted))
        .child(
            text(name.clone())
                .font(LABEL)
                .color(c.text)
                .w(274.)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
        .child(graph(n, max, brand(name), 8.).min_w(24.).grow(1.))
        .child(text(label).font(CODE).color(c.text).min_w(43.))
        .child(if selected { Icon::Down } else { Icon::Chevron }.draw(13., c.muted));
        if selected { item.fill(c.tint) } else { item }
    }

    fn matchup(&self, v: &Variant) -> El {
        let c = self.data.colors;
        let pin = self
            .selector
            .reference
            .as_ref()
            .filter(|other| other.id != v.id);
        let primary = c.accent.mix(c.text, 0.25);
        let secondary = Color::srgb(0x0058_bdda);
        let data = self.metric_rows(v, pin, primary, secondary);
        let mut card = col()
            .gap(6.)
            .padding(9.)
            .radius(8.)
            .fill(c.surface)
            .child(text(v.name.clone()).font(LABEL).color(primary).wrap());
        if let Some(other) = pin {
            card = card.child(text(other.name.clone()).font(LABEL).color(secondary).wrap());
        }
        let card = card.child(data);
        card.child(self.comparison_tools(v))
    }

    fn metric_rows(
        &self,
        v: &Variant,
        pin: Option<&Variant>,
        primary: Color,
        secondary: Color,
    ) -> El {
        let c = self.data.colors;
        let mut data = row().gap(8.).flex_wrap();
        for metric in METRICS {
            let value = number(metric, v);
            let other = pin.and_then(|m| number(metric, m));
            let max = if let Some(other) = other {
                value.unwrap_or_default().max(other)
            } else {
                self.models.as_ref().map_or(0., |r| {
                    r.variants
                        .iter()
                        .take(50)
                        .filter_map(|row| number(metric, row))
                        .fold(0., f32::max)
                })
            };
            let cell = |n, color| {
                col()
                    .gap(3.)
                    .child(text(score(n)).font(CODE).color(c.text))
                    .child(graph(n, max, color, 4.).w_full())
            };
            let mut column = col()
                .gap(3.)
                .w(80.)
                .grow(1.)
                .help(format!("{} · {}", metric.title(), unit(metric)))
                .child(
                    text(match metric {
                        Ranking::Terminal => "Terminal",
                        _ => metric.label(),
                    })
                    .font(CAPTION)
                    .color(c.muted)
                    .truncate(),
                )
                .child(
                    text(match metric {
                        Ranking::Input | Ranking::Output => "$ / 1M",
                        _ => unit(metric),
                    })
                    .font(CAPTION)
                    .color(c.muted)
                    .truncate(),
                )
                .child(cell(value, primary));
            if pin.is_some() {
                column = column.child(cell(other, secondary));
            }
            data = data.child(column);
        }
        data
    }

    fn comparison_tools(&self, v: &Variant) -> El {
        let c = self.data.colors;
        let first = v.measurements.get(2).map_or("n/a", String::as_str);
        let pinned = self.selector.reference.is_some();
        let caption = if pinned {
            "Clear comparison"
        } else {
            "Compare with…"
        };
        row()
            .center_y()
            .child(
                text(format!("First token · {first} s"))
                    .font(CAPTION)
                    .color(c.muted)
                    .grow(1.)
                    .shrink()
                    .truncate(),
            )
            .child(
                button(
                    "compare-model",
                    caption,
                    c,
                    Action::Pick(crate::picker::Input::Compare),
                )
                .h(27.)
                .fill(c.tint)
                .child(text(caption).font(CAPTION).color(c.text)),
            )
    }

    pub(super) fn compare_hint(&self, v: &Variant) -> El {
        let c = self.data.colors;
        row()
            .center_y()
            .gap(8.)
            .child(
                text(format!("Compare {} with…", v.name))
                    .font(LABEL)
                    .color(c.text)
                    .grow(1.)
                    .shrink()
                    .truncate(),
            )
            .child(small(
                "clear-reference",
                "Clear comparison",
                Icon::X,
                c,
                Action::Pick(crate::picker::Input::Compare),
            ))
    }
}
