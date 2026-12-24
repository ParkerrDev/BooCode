//! A model's details, opened in place under its row as T3's model dialog
//! shows them: cost, tokens, cost per million tokens, cache hits and the
//! tokens by type. Only numbers the provider reported appear.
use super::{
    HEADING, SMALL, chart, chart_title, float, percent, plural, provider_color, provider_label,
    share, tables::model_name, tokens, type_bar, usd,
};
use crate::{Studio, theme::Colors};
use omarchycode::statistics::{ModelTotals, Statistics};
use rune::{El, TextStyle, col, row, text};

const FIGURE: TextStyle = TextStyle::new(20., 600.);

/// T3's cache hit rate: cache reads over all input read. Cache writes count
/// as misses, because their input was processed in full.
fn cache_hit(m: &ModelTotals) -> Option<f64> {
    let t = &m.tokens;
    let input = t
        .uncached
        .saturating_add(t.cached)
        .saturating_add(t.cache_write);
    share(float(t.cached), float(input))
}

/// Dollars per million tokens, only when every reply with this model
/// reported its cost.
fn per_million(m: &ModelTotals) -> Option<f64> {
    let usd = m.cost_usd.filter(|_| m.unpriced == 0)?;
    share(usd * 1_000_000., float(m.tokens.processed()))
}

fn stat(c: Colors, label: &str, value: String, known: bool) -> El {
    let tone = if known { c.text } else { c.muted };
    col()
        .gap(2.)
        .min_w(120.)
        .child(text(label.to_owned()).font(SMALL).color(c.muted))
        .child(text(value).font(FIGURE).color(tone))
}

/// What the cost covers, when some replies reported none.
fn caveat(m: &ModelTotals) -> Option<String> {
    (m.cost_usd.is_some() && m.unpriced > 0).then(|| {
        format!(
            "The cost leaves out {} that reported no cost.",
            plural(m.unpriced, "reply", "replies")
        )
    })
}

fn model_chart(c: Colors, m: &ModelTotals, s: &Statistics, show_cost: bool) -> El {
    let cost = show_cost && m.cost_usd.is_some();
    let title = chart_title(s.range.hourly(), cost);
    let name = model_name(m);
    let label = format!("{title} for {name}");
    let series = [chart::Series {
        name,
        color: provider_color(c, &m.harness),
        points: &m.series,
    }];
    col()
        .gap(8.)
        .child(text(title).font(HEADING).color(c.text))
        .child(chart::chart(
            c,
            (&series, &s.periods),
            cost,
            "usage-model-chart",
            label,
        ))
}

impl Studio {
    pub(super) fn model_details(
        &self,
        i: usize,
        m: &ModelTotals,
        s: &Statistics,
        narrow: bool,
    ) -> El {
        let c = self.data.colors;
        let show_cost = self.accounts.statistics.metric == super::Metric::Cost;
        let mut line = vec![
            provider_label(&m.harness),
            plural(m.replies, "reply", "replies"),
        ];
        if let Some(part) = m
            .cost_usd
            .and_then(|v| share(v, s.cost_usd().unwrap_or_default()))
        {
            line.push(format!("{} of cost", percent(part)));
        }
        let cost = m.cost_usd.map_or_else(|| "Unpriced".to_owned(), usd);
        let mut stats = row()
            .gap(24.)
            .flex_wrap()
            .child(stat(c, "Cost", cost, m.cost_usd.is_some()))
            .child(stat(c, "Tokens", tokens(m.tokens.processed()), true));
        if let Some(rate) = per_million(m) {
            stats = stats.child(stat(c, "Per 1M tokens", usd(rate), true));
        }
        if let Some(hit) = cache_hit(m) {
            stats = stats.child(stat(c, "Cache hit", percent(hit), true));
        }
        let note = caveat(m).map(|n| text(n).font(SMALL).color(c.muted).wrap());
        col()
            .key(format!("usage-model-details-{i}"))
            .gap(16.)
            .padding(if narrow { 12. } else { 16. })
            .mx(8.)
            .mb(10.)
            .radius(c.soft(10.))
            .fill(c.text.alpha(0.04))
            .child(text(line.join(" · ")).font(SMALL).color(c.muted))
            .child(stats)
            .children(type_bar(c, &m.tokens, &format!("usage-model-types-{i}")))
            .children(note)
            .child(model_chart(c, m, s, show_cost))
    }
}
