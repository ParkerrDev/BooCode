//! Bars of several parts, a part of a character high.
use crate::act::Act;
use crate::draw::{Area, Canvas, Ink, Look, columns};

/// The values of every bar, one list for each part, and what stands below.
pub struct Chart {
    /// The color of a part and its value in every period.
    pub parts: Vec<(u32, Vec<f64>)>,
    pub names: Vec<String>,
    /// The period that is marked.
    pub at: Option<usize>,
    /// How the axis writes a value.
    pub words: fn(f64) -> String,
}

/// Columns for the numbers at the left.
const AXIS: u16 = 7;
const PARTS: u16 = 8;

/// A length on the chart, which is never large.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it is held within the range of the number first"
)]
fn whole(value: f64) -> u16 {
    if value.is_finite() {
        value.round().clamp(0.0, f64::from(u16::MAX)) as u16
    } else {
        0
    }
}

/// Round steps that need at most `most` lines to pass the largest value.
fn step(largest: f64, most: u16) -> f64 {
    let least = largest / f64::from(most.max(1));
    if !least.is_finite() || least <= 0.0 {
        return 1.0;
    }
    let ten = 10_f64.powf(least.log10().floor());
    let steps = [1.0, 2.0, 2.5, 5.0, 10.0].map(|n| n * ten);
    let found = steps.into_iter().find(|s| *s >= least * 0.999);
    found.unwrap_or(ten * 10.0)
}

impl Chart {
    fn count(&self) -> usize {
        self.names.len().min(400)
    }

    /// Periods that share one bar, so that there is room between the bars.
    pub fn joined(&self, wide: u16) -> usize {
        let most = usize::from(wide.saturating_sub(AXIS) / 2).max(1);
        self.count().div_ceil(most).max(1)
    }

    /// What each part has in one bar.
    fn bar(&self, at: usize, joined: usize) -> Vec<(u32, f64)> {
        let from = at.saturating_mul(joined);
        let sum = |all: &[f64]| {
            all.iter()
                .skip(from)
                .take(joined)
                .filter(|v| **v > 0.0)
                .sum()
        };
        self.parts
            .iter()
            .map(|(color, all)| (*color, sum(all)))
            .collect()
    }
}

pub fn draw(canvas: &mut Canvas, area: Area, chart: &Chart, look: &Look) {
    if area.h < 4 || area.w < 16 || chart.count() == 0 {
        return;
    }
    let (axis, plot) = area.left(AXIS);
    let (plot, below) = plot.top(area.h.saturating_sub(1));
    let joined = chart.joined(area.w);
    let bars = chart.count().div_ceil(joined);
    let bars_wide = u16::try_from(bars).unwrap_or(u16::MAX).max(1);
    let slot = plot.w.checked_div(bars_wide).unwrap_or(1).clamp(1, 9);
    let plot = plot.left(slot.saturating_mul(bars_wide)).0;
    let total = |at: usize| chart.bar(at, joined).iter().map(|(_, v)| v).sum::<f64>();
    let largest = (0..bars).map(total).fold(0.0, f64::max);
    let lines = (plot.h / 4).clamp(1, 5);
    let step = step(largest, lines);
    let ticks = whole((largest / step).ceil()).clamp(1, lines.max(1));
    let top = step * f64::from(ticks);
    for tick in 0..=ticks {
        let up = whole(f64::from(tick) / f64::from(ticks) * f64::from(plot.h));
        // The line lies on the last row that ends there.
        let y = plot.h.saturating_sub(up.max(1));
        let line = if tick == 0 { below } else { plot.line(y) };
        let words = if tick == 0 {
            "0".to_owned()
        } else {
            (chart.words)(step * f64::from(tick))
        };
        let number = axis.left(AXIS.saturating_sub(1)).0;
        let number = Area {
            y: if tick == 0 { below.y } else { line.y },
            h: 1,
            ..number
        };
        canvas.put_right(number, &words, Ink::new(look.muted));
        if tick > 0 {
            canvas.put(
                line,
                &"▔".repeat(usize::from(line.w)),
                Ink::new(look.soft(look.line, 60)),
            );
        }
    }
    for at in 0..bars {
        let x = u16::try_from(at).unwrap_or(u16::MAX).saturating_mul(slot);
        let column = plot.left(x).1.left(slot).0;
        if chart.at.and_then(|own| own.checked_div(joined)) == Some(at) {
            canvas.fill(column, look.raised);
        }
        canvas.zone(column, Act::Period(at.saturating_mul(joined)));
        let bar = column.left(slot.saturating_sub(1).max(1)).0;
        stack(canvas, bar, &chart.bar(at, joined), top);
    }
    names(canvas, below.left(plot.w).0, (chart, joined, slot), look);
}

/// One bar. A line that two parts share shows both, one as its ground.
fn stack(canvas: &mut Canvas, bar: Area, parts: &[(u32, f64)], top: f64) {
    let eighths = f64::from(bar.h) * f64::from(PARTS);
    let mut ends: Vec<(u32, u16)> = Vec::new();
    let mut sum = 0.0;
    for (color, value) in parts.iter().filter(|(_, v)| *v > 0.0) {
        sum += value;
        let before = ends.last().map_or(0, |(_, end)| *end);
        let least = if before == 0 { 1 } else { before };
        ends.push((*color, whole(sum / top * eighths).max(least)));
    }
    for up in 0..bar.h {
        let from = up.saturating_mul(PARTS);
        let line = bar.line(bar.h.saturating_sub(up.saturating_add(1)));
        let mut inside = ends.iter().filter(|(_, end)| *end > from);
        let Some((color, end)) = inside.next() else {
            break;
        };
        let part = end.saturating_sub(from).min(PARTS);
        // What fills most of the rest of this line is its ground.
        let rest = part.midpoint(PARTS);
        let mut above = inside.filter(|(_, end)| end.saturating_sub(from) > rest);
        let above = above.next().filter(|_| part < PARTS);
        let mark = match part {
            0 | 1 => "▁",
            2 => "▂",
            3 => "▃",
            4 => "▄",
            5 => "▅",
            6 => "▆",
            7 => "▇",
            _ => "█",
        };
        let ink = Ink::new(*color);
        let ink = above.map_or(ink, |(next, _)| ink.on(*next));
        canvas.put(line, &mark.repeat(usize::from(line.w)), ink);
    }
}

/// Names below the bars, from the newest back, as many as do not touch.
fn names(
    canvas: &mut Canvas,
    line: Area,
    (chart, joined, slot): (&Chart, usize, u16),
    look: &Look,
) {
    let count = chart.count();
    let mut end = line.right();
    let bars = count.div_ceil(joined);
    for at in (0..bars).rev() {
        let last = at
            .saturating_mul(joined)
            .saturating_add(joined.saturating_sub(1));
        let Some(name) = chart.names.get(last.min(count.saturating_sub(1))) else {
            continue;
        };
        let wide = columns(name);
        let from = u16::try_from(at).unwrap_or(u16::MAX).saturating_mul(slot);
        let middle = line
            .x
            .saturating_add(from)
            .saturating_add(slot.saturating_sub(1) / 2);
        let x = middle
            .saturating_sub(wide / 2)
            .min(line.right().saturating_sub(wide));
        if x < line.x || x.saturating_add(wide) > end {
            continue;
        }
        canvas.put(
            line.left(x.saturating_sub(line.x)).1,
            name,
            Ink::new(look.muted),
        );
        end = x.saturating_sub(3);
    }
}
