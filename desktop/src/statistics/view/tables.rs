//! T3's breakdown tables: by model, and by day or hour.
use super::{
    SMALL, float, percent, period_label, provider_color, provider_label, share, tokens, usd,
};
use crate::{
    Action, Studio,
    statistics::{Input, Metric},
    theme::Colors,
};
use num_traits::ToPrimitive;
use omarchycode::statistics::{ModelTotals, Statistics};
use rune::{El, TextStyle, Tx, col, el, row, text};

const CELL: TextStyle = TextStyle::new(14., 420.);
const NUMBER: f32 = 92.;
/// The most models the table lists, as the store returns at most this many.
const MAX_MODELS: usize = 256;

/// A model's name, or that its provider did not name it.
pub(super) fn model_name(m: &ModelTotals) -> String {
    m.model
        .clone()
        .unwrap_or_else(|| format!("{} model not reported", provider_label(&m.harness)))
}

fn heading(c: Colors, label: &str, width: Option<f32>) -> El {
    let cell = text(label.to_owned()).font(SMALL).color(c.muted);
    match width {
        Some(w) => row().w(w).child(el().grow(1.)).child(cell),
        None => row().grow(1.).min_w(0.).child(cell),
    }
}

fn figure(value: String, tone: rune::Color, width: f32) -> El {
    row()
        .w(width)
        .child(el().grow(1.))
        .child(text(value).font(CELL).color(tone))
}

fn rule(c: Colors) -> El {
    el().h(1.).w_full().fill(c.line.alpha(0.6))
}

fn soft_rule(c: Colors) -> El {
    el().h(1.).w_full().fill(c.line.alpha(0.3))
}

pub(super) fn empty(c: Colors) -> El {
    row()
        .py(24.)
        .child(el().grow(1.))
        .child(
            text("No activity in this window.")
                .font(CELL)
                .color(c.muted),
        )
        .child(el().grow(1.))
}

/// T3's thin bar under a model's name, against the largest model.
fn share_line(color: rune::Color, bar: f64) -> El {
    let fill = bar.to_f32().unwrap_or(0.).clamp(0.02, 1.);
    row()
        .h(2.)
        .w(192.)
        .shrink()
        .min_w(0.)
        .child(el().h(2.).radius(1.).grow(fill).fill(color))
        .child(el().grow(1. - fill))
}

/// The key that opens a model's details.
pub(super) fn model_key(m: &ModelTotals) -> String {
    format!("{}:{}", m.harness, m.model.as_deref().unwrap_or_default())
}

/// T3's model order: by tokens, or by reported cost with unpriced models last.
fn ordered(s: &Statistics, cost: bool) -> Vec<&ModelTotals> {
    let mut list: Vec<&ModelTotals> = s.models.iter().take(MAX_MODELS).collect();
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

impl Studio {
    pub(super) fn model_table(&self, s: &Statistics, narrow: bool) -> El {
        let c = self.data.colors;
        let state = &self.accounts.statistics;
        let cost = state.metric == Metric::Cost;
        let mut head = row()
            .gap(12.)
            .py(8.)
            .px(8.)
            .child(row().w(20.).child(text("#").font(SMALL).color(c.muted)))
            .child(heading(c, "Model", None))
            .child(heading(c, "Cost", Some(NUMBER)));
        if !narrow {
            head = head.child(heading(c, "Share", Some(72.)));
        }
        head = head.child(heading(c, "Tokens", Some(80.)));
        let mut table = col().key("usage-models").child(head).child(rule(c));
        if s.models.is_empty() {
            return table.child(empty(c));
        }
        let value = |m: &ModelTotals| {
            if cost {
                m.cost_usd.unwrap_or_default()
            } else {
                float(m.tokens.processed())
            }
        };
        let peak = s.models.iter().map(value).fold(0., f64::max);
        let whole = if cost {
            s.cost_usd().unwrap_or_default()
        } else {
            float(s.tokens().processed())
        };
        for (i, m) in ordered(s, cost).into_iter().enumerate() {
            let bar = share(value(m), peak).unwrap_or_default();
            let part = (!cost || m.cost_usd.is_some())
                .then(|| share(value(m), whole))
                .flatten();
            table = table.child(self.usage_model_row(i, m, (bar, part), narrow));
            if state.open.as_deref() == Some(model_key(m).as_str()) {
                table = table.child(self.model_details(i, m, s, narrow));
            }
            table = table.child(soft_rule(c));
        }
        table
    }

    fn usage_model_row(
        &self,
        i: usize,
        m: &ModelTotals,
        (bar, part): (f64, Option<f64>),
        narrow: bool,
    ) -> El {
        let c = self.data.colors;
        let mut name = col().grow(1.).min_w(0.).gap(6.).child(
            row()
                .gap(8.)
                .center_y()
                .child(self.provider_mark(&m.harness, 14.))
                .child(
                    text(model_name(m))
                        .font(CELL)
                        .color(c.text)
                        .truncate()
                        .shrink(),
                ),
        );
        if bar > 0. {
            name = name.child(share_line(provider_color(c, &m.harness), bar));
        }
        let spend = m
            .cost_usd
            .map_or_else(|| ("Unpriced".to_owned(), c.muted), |v| (usd(v), c.text));
        let action = Action::Statistics(Input::Model(model_key(m)));
        let mut line = row()
            .key(format!("usage-model-{i}"))
            .role("button")
            .label(format!("{} details", model_name(m)))
            .focusable(true)
            .gap(12.)
            .py(10.)
            .px(8.)
            .radius(c.soft(7.))
            .center_y()
            .hover(c.text.alpha(0.05))
            .press(c.text.alpha(0.1))
            .on_press(move |s: &mut Studio, tx: &mut Tx| s.act(action.clone(), tx))
            .child(
                row().w(20.).child(
                    text(format!("{}", i.saturating_add(1)))
                        .font(SMALL)
                        .color(c.muted),
                ),
            )
            .child(name)
            .child(figure(spend.0, spend.1, NUMBER));
        if !narrow {
            line = line.child(figure(part.map_or_else(String::new, percent), c.muted, 72.));
        }
        line.child(figure(tokens(m.tokens.processed()), c.muted, 80.))
    }
}

fn provider_values(c: Colors, s: &Statistics, index: usize) -> El {
    let mut values = row().gap(12.).flex_wrap();
    for provider in s.providers.iter().take(64) {
        let Some(&point) = provider.series.get(index).filter(|p| p.active()) else {
            continue;
        };
        let name = provider_label(&provider.harness);
        let cost = crate::statistics::price(point);
        let count = tokens(point.tokens);
        let detail = format!("{name}  {cost} · {count} tokens");
        values = values.child(
            row()
                .center_y()
                .gap(6.)
                .min_w(0.)
                .shrink()
                .child(
                    el().w(6.)
                        .h(6.)
                        .radius(3.)
                        .fill(provider_color(c, &provider.harness)),
                )
                .child(text(detail).font(SMALL).color(c.muted).shrink().wrap()),
        );
    }
    values
}

pub(super) fn time_table(c: Colors, s: &Statistics, time: &str) -> El {
    const COST: f32 = 124.;
    let head = row()
        .gap(12.)
        .py(8.)
        .px(8.)
        .child(heading(c, time, None))
        .child(heading(c, "Cost", Some(COST)))
        .child(heading(c, "Tokens", Some(80.)));
    let mut table = col().key("usage-periods").child(head).child(rule(c));
    let mut any = false;
    for (i, period) in s.periods.iter().enumerate().rev().take(90) {
        let total = s.period_total(i);
        if !total.active() {
            continue;
        }
        any = true;
        let cost = crate::statistics::price(total);
        let line = row()
            .gap(12.)
            .child(
                row()
                    .grow(1.)
                    .min_w(0.)
                    .child(text(period_label(period)).font(CELL).color(c.text)),
            )
            .child(figure(cost, c.text, COST).key(format!("usage-period-cost-{i}")))
            .child(figure(tokens(total.tokens), c.text, 80.));
        let entry = col()
            .gap(6.)
            .py(10.)
            .px(8.)
            .child(line)
            .child(provider_values(c, s, i));
        table = table.child(entry).child(soft_rule(c));
    }
    if any { table } else { table.child(empty(c)) }
}
