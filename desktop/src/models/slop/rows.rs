//! The site's bar charts: tokens or cost, one bar per effort, by model.
use super::{
    Chart, FAINT, WORD, colors,
    palette::{Line, level},
};
use crate::{Studio, controls::scroll, models::site::creator};
use num_traits::ToPrimitive;
use omarchycode::Variant;
use rune::{El, col, el, row, text};

impl Studio {
    pub(super) fn slop_rows(&self, shown: &[&Line<'_>]) -> El {
        let state = &self.selector.slop;
        let chart = state.chart;
        let value = |v: &Variant| chart.value(state.task(v));
        let kept = |v: &&&Variant| !state.without.contains(level(v)) && value(v).is_some();
        let most = shown
            .iter()
            .flat_map(|l| l.efforts.iter().filter(kept))
            .filter_map(|v| value(v))
            .fold(0., f64::max);
        let mut list = scroll("slop-rows").gap(7.).pr(6.);
        for line in shown {
            let rows: Vec<(&Variant, f64)> = line
                .efforts
                .iter()
                .filter(kept)
                .filter_map(|v| Some((*v, value(v)?)))
                .collect();
            if !rows.is_empty() {
                list = list.child(self.slop_group(line, &rows, most, chart));
            }
        }
        list
    }

    fn slop_group(&self, line: &Line<'_>, rows: &[(&Variant, f64)], most: f64, chart: Chart) -> El {
        let c = colors(self.data.colors);
        let tone = line.color(c.dark());
        let mut bars = col().grow(1.).min_w(0.).gap(1.);
        for (v, value) in rows {
            let part = (value / most.max(f64::MIN_POSITIVE)).to_f32().unwrap_or(0.);
            let effort = if v.effort().is_empty() {
                "default"
            } else {
                v.effort()
            };
            bars = bars.child(
                row()
                    .key(format!("slop-row-{}", v.id))
                    .h(15.)
                    .center_y()
                    .gap(8.)
                    .help(format!("{} · {}", v.name, chart.say(*value)))
                    .child(
                        text(effort.to_lowercase())
                            .font(FAINT)
                            .color(c.muted)
                            .w(52.)
                            .truncate(),
                    )
                    .child(
                        el().h(8.)
                            .radius(1.5)
                            .w((part * 330.).max(2.))
                            .fill(tone.alpha(0.88)),
                    )
                    .child(text(chart.say(*value)).font(FAINT).color(c.text)),
            );
        }
        row()
            .child(
                row()
                    .w(134.)
                    .h(16.)
                    .gap(6.)
                    .center_y()
                    .child(creator(line.maker).mark(line.maker, 12., c))
                    .child(text(line.name.clone()).font(WORD).color(tone).truncate()),
            )
            .child(bars)
    }
}
