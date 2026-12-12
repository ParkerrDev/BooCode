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
    pub fn current(choice: &str) -> Self {
        let p = omarchycode::palette(choice);
        let text = Color::srgb(p.text);
        let accent = Color::srgb(p.accent);
        Self {
            background: Color::srgb(p.background),
            text,
            accent,
            rail: Color::srgb(p.rail),
            surface: Color::srgb(p.surface),
            line: Color::srgb(p.line),
            muted: Color::srgb(p.muted),
            tint: accent.alpha(0.12),
            signal: accent.mix(text, if p.background == 0 { 0. } else { 0.24 }),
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
