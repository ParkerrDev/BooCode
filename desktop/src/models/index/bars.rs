//! The bars themselves: 0 to the next twenty over the best model, a dashed
//! line every twenty, the score inside each bar, and the maker's logo and the
//! model's slanted name under it.
use super::{Step, act};
use crate::{Studio, controls::scroll_x, models::site::creator, theme::Colors};
use num_traits::ToPrimitive;
use omarchycode::Variant;
use rune::{Color, El, LineCap, Shape, StrokeStyle, TextStyle, canvas_with, col, el, row, text};

const PITCH: f32 = 34.;
const BAR: f32 = 26.;
const PLOT: f32 = 132.;
const LOGO: f32 = 14.;
/// The names lean as on the site.
const LEAN: f32 = -std::f32::consts::FRAC_PI_3;
const STEP: f64 = 20.;
const LEFT: f32 = 26.;
/// Room left of the first bar for its slanted name.
const FIRST: f32 = 36.;

/// The checks of a bar whose model nobody outside can use.
pub(super) fn checks(w: f32, h: f32, dark: Color, light: Color) -> El {
    canvas_with(move |[w, h], _| {
        let size = 4.;
        let mut shape = Shape::new().rect([0., 0., w, h], dark);
        for y in 0_u16..64 {
            for x in 0_u16..8 {
                let (left, top) = (f32::from(x) * size, f32::from(y) * size);
                if x % 2 == y % 2 && left < w && top < h {
                    let cell = [left, top, size.min(w - left), size.min(h - top)];
                    shape = shape.rect(cell, light);
                }
            }
        }
        shape
    })
    .w(w)
    .h(h)
}

fn grid(c: Colors, top: f64) -> El {
    let line = c.muted.alpha(0.38);
    canvas_with(move |[w, h], _| {
        let style = StrokeStyle::new()
            .with_cap(LineCap::Butt)
            .with_dash_array([2., 3.]);
        let mut shape = Shape::new();
        for n in 0_u8..8 {
            let value = f64::from(n) * STEP;
            if value > top {
                break;
            }
            let y = h - (value / top).to_f32().unwrap_or(0.) * h;
            let y = y.clamp(0.5, h - 0.5);
            shape = shape.stroke_styled(vec![[0., y], [w, y]], false, 1., style.clone(), line);
        }
        shape
    })
}

/// The value at the top of the chart.
fn ceiling(rows: &[&Variant]) -> f64 {
    let best = rows.iter().filter_map(|v| v.all.intelligence);
    let best = best.fold(STEP, f64::max);
    (best / STEP).ceil() * STEP
}

fn numbers(c: Colors, top: f64) -> El {
    let mut side = el().absolute(0., 0.).w(LEFT).h(PLOT);
    for n in 0_u8..8 {
        let value = f64::from(n) * STEP;
        if value > top {
            break;
        }
        let y = PLOT - (value / top).to_f32().unwrap_or(0.) * PLOT;
        side = side.child(
            row()
                .absolute(0., (y - 6.).clamp(-2., PLOT - 11.))
                .w(LEFT - 6.)
                .justify_end()
                .child(
                    text(format!("{value:.0}"))
                        .font(
                            TextStyle::new(9., 400.)
                                .lh(12.)
                                .family(crate::models::site::SANS),
                        )
                        .color(c.muted),
                ),
        );
    }
    side
}

impl Studio {
    /// How tall the names under the bars are at this size.
    fn names_height(size: f32) -> f32 {
        size * 7.
    }

    pub(super) fn index_chart(&self, rows: &[&Variant]) -> El {
        let c = self.site();
        let state = &self.selector.index;
        let top = ceiling(rows);
        let count = rows.len().to_f32().unwrap_or(0.);
        let height = PLOT + LOGO + 10. + Self::names_height(state.size);
        let mut plot = el()
            .key("index-plot")
            .min_w(count * PITCH + FIRST + 6.)
            .h(height)
            .child(grid(c, top).absolute(0., 0.).w_full().h(PLOT));
        for (at, v) in rows.iter().enumerate() {
            let x = at.to_f32().unwrap_or(0.) * PITCH + FIRST;
            plot = plot.child(self.index_bar(v, top).absolute(x, 0.));
        }
        if rows.is_empty() {
            plot = plot.child(
                row()
                    .absolute(0., PLOT / 2.)
                    .w_full()
                    .center()
                    .child(text("Choose models to compare").color(c.muted)),
            );
        }
        let mut chart = row().w_full().h(height);
        if state.ticks {
            chart = chart.child(el().w(LEFT).h(height).shrink_by(0.).child(numbers(c, top)));
        }
        col()
            .key("index-chart")
            .grow(1.)
            .min_h(0.)
            .gap(6.)
            .fill(c.background)
            .child(self.index_legend(rows))
            .child(chart.child(scroll_x("index-bars").grow(1.).w(0.).h(height).child(plot)))
    }

    fn index_bar(&self, v: &Variant, top: f64) -> El {
        let c = self.site();
        let state = &self.selector.index;
        let score = v.all.intelligence.unwrap_or_default();
        let tall = ((score / top).to_f32().unwrap_or(0.) * PLOT).max(2.);
        let (_, tone) = state.view.paint(v, c.dark());
        let ink = if tone.luminance() > 0.62 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let mut bar = row()
            .absolute(0., PLOT - tall)
            .w(BAR)
            .h(tall)
            .center()
            .clip_corners([3., 3., 0., 0.]);
        bar = if v.closed() {
            let lit = tone.mix(Color::WHITE, 0.28);
            bar.child(checks(BAR, tall, tone, lit).absolute(0., 0.))
        } else {
            bar.fill(tone)
        };
        let number = text(format!("{score:.0}"))
            .font(
                TextStyle::new(10., 450.)
                    .lh(12.)
                    .family(crate::models::site::SANS),
            )
            .color(ink);
        let open = state.open.as_ref() == Some(&v.id);
        let id = v.id.clone();
        let words = format!("{} · {score:.1}", v.name);
        el().key(format!("bar-{}", v.id))
            .w(BAR)
            .h(PLOT + LOGO + 8.)
            .role("button")
            .label(words.clone())
            .help(words)
            .focusable(true)
            .hit()
            .cursor(rune::Cursor::Pointer)
            .hover_brightness(1.12)
            .opacity(if state.open.is_some() && !open {
                0.55
            } else {
                1.
            })
            .on_press(move |s: &mut Self, tx: &mut rune::Tx| {
                s.act(act(Step::Bar(id.clone())), tx);
            })
            .child(bar.child(number))
            .child(
                row()
                    .absolute((BAR - LOGO) / 2., PLOT + 5.)
                    .child(creator(&v.maker).mark(&v.maker, LOGO, c)),
            )
            .child(name(&v.name, state.size, c))
    }
}

/// A name in lines of about fourteen letters, broken between words and after
/// a dash, as the site breaks them.
pub(super) fn lines(words: &str) -> Vec<String> {
    let spaced = words
        .replace(", Default Fallback", "")
        .replace('-', "-\u{1}");
    let mut out: Vec<String> = Vec::new();
    for part in spaced.split([' ', '\u{1}']).take(16) {
        let count = out.len();
        let joined = out
            .last_mut()
            .filter(|l| l.chars().chain(part.chars()).count() < 14);
        if let Some(line) = joined {
            if !line.ends_with('-') {
                line.push(' ');
            }
            line.push_str(part);
        } else if count < 3 {
            out.push(part.to_owned());
        } else {
            break;
        }
    }
    out
}

/// The slanted name, its end under the middle of the bar.
fn name(words: &str, size: f32, c: Colors) -> El {
    let lines = lines(words);
    let count = lines.len().to_f32().unwrap_or(1.);
    let tall = size * 1.12;
    let (w, h) = (size * 9., tall * count);
    let mut block = col()
        .absolute(BAR / 2. - w + 2., PLOT + LOGO + 9. - h / 2. + 2.)
        .w(w)
        .h(h)
        .origin(1., 0.5)
        .rotate(LEAN);
    for line in lines {
        block = block.child(
            row().h(tall).justify_end().child(
                text(line)
                    .font(
                        TextStyle::new(size, 400.)
                            .lh(tall)
                            .family(crate::models::site::SANS),
                    )
                    .color(c.text),
            ),
        );
    }
    block
}
