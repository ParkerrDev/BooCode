//! T3's usage chart: one line per provider over a shaded area, each starting at
//! zero, on four evenly spaced ticks with nice values.
use crate::theme::Colors;
use num_traits::ToPrimitive;
use rune::{Color, El, LineCap, Shape, TextStyle, canvas_with, col, el, row, text};

const HEIGHT: f32 = 224.;
const TOP: f32 = 8.;
const AXIS: f32 = 56.;
const TICKS: f64 = 4.;
const TINY: TextStyle = TextStyle::new(10., 450.);
/// The most periods a range has: 90 days.
const MAX_PERIODS: usize = 90;

pub struct Series {
    pub name: String,
    pub color: Color,
    pub values: Vec<f64>,
}

/// The highest tick and the tick values, or `None` when there is nothing to scale.
pub fn scale(peak: f64, min_step: f64) -> Option<(f64, Vec<f64>)> {
    if !peak.is_finite() || peak <= 0. {
        return None;
    }
    let raw = (peak / TICKS).max(min_step);
    let magnitude = 10_f64.powf(raw.log10().floor());
    let step = [1., 2., 2.5, 5., 10.]
        .into_iter()
        .map(|n| n * magnitude)
        .find(|s| *s >= raw * (1. - 1e-9))
        .unwrap_or(10. * magnitude);
    let top = (peak / step).ceil().max(1.) * step;
    let ticks = (0..=8)
        .map(|i| f64::from(i) * step)
        .take_while(|t| *t <= top * (1. + 1e-9))
        .collect();
    Some((top, ticks))
}

fn y_at(value: f64, top: f64, height: f32) -> f32 {
    let share = (value / top).clamp(0., 1.).to_f32().unwrap_or(0.);
    TOP + (1. - share) * (height - TOP)
}

fn plot(c: Colors, series: &[Series], top: f64, ticks: Vec<f64>) -> El {
    let grid = c.line.alpha(0.6);
    // Larger lines first, as T3 draws them, so a small provider stays on top.
    let mut lines: Vec<(Color, Vec<f64>)> =
        series.iter().map(|s| (s.color, s.values.clone())).collect();
    lines.sort_by(|a, b| sum(&b.1).total_cmp(&sum(&a.1)));
    canvas_with(move |[w, h], _| {
        let mut shape = Shape::new();
        for tick in &ticks {
            let y = y_at(*tick, top, h);
            shape = shape.line([0., y], [w, y], 1., LineCap::Butt, grid);
        }
        for (color, values) in &lines {
            let count = values.len().saturating_sub(1).max(1);
            let step = w / count.to_f32().unwrap_or(1.);
            let points: Vec<[f32; 2]> = values
                .iter()
                .enumerate()
                .map(|(i, v)| [i.to_f32().unwrap_or(0.) * step, y_at(*v, top, h)])
                .collect();
            let line = super::curve::smooth(&points);
            let mut area = line.clone();
            area.push([w, h]);
            area.push([0., h]);
            shape = shape.fill(area, color.alpha(0.12)).stroke(line, 2., *color);
        }
        shape
    })
    .grow(1.)
    .min_w(0.)
    .h(HEIGHT)
}

/// What one period's hover shows, as T3's chart tooltip: each provider's
/// value, then the total.
fn readout(series: &[Series], i: usize, period: &str, format: fn(f64) -> String) -> String {
    let mut parts = vec![super::period_title(period)];
    let mut total = 0.;
    for s in series {
        let value = s.values.get(i).copied().unwrap_or_default();
        total += value;
        parts.push(format!("{} {}", s.name, format(value)));
    }
    parts.push(format!("Total {}", format(total)));
    parts.join(" · ")
}

/// One hover zone per period, centred on its point, over the plot.
fn zones(c: Colors, series: &[Series], periods: &[String], format: fn(f64) -> String) -> El {
    let last = periods.len().saturating_sub(1);
    let mut strip = row().h(HEIGHT);
    for (i, period) in periods.iter().enumerate().take(MAX_PERIODS) {
        let weight = if last > 0 && (i == 0 || i == last) {
            0.5
        } else {
            1.
        };
        let note = readout(series, i, period, format);
        strip = strip.child(
            el().key(format!("usage-chart-{i}"))
                .grow(weight)
                .min_w(0.)
                .h(HEIGHT)
                .label(note.clone())
                .help(note)
                .hover(c.text.alpha(0.05)),
        );
    }
    strip
}

fn axis(c: Colors, top: f64, ticks: &[f64], format: fn(f64) -> String) -> El {
    let mut labels = el().w(AXIS).h(HEIGHT);
    for tick in ticks.iter().take(9) {
        let label = if *tick <= 0. {
            "0".into()
        } else {
            format(*tick)
        };
        let y = y_at(*tick, top, HEIGHT) - 6.;
        labels = labels.child(text(label).font(TINY).color(c.muted).pin(
            None,
            Some(y),
            Some(0.),
            None,
        ));
    }
    labels
}

/// The chart and its axes. `periods` label the bottom edge: first, middle, last.
pub fn chart(
    c: Colors,
    (series, periods): (Vec<Series>, &[String]),
    (format, min_step): (fn(f64) -> String, f64),
    label: String,
) -> El {
    let peak = series
        .iter()
        .flat_map(|s| s.values.iter().copied())
        .fold(0., f64::max);
    let (top, ticks, labeled) = scale(peak, min_step).map_or_else(
        || (TICKS, vec![0., 1., 2., 3., 4.], false),
        |(top, ticks)| (top, ticks, true),
    );
    let side = if labeled {
        axis(c, top, &ticks, format)
    } else {
        el().w(AXIS).h(HEIGHT)
    };
    let edge = |i: usize| {
        let name = periods.get(i).map(|p| super::period_label(p));
        text(name.unwrap_or_default().to_uppercase())
            .font(TINY)
            .color(c.muted)
    };
    let last = periods.len().saturating_sub(1);
    let area = el()
        .grow(1.)
        .min_w(0.)
        .h(HEIGHT)
        .child(plot(c, &series, top, ticks))
        .child(zones(c, &series, periods, format).pin(Some(0.), Some(0.), Some(0.), Some(0.)));
    col()
        .key("usage-chart")
        .role("img")
        .label(label)
        .gap(4.)
        .child(row().gap(8.).child(side).child(area))
        .child(
            row()
                .pl(AXIS + 8.)
                .child(edge(0))
                .child(el().grow(1.))
                .child(edge(last / 2))
                .child(el().grow(1.))
                .child(edge(last)),
        )
}

fn sum(values: &[f64]) -> f64 {
    values.iter().sum()
}

#[cfg(test)]
mod tests {
    #[test]
    fn ticks_are_nice_and_cover_the_peak() {
        assert_eq!(super::scale(0., 1.), None);
        let (top, ticks) = super::scale(9_100., 1.).unwrap_or_default();
        assert_eq!((top, ticks.len()), (10_000., 5));
        let (top, _) = super::scale(0.03, 0.01).unwrap_or_default();
        assert!((top - 0.03).abs() < 1e-9, "{top}");
    }
}
