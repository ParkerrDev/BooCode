//! Cost or time against intelligence: one line per model through its efforts,
//! its name at the right with a thread to its best point.
use super::{
    Chart, FAINT, Step, WORD, act, colors,
    palette::{Line, level},
};
use crate::{Studio, controls::scroll_x, models::site::creator, theme::Colors};
use num_traits::ToPrimitive;
use omarchycode::Variant;
use rune::{Color, El, LineCap, Shape, StrokeStyle, canvas_with, col, el, row, text};

const LEFT: f32 = 26.;
const WIDE: f32 = 520.;
const TALL: f32 = 224.;
/// Room over the highest point.
const HEAD: f32 = 8.;
const NAMES: f32 = 128.;
const GAP: f32 = 17.;

/// One measured point, in the chart's own units.
struct Dot<'a> {
    v: &'a Variant,
    x: f32,
    y: f32,
    cost: f64,
    score: f64,
}

struct Track<'a> {
    line: &'a Line<'a>,
    dots: Vec<Dot<'a>>,
}

/// Where values land on the page.
#[derive(Clone, Copy)]
struct Scale {
    low: f64,
    high: f64,
    top: f64,
    linear: bool,
}

impl Scale {
    fn fit(values: &[(f64, f64)], linear: bool) -> Self {
        let xs = values.iter().map(|v| v.0);
        let high = xs.clone().fold(0., f64::max).max(0.01);
        let low = xs.fold(f64::INFINITY, f64::min).min(high);
        let best = values.iter().map(|v| v.1).fold(20., f64::max);
        Self {
            low: if linear { 0. } else { low / 1.4 },
            high: if linear { high * 1.05 } else { high * 1.4 },
            top: (best / 20.).ceil() * 20.,
            linear,
        }
    }

    fn x(self, value: f64) -> f32 {
        let part = if self.linear {
            value / self.high
        } else {
            (value / self.low).ln() / (self.high / self.low).ln()
        };
        part.clamp(0., 1.).to_f32().unwrap_or(0.) * WIDE
    }

    fn y(self, score: f64) -> f32 {
        let part = (score / self.top).clamp(0., 1.).to_f32().unwrap_or(0.);
        HEAD + (1. - part) * (TALL - HEAD)
    }

    /// Round values along the bottom.
    fn ticks(self) -> Vec<f64> {
        let mut out = Vec::new();
        if self.linear {
            let step = self.high / 6.;
            let size = 10_f64.powf(step.log10().floor());
            let nice = [1., 2., 5., 10.].into_iter().find(|n| n * size >= step);
            let step = nice.unwrap_or(10.) * size;
            for n in 0_u8..12 {
                let value = f64::from(n) * step;
                if value <= self.high {
                    out.push(value);
                }
            }
            return out;
        }
        let wide = (self.high / self.low).log10() > 3.2;
        for power in -4_i32..10 {
            let size = 10_f64.powi(power);
            for n in if wide { &[1.][..] } else { &[1., 2., 5.][..] } {
                let value = n * size;
                if value > self.low && value < self.high {
                    out.push(value);
                }
            }
        }
        out
    }
}

/// The points no other one beats on both sides.
fn frontier(tracks: &[Track<'_>]) -> Vec<[f32; 2]> {
    let mut all: Vec<&Dot<'_>> = tracks.iter().flat_map(|t| &t.dots).collect();
    all.sort_by(|a, b| a.cost.total_cmp(&b.cost));
    let mut best = f64::NEG_INFINITY;
    let mut out = Vec::new();
    for dot in all {
        if dot.score > best {
            best = dot.score;
            out.push([dot.x, dot.y]);
        }
    }
    out
}

/// Names set apart so none covers another, in the order of their points.
fn spread(mut wanted: Vec<(usize, f32)>) -> Vec<(usize, f32)> {
    wanted.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut floor = 6.;
    for (_, y) in &mut wanted {
        *y = y.max(floor);
        floor = *y + GAP;
    }
    let mut ceiling = TALL;
    for (_, y) in wanted.iter_mut().rev() {
        *y = y.min(ceiling);
        ceiling = *y - GAP;
    }
    wanted
}

impl Studio {
    fn slop_tracks<'a>(&self, shown: &[&'a Line<'a>]) -> (Vec<Track<'a>>, Scale) {
        let state = &self.selector.slop;
        let point = |v: &Variant| {
            let task = state.task(v);
            let cost = state.chart.value(task).filter(|n| *n > 0.)?;
            Some((cost, task.intelligence?))
        };
        let kept = |v: &&&'a Variant| !state.without.contains(level(v));
        let values: Vec<(f64, f64)> = shown
            .iter()
            .flat_map(|l| l.efforts.iter().filter(kept))
            .filter_map(|v| point(v))
            .collect();
        let scale = Scale::fit(&values, state.scale == super::Scale::Linear);
        let tracks = shown.iter().map(|line| Track {
            line,
            dots: line
                .efforts
                .iter()
                .filter(kept)
                .filter_map(|v| {
                    let (cost, score) = point(v)?;
                    let (x, y) = (scale.x(cost), scale.y(score));
                    Some(Dot {
                        v,
                        x,
                        y,
                        cost,
                        score,
                    })
                })
                .collect(),
        });
        (tracks.filter(|t| !t.dots.is_empty()).collect(), scale)
    }

    pub(super) fn slop_scatter(&self, shown: &[&Line<'_>]) -> El {
        let c = colors(self.data.colors);
        let state = &self.selector.slop;
        let (tracks, scale) = self.slop_tracks(shown);
        let names = spread(
            tracks
                .iter()
                .enumerate()
                .filter_map(|(i, t)| Some((i, t.dots.last()?.y)))
                .collect(),
        );
        let mut plot = el()
            .w(LEFT + WIDE + NAMES + 20.)
            .h(TALL + 34.)
            .child(
                axis(scale, state.chart, c)
                    .absolute(0., 0.)
                    .w(LEFT + WIDE)
                    .h(TALL + 34.),
            )
            .child(
                threads(&tracks, &names, state.pareto, c)
                    .absolute(LEFT, 0.)
                    .w(WIDE + 20.)
                    .h(TALL + 1.),
            );
        for track in &tracks {
            for dot in &track.dots {
                plot = plot.child(self.slop_dot(track.line, dot));
            }
        }
        for (i, y) in names {
            if let Some(track) = tracks.get(i) {
                plot = plot.child(name(track.line, y, c));
            }
        }
        if tracks.is_empty() {
            plot = plot.child(
                row()
                    .absolute(0., TALL / 2.)
                    .w(LEFT + WIDE)
                    .center()
                    .child(text("Choose a model").font(WORD).color(c.muted)),
            );
        }
        col()
            .grow(1.)
            .min_h(0.)
            .child(scroll_x("slop-plot").w_full().h(TALL + 34.).child(plot))
    }

    /// One measurement. Pointing at it names it; a click keeps it named.
    fn slop_dot(&self, line: &Line<'_>, dot: &Dot<'_>) -> El {
        let c = colors(self.data.colors);
        let state = &self.selector.slop;
        let id = dot.v.id.clone();
        let words = format!(
            "{} · {:.1} · {}",
            dot.v.name,
            dot.score,
            state.chart.say(dot.cost)
        );
        let kept = state.point.as_ref() == Some(&id);
        let mut spot = row()
            .key(format!("slop-{id}"))
            .absolute(LEFT + dot.x - 7., dot.y - 7.)
            .w(14.)
            .h(14.)
            .center()
            .role("button")
            .label(words.clone())
            .help(words.clone())
            .focusable(true)
            .hit()
            .hover_scale(1.35)
            .cursor(rune::Cursor::Pointer)
            .on_press(move |s: &mut Self, tx: &mut rune::Tx| {
                s.act(act(Step::Point(id.clone())), tx);
            })
            .child(
                el().w(8.)
                    .h(8.)
                    .radius(4.)
                    .fill(line.color(c.dark()))
                    .border(1.5, c.background),
            );
        if kept {
            let right = dot.x > WIDE * 0.55;
            let label = row()
                .absolute(if right { -188. } else { 14. }, -24.)
                .w(200.)
                .child(
                    c.popover(row().px(6.).py(3.))
                        .radius(4.)
                        .child(text(words).font(FAINT).color(c.text)),
                );
            spot = spot.child(if right { label.justify_end() } else { label });
        }
        spot
    }
}

fn name(line: &Line<'_>, y: f32, c: Colors) -> El {
    row()
        .absolute(LEFT + WIDE + 22., y - 8.)
        .w(NAMES)
        .h(16.)
        .gap(5.)
        .center_y()
        .child(creator(line.maker).mark(line.maker, 12., c))
        .child(
            text(line.name.clone())
                .font(WORD)
                .color(line.color(c.dark()))
                .truncate(),
        )
}

/// The dashed levels, the bottom line and the round values under it.
fn axis(scale: Scale, chart: Chart, c: Colors) -> El {
    let faint = c.muted.alpha(0.75);
    let line = c.line;
    let ticks = scale.ticks();
    let marks: Vec<f32> = ticks.iter().map(|t| scale.x(*t)).collect();
    let levels: Vec<f64> = (0_u8..6)
        .map(|n| f64::from(n) * 20.)
        .filter(|v| *v <= scale.top)
        .collect();
    let heights: Vec<f32> = levels.iter().map(|v| scale.y(*v)).collect();
    let rules = canvas_with(move |[w, _], _| {
        let style = StrokeStyle::new()
            .with_cap(LineCap::Butt)
            .with_dash_array([2., 4.]);
        let mut shape = Shape::new();
        for y in heights.iter().skip(1) {
            shape = shape.stroke_styled(vec![[LEFT, *y], [w, *y]], false, 1., style.clone(), line);
        }
        shape = shape.line([LEFT, TALL], [w, TALL], 1., LineCap::Butt, line);
        for x in &marks {
            let x = LEFT + x;
            shape = shape.line([x, TALL], [x, TALL + 4.], 1., LineCap::Butt, line);
        }
        shape
    });
    let mut all = el().child(rules.absolute(0., 0.).w_full().h_full());
    for v in levels {
        all = all.child(
            row()
                .absolute(0., (scale.y(v) - 7.).max(0.))
                .w(LEFT - 8.)
                .justify_end()
                .child(text(format!("{v:.0}")).font(FAINT).color(faint)),
        );
    }
    let mut free = f32::NEG_INFINITY;
    for value in ticks {
        let x = scale.x(value);
        if x < free {
            continue;
        }
        free = x + 40.;
        all = all.child(
            row()
                .absolute(LEFT + x - 25., TALL + 5.)
                .w(50.)
                .center()
                .child(text(tick(chart, value)).font(FAINT).color(faint)),
        );
    }
    all.child(under(scale, chart, c))
}

/// What the bottom of the chart measures.
fn under(scale: Scale, chart: Chart, c: Colors) -> El {
    let how = if scale.linear { "" } else { ", log scale" };
    let about = match chart {
        Chart::Time => format!("Time per task (lower is better{how})"),
        _ => format!("Cost per task (USD{how})"),
    };
    row()
        .absolute(LEFT, TALL + 19.)
        .w(WIDE)
        .center()
        .child(text(about).font(FAINT).color(c.muted))
}

fn tick(chart: Chart, value: f64) -> String {
    if chart == Chart::Time {
        return chart.say(value);
    }
    let words = format!("{value:.3}");
    let words = words.trim_end_matches('0').trim_end_matches('.');
    format!("${words}")
}

/// The lines through the points, and the threads to their names.
fn threads(tracks: &[Track<'_>], names: &[(usize, f32)], pareto: bool, c: Colors) -> El {
    let dark = c.dark();
    let lines: Vec<(Vec<[f32; 2]>, Color)> = tracks
        .iter()
        .map(|t| {
            let points = t.dots.iter().map(|d| [d.x, d.y]).collect();
            (points, t.line.color(dark))
        })
        .collect();
    let leads: Vec<([f32; 2], f32, Color)> = names
        .iter()
        .filter_map(|(i, y)| {
            let track = tracks.get(*i)?;
            let last = track.dots.last()?;
            let color = track.line.color(dark).alpha(0.28);
            Some(([last.x + 6., last.y], *y, color))
        })
        .collect();
    let edge = if pareto { frontier(tracks) } else { Vec::new() };
    let mark = c.accent;
    canvas_with(move |[w, _], _| {
        let mut shape = Shape::new();
        for (from, y, color) in &leads {
            shape = shape.line(*from, [w - 2., *y], 1., LineCap::Butt, *color);
        }
        if edge.len() > 1 {
            let style = StrokeStyle::new()
                .with_cap(LineCap::Butt)
                .with_dash_array([5., 4.]);
            shape = shape.stroke_styled(edge.clone(), false, 1.5, style.clone(), mark);
        }
        for (points, color) in &lines {
            let soft = if edge.len() > 1 {
                color.alpha(0.45)
            } else {
                *color
            };
            if points.len() > 1 {
                shape = shape.stroke(points.clone(), 1.75, soft);
            }
        }
        shape
    })
}

#[cfg(test)]
mod tests {
    use super::{GAP, Scale, spread};

    #[test]
    fn names_never_cover_each_other_and_stay_in_the_chart() {
        let placed = spread(vec![(0, 20.), (1, 22.), (2, 21.), (3, 223.), (4, 224.)]);
        for pair in placed.windows(2) {
            if let [a, b] = pair {
                assert!(b.1 - a.1 >= GAP - 0.01, "{placed:?}");
            }
        }
        assert!(placed.iter().all(|p| p.1 <= super::TALL));
        assert_eq!(placed.first().map(|p| p.0), Some(0));
    }

    #[test]
    fn both_scales_keep_order_and_give_round_values() {
        for linear in [true, false] {
            let scale = Scale::fit(&[(0.02, 12.), (3., 40.), (30., 62.)], linear);
            assert!(scale.x(0.02) < scale.x(3.) && scale.x(3.) < scale.x(30.));
            assert!(scale.y(62.) < scale.y(12.));
            assert!(scale.ticks().len() > 2, "{:?}", scale.ticks());
        }
    }
}
