use super::{Colors, Studio};
use crate::theme::{contrast, lift};
use crate::{
    Action,
    controls::{LABEL, TITLE, button},
};
use rune::{Color, Curve, Easing, El, Transition, col, row, text};
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Look {
    contrast: Level,
    weight: Level,
    motion: Level,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
enum Level {
    #[default]
    Normal,
    Medium,
    High,
}

impl Look {
    pub fn reduced(self) -> bool {
        matches!(self.motion, Level::High)
    }
    pub fn weight(self) -> f32 {
        match self.weight {
            Level::Normal => 400.,
            Level::Medium => 450.,
            Level::High => 500.,
        }
    }

    /// More and High strengthen lines and secondary text by a fixed share
    /// of the text color, then make sure they reach a WCAG floor on every
    /// ground: a share alone barely moves a light theme's lines. Both levels
    /// hold text and secondary text at 7:1 (1.4.6); lines reach 3:1 on More,
    /// the minimum for a control's edge (1.4.11), and 4.5:1 on High.
    pub fn apply(self, c: &mut Colors) {
        let (fraction, line) = match self.contrast {
            Level::Normal => return,
            Level::Medium => (0.12, 3.),
            Level::High => (0.25, 4.5),
        };
        let on = c.grounds();
        let strong = if contrast(Color::WHITE, c.background) >= contrast(Color::BLACK, c.background)
        {
            Color::WHITE
        } else {
            Color::BLACK
        };
        c.text = lift(c.text, strong, &on, 7.);
        c.line = lift(c.line.mix(c.text, fraction), c.text, &on, line);
        c.muted = lift(c.muted.mix(c.text, fraction), c.text, &on, 7.);
    }
}

impl Studio {
    /// Whether motion stays off: Panel animations set to Off, or the
    /// system's Reduce Motion.
    pub fn reduced_motion(&self) -> bool {
        self.display.look.reduced() || self.system.reduced_motion.get()
    }

    pub fn animate_panel(&self, panel: El) -> El {
        if !self.library_ui.interactive || self.reduced_motion() {
            return panel;
        }
        let seconds = match self.display.look.motion {
            Level::Normal => 0.125,
            Level::Medium => 0.22,
            Level::High => return panel,
        };
        let curve = Curve::tween(seconds, Easing::EASE_OUT);
        panel
            .transition(Transition::opacity())
            .transition_motion(curve, curve)
    }

    pub fn apply_look(&mut self, look: Look) {
        self.display.look = look;
        self.data.colors = Colors::current(&self.data.settings.theme);
        look.apply(&mut self.data.colors);
    }

    fn segments(
        &self,
        (key, title): (&str, &str),
        labels: [&str; 3],
        narrow: bool,
        set: fn(&mut Look, Level),
    ) -> El {
        let c = self.data.colors;
        let mut bar = row().padding(3.).gap(2.).fill(c.background).radius(9.);
        for (option, label) in [Level::Normal, Level::Medium, Level::High]
            .into_iter()
            .zip(labels)
        {
            let mut look = self.display.look;
            set(&mut look, option);
            let active = self.display.look == look;
            let mut item = button(
                format!("{key}-{option:?}"),
                format!("{title}, {label}"),
                c,
                Action::Look(look),
            )
            .checked(active)
            .h(30.)
            .px(10.);
            if active {
                item = item.fill(c.text.alpha(0.14)).border(1., c.line);
            }
            bar = bar.child(
                item.child(
                    text(label.to_owned())
                        .color(if active { c.text } else { c.muted })
                        .font(if active { TITLE } else { LABEL }),
                ),
            );
        }
        let line = if narrow { col() } else { row().center_y() };
        line.px(15.)
            .py(12.)
            .gap(8.)
            .radius(12.)
            .fill(c.rail)
            .child(
                text(title.to_owned())
                    .font(TITLE)
                    .color(c.text)
                    .grow(1.)
                    .wrap(),
            )
            .child(bar)
    }

    pub(super) fn interface_settings(&self, list: El, narrow: bool) -> El {
        list.child(self.segments(
            ("contrast", "Interface contrast"),
            ["Default", "More", "High"],
            narrow,
            |a, x| a.contrast = x,
        ))
        .child(self.segments(
            ("weight", "Conversation weight"),
            ["Regular", "Book", "Medium"],
            narrow,
            |a, x| a.weight = x,
        ))
        .child(self.segments(
            ("motion", "Panel animations"),
            ["Quick", "Smooth", "Off"],
            narrow,
            |a, x| a.motion = x,
        ))
    }
}
