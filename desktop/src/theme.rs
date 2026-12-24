pub use omarchycode::theme_path as path;
use rune::{BackdropBlur, Color, El, Shadow};

/// How the window sits on the desktop. Vetro's theme lets the compositor's
/// glass through the canvas, every other theme is opaque.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Window {
    #[default]
    Solid,
    Glass,
}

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
    /// The user's own messages.
    pub bubble: Color,
    /// The fill of a floating surface, drawn over a blur of what it covers.
    pub glass: Color,
    /// The outline of a menu, dialog or popup.
    pub edge: Color,
    /// What the window paints behind everything.
    pub canvas: Color,
    /// The desktop's own corner, when a theme follows the desktop.
    pub corner: Option<f32>,
    pub window: Window,
    /// How round corners are beside the theme's own, 1 as designed.
    pub curve: f32,
}

/// T3 Code's `--glass-opacity` and the two blurs it pairs with it.
const GLASS: f32 = 0.8;
const CANVAS: f32 = 0.62;

impl Default for Colors {
    fn default() -> Self {
        Self::current("black")
    }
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
        let background = Color::srgb(p.background);
        let surface = Color::srgb(p.surface);
        let neutral = p.background == 0;
        let window = if choice == "vetro" {
            Window::Glass
        } else {
            Window::Solid
        };
        let desktop = matches!(choice, "system" | "vetro");
        Self {
            background,
            text,
            accent,
            rail: Color::srgb(p.rail),
            surface,
            line: Color::srgb(p.line),
            muted: Color::srgb(p.muted),
            tint: if neutral { text } else { accent }.alpha(0.12),
            signal: if neutral {
                text
            } else {
                accent.mix(text, 0.24)
            },
            error: Color::srgb(p.error),
            bubble: if neutral {
                Color::srgb(0x001e_1e1e)
            } else {
                Color::srgb(omarchycode::over(p.background, p.text, 7))
            },
            glass: surface.alpha(if window == Window::Glass { 0.55 } else { GLASS }),
            edge: text.alpha(if desktop { 0.34 } else { 0.1 }),
            canvas: background.alpha(if window == Window::Glass { CANVAS } else { 1. }),
            corner: desktop.then(omarchycode::desktop_corner).flatten(),
            window,
            curve: 1.,
        }
    }

    pub fn dark(self) -> bool {
        self.background.luminance() < 0.35
    }

    pub fn ink(self) -> Color {
        if self.accent.luminance() > 0.3 {
            Color::BLACK
        } else {
            Color::WHITE
        }
    }

    /// The theme's corner for a surface that is `stock` round in T3 Code.
    pub fn round(self, stock: f32) -> f32 {
        self.corner.unwrap_or(stock) * self.curve
    }

    /// The fill of a list row, picked or not.
    pub fn picked(self, on: bool) -> Color {
        self.text.alpha(if on { 0.07 } else { 0. })
    }

    /// A corner every theme draws alike, as round as Appearance has it.
    pub fn soft(self, stock: f32) -> f32 {
        stock * self.curve
    }

    /// The sidebar's fill. A glass window keeps it as clear as the canvas, so
    /// the two read as one sheet split by a line.
    pub fn side(self) -> Color {
        if self.window == Window::Glass {
            self.background.alpha(0.)
        } else {
            self.rail
        }
    }

    /// T3 Code's glass: what is behind it blurred and slightly saturated,
    /// under a translucent fill.
    pub fn frost(self, surface: El) -> El {
        let (blur, saturation) = if self.dark() { (8., 1.08) } else { (6., 1.14) };
        surface
            .backdrop_blur(BackdropBlur::new(blur).saturate(saturation))
            .fill(self.glass)
    }

    /// A menu, popover or dialog: glass, one outline and a soft shadow.
    pub fn popover(self, surface: El) -> El {
        let surface = self
            .frost(surface)
            .radius(self.corner.map_or(12., |r| r.min(16.)) * self.curve)
            .border(1., self.edge);
        if self.corner.is_some() {
            return surface;
        }
        surface.box_shadow(Shadow {
            y: 10.,
            blur: 28.,
            color: Color::BLACK.alpha(if self.dark() { 0.5 } else { 0.12 }),
            ..Shadow::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Colors, Window};

    #[test]
    fn only_the_vetro_theme_shows_the_desktop_through_the_window() {
        for choice in ["black", "dark", "light", "system"] {
            let c = Colors::current(choice);
            assert_eq!(c.window, Window::Solid);
            assert!((c.canvas.a - 1.).abs() < f32::EPSILON);
        }
        let glass = Colors::current("vetro");
        assert_eq!(glass.window, Window::Glass);
        assert!(glass.canvas.a < 1. && glass.glass.a < 1.);
    }

    #[test]
    fn menus_are_translucent_in_every_theme() {
        for choice in ["black", "dark", "light", "system", "vetro"] {
            assert!(Colors::current(choice).glass.a < 1.);
        }
    }
}
