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

pub struct Series {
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

fn plot(c: Colors, series: Vec<Series>, top: f64, ticks: Vec<f64>) -> El {
    let grid = c.line.alpha(0.6);
    canvas_with(move |[w, h], _| {
        let mut shape = Shape::new();
        for tick in &ticks {
            let y = y_at(*tick, top, h);
            shape = shape.line([0., y], [w, y], 1., LineCap::Butt, grid);
        }
        for line in &series {
            let count = line.values.len().saturating_sub(1).max(1);
            let step = w / count.to_f32().unwrap_or(1.);
            let points: Vec<[f32; 2]> = line
                .values
                .iter()
                .enumerate()
                .map(|(i, v)| [i.to_f32().unwrap_or(0.) * step, y_at(*v, top, h)])
                .collect();
            let mut area = points.clone();
            area.push([w, h]);
            area.push([0., h]);
            shape = shape
                .fill(area, line.color.alpha(0.12))
                .stroke(points, 2., line.color);
        }
        shape
    })
    .grow(1.)
    .min_w(0.)
    .h(HEIGHT)
}

fn axis(c: Colors, top: f64, ticks: &[f64], format: fn(f64) -> String) -> El {
    let mut labels = el().w(AXIS).h(HEIGHT);
    for tick in ticks.iter().take(9) {
        let label = if *tick <= 0. { "0".into() } else { format(*tick) };
        let y = y_at(*tick, top, HEIGHT) - 6.;
        labels = labels.child(
            text(label)
                .font(TINY)
                .color(c.muted)
                .pin(None, Some(y), Some(0.), None),
        );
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
    col()
        .key("usage-chart")
        .role("img")
        .label(label)
        .gap(4.)
        .child(
            row()
                .gap(8.)
                .child(side)
                .child(plot(c, series, top, ticks)),
        )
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
