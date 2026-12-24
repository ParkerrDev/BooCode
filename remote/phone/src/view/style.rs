//! T3 Code's colours and sizes for a phone, and the parts every page uses.
use super::{Icon, apple::Item, marks};
use crate::{State, aside::Look, native::Native};
use rune::{
    BackdropBlur, Color, Cx, Cycle, El, Shadow, TextEdit, TextStyle, Tx, el, row, text, text_input,
};

#[derive(Clone, Copy)]
pub struct Style<'a> {
    /// Apple's own controls, on the systems that have them.
    pub native: Option<&'a Native>,
    pub dark: bool,
    pub screen: Color,
    pub group: Color,
    pub card: Color,
    pub text: Color,
    pub muted: Color,
    pub line: Color,
    pub blue: Color,
    pub ink: Color,
    pub on_ink: Color,
    pub warn: Color,
    pub danger: Color,
    pub danger_bg: Color,
    pub good: Color,
    pub bubble: Color,
    pub composer: Color,
    pub glass: Color,
    pub shade: Color,
    pub track: Color,
    scale: f32,
}

const PULSE: [(f32, f32); 3] = [(0., 1.), (0.5, 0.3), (1., 1.)];

impl<'a> Style<'a> {
    pub fn new(cx: &Cx<State>, state: &'a State) -> Self {
        let dark = match state.aside.look {
            Look::System => cx.system_dark(),
            Look::Light => false,
            Look::Dark => true,
        };
        Self {
            native: state.native.on().then_some(&state.native),
            ..Self::of(dark, cx.system_text_scale().clamp(0.9, 1.4))
        }
    }

    fn of(dark: bool, scale: f32) -> Self {
        let pick = |light: u32, night: u32| Color::srgb(if dark { night } else { light });
        Self {
            native: None,
            dark,
            screen: pick(0x00fc_fcfc, 0x000a_0a0a),
            group: pick(0x00f4_f4f5, 0x001a_1b1b),
            card: pick(0x00ff_ffff, 0x0011_1111),
            text: pick(0x0027_272a, 0x00f5_f5f5),
            muted: pick(0x006f_6f79, 0x0083_8383),
            line: pick(0x00e4_e4e7, 0x0024_2424),
            blue: pick(0x001b_4ed8, 0x0034_6bf1),
            ink: pick(0x0018_181b, 0x00f5_f5f5),
            on_ink: pick(0x00fc_fcfc, 0x000a_0a0a),
            warn: pick(0x00bb_4d00, 0x00ff_b900),
            danger: pick(0x00c1_0007, 0x00ff_6467),
            danger_bg: pick(0x00fc_ebec, 0x0030_1214),
            good: pick(0x0000_8a5a, 0x0034_d399),
            bubble: pick(0x00ef_eff1, 0x001c_1c1d),
            composer: pick(0x00f4_f4f5, 0x001a_1b1b).alpha(0.94),
            glass: pick(0x00ff_ffff, 0x001e_1e1f).alpha(0.74),
            shade: Color::BLACK.alpha(if dark { 0.48 } else { 0.22 }),
            track: pick(0x00e1_e1e3, 0x002c_2d2e),
            scale,
        }
    }
}

impl Style<'_> {
    /// Text of a size, on lines as high as T3 Code's.
    pub fn font(&self, size: f32, weight: f32) -> TextStyle {
        let line = match size {
            ..=11. => 14.,
            ..=12. => 16.,
            ..=13. => 17.,
            ..=14. => 19.,
            ..=16. => 22.,
            ..=18. => 23.,
            ..=21. => 28.,
            ..=26. => 32.,
            _ => 36.,
        };
        TextStyle::new(size * self.scale, weight).lh(line * self.scale)
    }

    pub fn words(&self, words: impl Into<String>, size: f32, weight: f32) -> El {
        text(words.into())
            .font(self.font(size, weight))
            .color(self.text)
    }

    /// One muted line.
    pub fn small(&self, words: impl Into<String>) -> El {
        text(words.into())
            .font(self.font(14., 400.))
            .color(self.muted)
    }

    pub fn note(&self, words: impl Into<String>) -> El {
        self.small(words).w_full().wrap_anywhere()
    }

    /// A clear sheet with what is behind it blurred.
    pub fn frost(&self, surface: El, radius: f32) -> El {
        surface
            .backdrop_blur(BackdropBlur::new(16.).saturate(1.2))
            .fill(self.glass)
            .radius(radius)
            .border(0.5, self.line)
            .box_shadow(Shadow {
                y: 4.,
                blur: 18.,
                color: Color::BLACK.alpha(if self.dark { 0.4 } else { 0.08 }),
                ..Shadow::default()
            })
    }

    /// A round glass button.
    pub fn round(
        &self,
        key: &str,
        label: &str,
        icon: Icon,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        self.frost(self.press(key, label, action), 22.)
            .w(44.)
            .h(44.)
            .center()
            .child(icon.draw(20., self.text))
    }

    /// Something to tap. It does nothing while the phone waits for an answer.
    #[expect(clippy::unused_self, reason = "reads like the other parts")]
    pub fn press(
        &self,
        key: impl Into<String>,
        label: &str,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        el().key(key.into())
            .role("button")
            .label(label.to_owned())
            .press_scale(0.97)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if !s.busy {
                    tx.blur();
                    action(s, tx);
                }
            })
    }

    pub fn button(
        &self,
        key: impl Into<String>,
        name: &str,
        main: bool,
        action: impl Fn(&mut State) + 'static,
    ) -> El {
        self.button_tx(key, name, main, move |s, _| action(s))
    }

    pub fn button_tx(
        &self,
        key: impl Into<String>,
        name: &str,
        main: bool,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let (fill, ink) = if main {
            (self.ink, self.on_ink)
        } else {
            (self.group, self.text)
        };
        self.press(key, name, action)
            .min_h(38.)
            .px(14.)
            .center()
            .radius(19.)
            .fill(fill)
            .child(
                text(name.to_owned())
                    .font(self.font(14., 500.))
                    .color(ink)
                    .max_lines(1),
            )
    }

    /// The one thing a page is for, as wide as the page.
    pub fn wide(
        &self,
        key: &str,
        name: &str,
        main: bool,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        if self.native.is_some() {
            let item = Item::new(key, name, action)
                .titled()
                .with("wide", true)
                .with("style", if main { "prominent" } else { "gray" });
            return self.single(&format!("wide/{key}"), 50., item);
        }
        self.button_tx(key, name, main, action)
            .w_full()
            .min_h(50.)
            .radius(16.)
    }

    pub fn field(&self, edit: &TextEdit, key: &str, label: &str) -> El {
        text_input(edit, self.font(16., 400.))
            .key(key.to_owned())
            .label(label.to_owned())
            .color(self.text)
            .placeholder(label.to_owned(), self.muted)
            .padding(13.)
            .radius(14.)
            .fill(self.group)
    }

    /// A rounded gray card of rows.
    pub fn group(&self, rows: impl IntoIterator<Item = El>) -> El {
        rune::col()
            .w_full()
            .radius(24.)
            .fill(self.group)
            .children(rows)
    }

    /// The name over a group.
    pub fn heading(&self, name: &str) -> El {
        self.small(name.to_owned()).pl(8.).pt(18.).pb(8.)
    }

    /// A choice of a few, with the chosen one raised.
    pub fn segments<T: Copy + PartialEq + 'static>(
        &self,
        key: &str,
        all: &[(T, &'static str)],
        now: T,
        pick: impl Fn(&mut State, T, &mut Tx) + Copy + 'static,
    ) -> El {
        if self.native.is_some() {
            let items: Vec<Item> = all
                .iter()
                .map(|(value, name)| {
                    let value = *value;
                    let key = format!("{key}-{}", name.to_lowercase());
                    Item::new(key, *name, move |s, tx| pick(s, value, tx))
                        .always()
                        .when("ticked", value == now)
                })
                .collect();
            return self.together(("segments", &format!("segments/{key}")), 36., &items);
        }
        let mut bar = row()
            .w_full()
            .h(36.)
            .padding(2.)
            .radius(18.)
            .fill(self.track);
        for (value, name) in all {
            let (value, on) = (*value, *value == now);
            let mut item = self
                .press(
                    format!("{key}-{}", name.to_lowercase()),
                    name,
                    move |s, tx| {
                        tx.haptic(rune::Haptic::Selection);
                        pick(s, value, tx);
                    },
                )
                .grow(1.)
                .flex_basis(0.)
                .h_full()
                .center()
                .radius(16.)
                .child(
                    text(*name)
                        .font(self.font(14., if on { 600. } else { 400. }))
                        .color(if on { self.text } else { self.muted }),
                );
            if on {
                item = item.fill(if self.dark {
                    self.track.mix(self.text, 0.07)
                } else {
                    self.card
                });
            }
            bar = bar.child(item);
        }
        bar
    }

    /// The logo of a provider's command, or its letters.
    pub fn mark(&self, command: &str, size: f32) -> El {
        let tool = command.rsplit('/').next().unwrap_or(command);
        marks::logo(tool, self.dark).map_or_else(
            || marks::monogram(tool, size, self.dark),
            |logo| rune::icon(logo, size).color(self.text),
        )
    }

    /// The color a project has everywhere.
    pub fn tone(&self, name: &str) -> Color {
        marks::readable(marks::hue(name), self.dark)
    }

    pub fn letters(&self, name: &str, size: f32) -> El {
        marks::monogram(name, size, self.dark)
    }

    /// A dot that breathes while something runs.
    #[expect(clippy::unused_self, reason = "reads like the other parts")]
    pub fn pulse(&self, size: f32, color: Color) -> El {
        el().w(size)
            .h(size)
            .radius(size / 2.)
            .fill(color)
            .cycle(Cycle {
                period: 1.4,
                phase: 0.,
                stops: &PULSE,
                still: 1.,
                fps: 30.,
            })
    }

    /// A problem, where it happened.
    pub fn trouble(&self, words: &str) -> El {
        row()
            .w_full()
            .px(14.)
            .py(10.)
            .radius(14.)
            .fill(self.danger_bg)
            .child(
                text(words.to_owned())
                    .key(format!("trouble-{}", words.len()))
                    .font(self.font(14., 400.))
                    .color(self.danger)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .max_lines(4)
                    .wrap_anywhere(),
            )
    }
}
