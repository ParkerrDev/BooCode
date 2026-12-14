//! T3's breakdown tables: by model, and by day or hour.
use super::{SMALL, float, percent, period_label, provider_color, provider_label, share, tokens, usd};
use crate::{Studio, statistics::Metric, theme::Colors};
use num_traits::ToPrimitive;
use omarchycode::statistics::{ModelTotals, Statistics};
use rune::{El, TextStyle, col, el, row, text};

const CELL: TextStyle = TextStyle::new(14., 420.);
const NUMBER: f32 = 92.;

/// A model's name, or that its provider did not name it.
fn model_name(m: &ModelTotals) -> String {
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

fn empty(c: Colors) -> El {
    row()
        .py(24.)
        .child(el().grow(1.))
        .child(text("No activity in this window.").font(CELL).color(c.muted))
        .child(el().grow(1.))
}

impl Studio {
    pub(super) fn model_table(&self, s: &Statistics, narrow: bool) -> El {
        let c = self.data.colors;
        let cost = self.accounts.statistics.metric == Metric::Cost;
        let mut head = row()
            .gap(12.)
            .py(8.)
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
        for (i, m) in s.models.iter().enumerate().take(50) {
            let bar = share(value(m), peak).unwrap_or_default();
            let part = (!cost || m.cost_usd.is_some())
                .then(|| share(value(m), whole))
                .flatten();
            table = table
                .child(self.usage_model_row(i, m, (bar, part), narrow))
                .child(soft_rule(c));
        }
        table
    }

    fn usage_model_row(&self, i: usize, m: &ModelTotals, (bar, part): (f64, Option<f64>), narrow: bool) -> El {
        let c = self.data.colors;
        let mut name = col().grow(1.).min_w(0.).gap(6.).child(
            row()
                .gap(8.)
                .center_y()
                .child(self.provider_mark(&m.harness, 14.))
                .child(text(model_name(m)).font(CELL).color(c.text).truncate().shrink()),
        );
        if bar > 0. {
            let fill = bar.to_f32().unwrap_or(0.).clamp(0.02, 1.);
            name = name.child(
                row().h(2.).w(192.).shrink().min_w(0.).child(
                    el().h(2.)
                        .radius(1.)
                        .grow(fill)
                        .fill(provider_color(c, &m.harness)),
                )
                .child(el().grow(1. - fill)),
            );
        }
        let spend = m.cost_usd.map_or_else(|| ("Unpriced".to_owned(), c.muted), |v| (usd(v), c.text));
        let mut line = row()
            .key(format!("usage-model-{i}"))
            .gap(12.)
            .py(10.)
            .center_y()
            .child(row().w(20.).child(text(format!("{}", i.saturating_add(1))).font(SMALL).color(c.muted)))
            .child(name)
            .child(figure(spend.0, spend.1, NUMBER));
        if !narrow {
            line = line.child(figure(part.map_or_else(String::new, percent), c.muted, 72.));
        }
        line.child(figure(tokens(m.tokens.processed()), c.muted, 80.))
    }

    pub(super) fn time_table(&self, s: &Statistics, time: &str) -> El {
        let c = self.data.colors;
        let cost = self.accounts.statistics.metric == Metric::Cost;
        let shown: Vec<_> = s.providers.iter().filter(|p| p.tokens.processed() > 0).take(6).collect();
        let mut head = row().gap(12.).py(8.).child(heading(c, time, None));
        for p in &shown {
            head = head.child(heading(c, &provider_label(&p.harness), Some(NUMBER)));
        }
        if cost {
            head = head.child(heading(c, "Total", Some(NUMBER)));
        }
        let mut table = col()
            .key("usage-periods")
            .child(head.child(heading(c, "Tokens", Some(80.))))
            .child(rule(c));
        let mut any = false;
        for (i, period) in s.periods.iter().enumerate().rev() {
            let points: Vec<_> = shown.iter().map(|p| p.series.get(i).copied().unwrap_or_default()).collect();
            let used = points.iter().fold(0_u64, |n, p| n.saturating_add(p.tokens));
            if used == 0 {
                continue;
            }
            any = true;
            let mut line = row().gap(12.).py(8.).child(
                row().grow(1.).min_w(0.).child(text(period_label(period)).font(CELL).color(c.text)),
            );
            for (p, point) in shown.iter().zip(&points) {
                let cell = match (cost, p.cost_usd) {
                    (true, Some(_)) => usd(point.cost_usd),
                    (true, None) => "Unpriced".to_owned(),
                    (false, _) => tokens(point.tokens),
                };
                line = line.child(figure(cell, c.muted, NUMBER));
            }
            if cost {
                let sum = points.iter().map(|p| p.cost_usd).sum::<f64>();
                line = line.child(figure(usd(sum), c.text, NUMBER));
            }
            table = table.child(line.child(figure(tokens(used), c.muted, 80.))).child(soft_rule(c));
        }
        if any { table } else { table.child(empty(c)) }
    }
}
