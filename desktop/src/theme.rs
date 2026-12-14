pub use omarchycode::theme_path as path;
use omarchycode::{CONTROL_CONTRAST, Palette, TEXT_CONTRAST};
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
    /// The keyboard focus ring: neutral on pure black, the emphasis color
    /// elsewhere, at 3:1 or more on every ground it can sit on.
    pub focus: Color,
}

impl Colors {
    pub fn current(choice: &str) -> Self {
        Self::of(omarchycode::palette(choice))
    }

    /// `accent` marks the primary action and what is switched on. `signal`
    /// and `tint` carry text-level emphasis and selection. On pure black they
    /// stay neutral, so links, inline code and selected rows do not all take
    /// the accent's hue. `signal` is text, so it keeps the text minimum.
    pub fn of(p: Palette) -> Self {
        let text = Color::srgb(p.text);
        let accent = Color::srgb(p.accent);
        let neutral = p.background == 0;
        let grounds = [
            Color::srgb(p.background),
            Color::srgb(p.rail),
            Color::srgb(p.surface),
        ];
        let signal = if neutral {
            text
        } else {
            lift(accent.mix(text, 0.24), text, &grounds, TEXT_CONTRAST)
        };
        let [background, rail, surface] = grounds;
        Self {
            background,
            text,
            accent,
            rail,
            surface,
            line: Color::srgb(p.line),
            muted: Color::srgb(p.muted),
            tint: if neutral { text } else { accent }.alpha(0.12),
            signal,
            error: Color::srgb(p.error),
            focus: lift(signal, text, &grounds, CONTROL_CONTRAST),
        }
    }

    pub fn ink(self) -> Color {
        if self.accent.luminance() > 0.179 {
            Color::BLACK
        } else {
            Color::WHITE
        }
    }

    /// The grounds text and controls sit on: canvas, rail and raised surface.
    pub fn grounds(self) -> [Color; 3] {
        [self.background, self.rail, self.surface]
    }
}

/// What the system reports: the Omarchy palette System follows, and Reduce
/// Motion as the last view read it.
#[derive(Debug)]
pub struct System {
    pub colors: Colors,
    pub reduced_motion: std::cell::Cell<bool>,
}

impl System {
    pub fn read() -> Self {
        Self {
            colors: Colors::current("system"),
            reduced_motion: std::cell::Cell::new(false),
        }
    }
}

/// The WCAG 2 contrast ratio of two opaque colors, 1 to 21. Rune keeps
/// colors in linear light, so `luminance` is already WCAG's.
pub fn contrast(a: Color, b: Color) -> f64 {
    let (x, y) = (f64::from(a.luminance()), f64::from(b.luminance()));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `color` moved toward `toward` in twentieths, stopping at the first step
/// that reaches `min` on every color in `on`; `toward` when none does.
pub fn lift(color: Color, toward: Color, on: &[Color], min: f64) -> Color {
    (0..=20u8)
        .map(|step| color.mix(toward, f32::from(step) / 20.))
        .find(|c| on.iter().all(|bg| contrast(*c, *bg) >= min))
        .unwrap_or(toward)
}

#[cfg(test)]
mod tests;
