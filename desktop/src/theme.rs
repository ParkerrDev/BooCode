pub use omarchycode::theme_path as path;
use rune::Color;
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub background: Color,
    pub surface: Color,
    pub rail: Color,
    pub line: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub tint: Color,
    pub signal: Color,
    pub error: Color,
}

impl Colors {
    /// `accent` marks the primary action and what is switched on. `signal`
    /// and `tint` carry text-level emphasis and selection. On pure black they
    /// stay neutral, so links, inline code and selected rows do not all take
    /// the accent's hue.
    pub fn current(choice: &str) -> Self {
        let p = omarchycode::palette(choice);
        let text = Color::srgb(p.text);
        let accent = Color::srgb(p.accent);
        let neutral = p.background == 0;
        Self {
            background: Color::srgb(p.background),
            text,
            accent,
            rail: Color::srgb(p.rail),
            surface: Color::srgb(p.surface),
            line: Color::srgb(p.line),
            muted: Color::srgb(p.muted),
            tint: if neutral { text } else { accent }.alpha(0.12),
            signal: if neutral {
                text
            } else {
                accent.mix(text, 0.24)
            },
            error: Color::srgb(p.error),
        }
    }

    pub fn ink(self) -> Color {
        if self.accent.luminance() > 0.179 {
            Color::BLACK
        } else {
            Color::WHITE
        }
    }
}
