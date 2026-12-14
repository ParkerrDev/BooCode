//! Intelligence against one other measurement, drawn as a scatter like the
//! public leaderboard's charts.
use super::chart::{brand, number, unit};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, small},
};
use omarchycode::{Comparison, Ranking, Variant};
use rune::{Color, El, col, el, row, text};

const WIDTH: f32 = 586.;
const HEIGHT: f32 = 186.;
const AXIS: f32 = 38.;
const DOT: f32 = 11.;
const LABEL_W: f32 = 132.;
const TICKS: u8 = 4;

/// The measurement across the bottom. Intelligence is always up the side.
pub(super) fn across(rank: Ranking) -> Ranking {
    if rank == Ranking::Intelligence {
        Ranking::Speed
    } else {
        rank
    }
}

/// The model without its maker, with the effort in place of the brackets.
fn short(name: &str) -> String {
    let plain = name
        .replace(", Default Fallback", "")
        .replace(['(', ')'], "");
    let mut words = plain.split_whitespace();
    let first = words.next().unwrap_or_default();
    let mut rest: Vec<&str> = words.take(8).collect();
    if let Some(version) = first.strip_prefix("GPT-").filter(|v| !v.is_empty()) {
        rest.insert(0, version);
    } else if rest.is_empty() || !matches!(first, "Claude" | "Gemini" | "Grok" | "Qwen") {
        return plain;
    }
    rest.join(" ")
}

#[derive(Clone, Copy)]
struct Span {
    low: f32,
    high: f32,
}

impl Span {
    fn of(values: impl Iterator<Item = f32>) -> Option<Self> {
        let (low, high) = values
            .take(50)
            .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
        if low > high {
            return None;
        }
        let pad = ((high - low) * 0.08).max(0.5);
        Some(Self {
            low: (low - pad).max(0.),
            high: high + pad,
        })
    }

    /// Where a value falls, from 0 at the low end to 1 at the high end.
    fn at(self, value: f32) -> f32 {
        let size = self.high - self.low;
        if size <= 0. {
            0.5
        } else {
            ((value - self.low) / size).clamp(0., 1.)
        }
    }

    fn tick(self, step: u8) -> f32 {
        self.low + (self.high - self.low) * f32::from(step) / f32::from(TICKS)
    }
}

fn tick_label(value: f32) -> String {
    if value >= 100. {
        format!("{value:.0}")
    } else if value >= 10. {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    }
}

impl Studio {
    pub(super) fn view_switch(&self) -> El {
        let c = self.data.colors;
        let pick = |key: &'static str, label: &'static str, icon: Icon, map: bool| {
            let on = self.selector.map == map;
            small(
                key,
                label,
                icon,
                c,
                Action::Pick(crate::picker::Input::Map(map)),
            )
            .fill(if on { c.tint } else { Color::TRANSPARENT })
        };
        row()
            .gap(2.)
            .child(pick("view-ranked", "Ranked list", Icon::Models, false))
            .child(pick("view-map", "Intelligence map", Icon::Scatter, true))
    }

    pub(super) fn map(&self, result: &Comparison) -> El {
        let c = self.data.colors;
        let x = across(self.ranking);
        let points: Vec<(usize, &Variant, f32, f32)> = result
            .variants
            .iter()
            .take(50)
            .enumerate()
            .filter_map(|(i, v)| Some((i, v, number(x, v)?, number(Ranking::Intelligence, v)?)))
            .collect();
        let (Some(xs), Some(ys)) = (
            Span::of(points.iter().map(|p| p.2)),
            Span::of(points.iter().map(|p| p.3)),
        ) else {
            return text("Nothing here has both measurements yet.")
                .font(CAPTION)
                .color(c.muted);
        };
        let mut plot = self.map_grid();
        for (index, v, px, py) in points {
            plot = plot.child(self.point(index, v, xs.at(px), ys.at(py)));
        }
        col()
            .key("model-map")
            .gap(4.)
            .px(6.)
            .child(row().child(self.side_ticks(ys)).child(plot))
            .child(self.bottom_ticks(xs))
            .child(
                text(format!(
                    "Across: {} ({}) · Up: Intelligence ({})",
                    x.label(),
                    unit(x),
                    unit(Ranking::Intelligence)
                ))
                .font(CAPTION)
                .color(c.muted)
                .center(),
            )
    }

    fn map_grid(&self) -> El {
        let c = self.data.colors;
        let line = c.text.alpha(0.07);
        let mut plot = el()
            .key("model-map-plot")
            .w(WIDTH)
            .h(HEIGHT)
            .radius(8.)
            .fill(c.surface)
            .border(1., c.line);
        for step in 1..TICKS {
            let at = f32::from(step) / f32::from(TICKS);
            plot = plot
                .child(
                    el().w(WIDTH)
                        .h(1.)
                        .fill(line)
                        .pin(Some(0.), Some(HEIGHT * at), None, None),
                )
                .child(
                    el().w(1.)
                        .h(HEIGHT)
                        .fill(line)
                        .pin(Some(WIDTH * at), Some(0.), None, None),
                );
        }
        plot
    }

    fn point(&self, index: usize, v: &Variant, across: f32, up: f32) -> El {
        let c = self.data.colors;
        let color = brand(&v.name);
        let selected = self.variant == Some(index);
        let left = (across * (WIDTH - DOT)).max(0.);
        let top = ((1. - up) * (HEIGHT - DOT)).max(0.);
        let flip = left + DOT + 6. + LABEL_W > WIDTH;
        let name = short(&v.name);
        let mark = el()
            .w(DOT)
            .h(DOT)
            .radius(DOT / 2.)
            .fill(color)
            .border(if selected { 2. } else { 0. }, c.text);
        let label = text(name.clone())
            .font(CAPTION)
            .color(if selected { c.text } else { c.text.alpha(0.78) })
            .truncate()
            .max_w(LABEL_W);
        let body = if flip {
            row().gap(6.).center_y().child(label).child(mark)
        } else {
            row().gap(6.).center_y().child(mark).child(label)
        };
        let shift = if flip { LABEL_W + 6. } else { 0. };
        crate::controls::button(
            format!("map-{index}"),
            v.name.clone(),
            c,
            Action::PickVariant(index),
        )
        .px(0.)
        .h(DOT + 4.)
        .help(v.name.clone())
        .child(body)
        .pin(
            Some((left - shift).max(0.)),
            Some((top - 2.).max(0.)),
            None,
            None,
        )
    }

    fn side_ticks(&self, ys: Span) -> El {
        let c = self.data.colors;
        let mut side = el().w(AXIS).h(HEIGHT);
        for step in 0..=TICKS {
            let top = HEIGHT - HEIGHT * f32::from(step) / f32::from(TICKS) - 7.;
            side = side.child(
                text(tick_label(ys.tick(step)))
                    .font(CAPTION)
                    .color(c.muted)
                    .pin(Some(0.), Some(top.clamp(0., HEIGHT - 14.)), None, None),
            );
        }
        side
    }

    fn bottom_ticks(&self, xs: Span) -> El {
        let c = self.data.colors;
        let mut bottom = el().w(WIDTH + AXIS).h(16.);
        for step in 0..=TICKS {
            let left = AXIS + WIDTH * f32::from(step) / f32::from(TICKS) - 12.;
            bottom = bottom.child(
                text(tick_label(xs.tick(step)))
                    .font(CAPTION)
                    .color(c.muted)
                    .pin(
                        Some(left.clamp(AXIS, AXIS + WIDTH - 30.)),
                        Some(0.),
                        None,
                        None,
                    ),
            );
        }
        bottom
    }
}

#[cfg(test)]
mod tests {
    use super::{Span, short};

    #[test]
    fn names_drop_the_maker_and_keep_the_effort() {
        assert_eq!(short("GPT-6.3 Astra (High)"), "6.3 Astra High");
        assert_eq!(
            short("Claude Fable 5.2 (Low, Default Fallback)"),
            "Fable 5.2 Low"
        );
        assert_eq!(short("Grok 4.7 Build Fast"), "4.7 Build Fast");
        assert_eq!(short("Qwen"), "Qwen");
        assert_eq!(short("DeepSeek V5 (High)"), "DeepSeek V5 High");
    }

    #[test]
    fn spans_pad_their_ends_and_clamp_positions() -> Result<(), &'static str> {
        let span = Span::of([10., 20.].into_iter()).ok_or("two values")?;
        assert!(span.low < 10. && span.high > 20.);
        assert!((span.at(15.) - 0.5).abs() < 0.01);
        assert!(span.at(-5.) <= 0. && span.at(500.) >= 1.);
        assert!(Span::of(std::iter::empty()).is_none());
        let flat = Span::of([3., 3.].into_iter()).ok_or("one value")?;
        assert!(flat.high > flat.low);
        Ok(())
    }
}
