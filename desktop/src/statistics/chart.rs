//! T3's usage chart: one line per provider over a shaded area, each starting at
//! zero, on four evenly spaced ticks with nice values.
use crate::theme::Colors;
use num_traits::ToPrimitive;
use omarchycode::statistics::Point;
use rune::{Color, El, LineCap, Shape, TextStyle, canvas_with, col, el, row, text};

const HEIGHT: f32 = 224.;
const TOP: f32 = 8.;
const AXIS: f32 = 56.;
const TICKS: f64 = 4.;
const TINY: TextStyle = TextStyle::new(10., 450.);
/// The most periods a range has: 90 days.
const MAX_PERIODS: usize = 90;

pub struct Series<'a> {
    pub name: String,
    pub color: Color,
    pub points: &'a [Point],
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

fn draw_run(mut shape: Shape, run: &[[f32; 2]], bottom: f32, color: Color) -> Shape {
    match run {
        [] => (),
        [[x, y]] => {
            shape = shape.line([*x - 2., *y], [*x + 2., *y], 4., LineCap::Butt, color);
        }
        [first, .., last] => {
            let line = super::curve::smooth(run);
            let mut area = line.clone();
            area.push([last[0], bottom]);
            area.push([first[0], bottom]);
            shape = shape.fill(area, color.alpha(0.12)).stroke(line, 2., color);
        }
    }
    shape
}

type Line = (Color, Vec<Option<f64>>);

fn plot(c: Colors, mut lines: Vec<Line>, top: f64, ticks: Vec<f64>) -> El {
    let grid = c.line.alpha(0.6);
    lines.sort_by(|a, b| sum(&b.1).total_cmp(&sum(&a.1)));
    canvas_with(move |[w, h], _| {
        let mut shape = Shape::new();
        for tick in ticks.iter().take(9) {
            let y = y_at(*tick, top, h);
            shape = shape.line([0., y], [w, y], 1., LineCap::Butt, grid);
        }
        for (color, values) in lines.iter().take(64) {
            let count = values.len().saturating_sub(1).max(1);
            let step = w / count.to_f32().unwrap_or(1.);
            let mut run = Vec::with_capacity(values.len());
            for (i, v) in values.iter().take(MAX_PERIODS).enumerate() {
                if let Some(v) = v {
                    run.push([i.to_f32().unwrap_or(0.) * step, y_at(*v, top, h)]);
                } else {
                    shape = draw_run(shape, &run, h, *color);
                    run.clear();
                }
            }
            shape = draw_run(shape, &run, h, *color);
        }
        shape
    })
    .grow(1.)
    .min_w(0.)
    .h(HEIGHT)
}

fn figure(p: Point, cost: bool) -> String {
    if cost {
        super::price(p)
    } else {
        super::tokens(p.tokens)
    }
}

fn readout(series: &[Series<'_>], i: usize, period: &str, cost: bool) -> String {
    let mut parts = vec![super::period_title(period)];
    let mut total = Point::default();
    for s in series.iter().take(64) {
        let Some(&point) = s.points.get(i) else {
            continue;
        };
        total.add(point);
        if point.active() || series.len() == 1 {
            parts.push(format!("{} {}", s.name, figure(point, cost)));
        }
    }
    if series.len() > 1 {
        parts.push(format!("Total {}", figure(total, cost)));
    }
    parts.join(" · ")
}

/// One hover zone per period, centred on its point, over the plot.
fn zones(c: Colors, series: &[Series<'_>], periods: &[String], cost: bool, key: &str) -> El {
    let last = periods.len().saturating_sub(1);
    let mut strip = row().h(HEIGHT);
    for (i, period) in periods.iter().enumerate().take(MAX_PERIODS) {
        let weight = if last > 0 && (i == 0 || i == last) {
            0.5
        } else {
            1.
        };
        let note = readout(series, i, period, cost);
        strip = strip.child(
            el().key(format!("{key}-{i}"))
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

fn chart_lines(series: &[Series<'_>], cost: bool) -> Vec<Line> {
    series
        .iter()
        .take(64)
        .filter(|s| !cost || s.points.iter().take(MAX_PERIODS).any(|p| p.priced > 0))
        .map(|s| {
            let values = s
                .points
                .iter()
                .take(MAX_PERIODS)
                .map(|p| if cost { p.cost() } else { p.tokens.to_f64() })
                .collect();
            (s.color, values)
        })
        .collect()
}

/// The chart and its axes. `periods` label the bottom edge: first, middle, last.
pub fn chart(
    c: Colors,
    (series, periods): (&[Series<'_>], &[String]),
    cost: bool,
    key: &'static str,
    label: String,
) -> El {
    let (format, min_step): (fn(f64) -> String, f64) = if cost {
        (super::usd, 0.01)
    } else {
        (|v| super::tokens(v.round().to_u64().unwrap_or(0)), 1.)
    };
    let lines = chart_lines(series, cost);
    let peak = lines
        .iter()
        .flat_map(|(_, values)| values.iter().flatten().copied())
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
        .child(plot(c, lines, top, ticks))
        .child(zones(c, series, periods, cost, key).pin(Some(0.), Some(0.), Some(0.), Some(0.)));
    col()
        .key(key)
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

fn sum(values: &[Option<f64>]) -> f64 {
    values.iter().flatten().sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpriced_activity_breaks_the_cost_line_but_keeps_tokens() -> anyhow::Result<()> {
        let missing = Point {
            tokens: 15,
            unpriced: 1,
            ..Point::default()
        };
        let zero = Point {
            tokens: 2,
            priced: 1,
            ..Point::default()
        };
        let paid = Point {
            cost_usd: 1.25,
            ..zero
        };
        let samples = [missing, paid, missing, zero, Point::default()];
        let series = [Series {
            name: "A".into(),
            color: Color::srgb(0),
            points: &samples,
        }];
        let lines = chart_lines(&series, true);
        let (_, values) = lines
            .first()
            .ok_or_else(|| anyhow::anyhow!("missing line"))?;
        assert_eq!(values, &[None, Some(1.25), None, Some(0.), Some(0.)]);
        let at = |i, cost| readout(&series, i, "2026-12-15", cost);
        assert_eq!(at(0, true), "Dec 15 · A Unpriced");
        assert_eq!(at(0, false), "Dec 15 · A 15");
        assert_eq!(at(3, true), "Dec 15 · A $0.00");
        let other = Series {
            name: "B".into(),
            color: Color::srgb(0),
            points: &[missing],
        };
        let both = [
            Series {
                name: "A".into(),
                color: Color::srgb(0),
                points: &[paid],
            },
            other,
        ];
        assert_eq!(
            readout(&both, 0, "2026-12-15", true),
            "Dec 15 · A $1.25 · B Unpriced · Total $1.25 partial"
        );
        Ok(())
    }

    #[test]
    fn ticks_are_nice_and_cover_the_peak() {
        assert_eq!(super::scale(0., 1.), None);
        let (top, ticks) = super::scale(9_100., 1.).unwrap_or_default();
        assert_eq!((top, ticks.len()), (10_000., 5));
        let (top, _) = super::scale(0.03, 0.01).unwrap_or_default();
        assert!((top - 0.03).abs() < 1e-9, "{top}");
    }
}
