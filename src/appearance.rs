use std::io::Read;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Palette {
    pub background: u32,
    pub rail: u32,
    pub surface: u32,
    pub text: u32,
    pub muted: u32,
    pub line: u32,
    pub accent: u32,
    pub error: u32,
}

#[must_use]
pub fn theme_path() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))?;
    Some(state.join("omarchy/current/theme/colors.toml"))
}

/// The brain mark's mid tone. In Pure black it marks the primary action and
/// what is switched on; text and selection stay neutral.
const PINK: u32 = 0x00f2_2980;
/// A plain red that keeps failures readable on black: 6.2:1 on the canvas
/// and 5.2:1 on raised surfaces. Red marks failures and nothing else.
const RED: u32 = 0x00ff_453a;
const WHITE: u32 = 0x00ff_ffff;

/// WCAG 2 minimum for text and small labels (1.4.3, level AA).
pub const TEXT_CONTRAST: f64 = 4.5;
/// WCAG 2 minimum for what identifies a control, such as the Send button's
/// fill or a focus ring (1.4.11).
pub const CONTROL_CONTRAST: f64 = 3.0;
/// Steps a color takes toward its fallback while [`lift`] searches.
const STEPS: u16 = 20;

const BLACK: Palette = Palette {
    background: 0,
    rail: 0x000c_0c0c,
    surface: 0x0018_1818,
    text: 0x00ff_ffff,
    muted: 0x00b3_b3b3,
    line: 0x0033_3333,
    accent: PINK,
    error: RED,
};
const DARK: Palette = Palette {
    background: 0x001a_1b26,
    rail: 0x0013_141c,
    surface: 0x0024_283b,
    text: 0x00c0_caf5,
    muted: 0x0090_98b9,
    line: 0x0036_3b54,
    accent: 0x007a_a2f7,
    error: 0x00f7_768e,
};
const LIGHT: Palette = Palette {
    background: 0x00ff_ffff,
    rail: 0x00f5_f5f5,
    surface: 0x00eb_ebeb,
    text: 0x0015_1515,
    muted: 0x0055_5555,
    line: 0x00cc_cccc,
    accent: 0x0027_60ad,
    error: 0x00bc_3535,
};

/// The colors for a theme choice. An Omarchy palette is followed as far as
/// it stays readable: see [`legible`].
#[must_use]
pub fn palette(choice: &str) -> Palette {
    legible(source(choice))
}

/// [`palette`] for the terminal, where every color is text on the canvas:
/// the accent there titles the active pane and holds the draft, so it needs
/// the text minimum rather than the control one.
#[must_use]
pub fn terminal_palette(choice: &str) -> Palette {
    let p = palette(choice);
    Palette {
        accent: lift(p.accent, p.text, &[p.background], TEXT_CONTRAST),
        ..p
    }
}

/// Text, muted text and errors at [`TEXT_CONTRAST`] or more, and the accent
/// at [`CONTROL_CONTRAST`] or more, against the canvas, the rail and raised
/// surfaces. A color that falls short moves toward the text color (the text
/// toward black or white) only as far as it must, so canvas, surfaces and
/// lines stay exactly the theme's. The built-in themes already pass.
#[must_use]
pub fn legible(p: Palette) -> Palette {
    let on = [p.background, p.rail, p.surface];
    let extreme = if contrast(WHITE, p.background) >= contrast(0, p.background) {
        WHITE
    } else {
        0
    };
    let text = lift(p.text, extreme, &on, TEXT_CONTRAST);
    Palette {
        text,
        muted: lift(p.muted, text, &on, TEXT_CONTRAST),
        error: lift(p.error, text, &on, TEXT_CONTRAST),
        accent: lift(p.accent, text, &on, CONTROL_CONTRAST),
        ..p
    }
}

/// An Omarchy `colors.toml`, read as the System theme reads the current one.
#[must_use]
pub fn omarchy_palette(source: &str) -> Palette {
    legible(parse(source))
}

/// The WCAG 2 contrast ratio of two packed sRGB colors: 1 for none, 21 for
/// black on white.
#[must_use]
pub fn contrast(a: u32, b: u32) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `color` moved toward `toward` in twenty even steps, stopping at the
/// first that reaches `min` against every color in `on`; `toward` when none
/// does. A color that already passes comes back unchanged.
#[must_use]
pub fn lift(color: u32, toward: u32, on: &[u32], min: f64) -> u32 {
    (0..=STEPS)
        .map(|step| mix(color, toward, step))
        .find(|c| on.iter().all(|bg| contrast(*c, *bg) >= min))
        .unwrap_or(toward)
}

/// WCAG 2 relative luminance of a packed sRGB color.
fn luminance(rgb: u32) -> f64 {
    let linear = |byte: u8| {
        let c = f64::from(byte) / 255.;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let [_, r, g, b] = rgb.to_be_bytes();
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// `step` twentieths of the way from `from` to `to`, per sRGB channel.
fn mix(from: u32, to: u32, step: u16) -> u32 {
    let keep = STEPS.saturating_sub(step);
    let channel = |a: u8, b: u8| {
        let sum = u16::from(a)
            .saturating_mul(keep)
            .saturating_add(u16::from(b).saturating_mul(step))
            .saturating_add(STEPS.checked_div(2).unwrap_or(0));
        u8::try_from(sum.checked_div(STEPS).unwrap_or(0)).unwrap_or(u8::MAX)
    };
    let [_, r0, g0, b0] = from.to_be_bytes();
    let [_, r1, g1, b1] = to.to_be_bytes();
    u32::from_be_bytes([0, channel(r0, r1), channel(g0, g1), channel(b0, b1)])
}

fn source(choice: &str) -> Palette {
    match choice {
        "black" => BLACK,
        "light" => LIGHT,
        "dark" => DARK,
        _ => {
            let mut source = String::new();
            if let Some(path) = theme_path()
                && let Ok(file) = std::fs::File::open(path)
                && file.take(65_536).read_to_string(&mut source).is_ok()
            {
                return parse(&source);
            }
            DARK
        }
    }
}

fn parse(source: &str) -> Palette {
    let mut result = if source.lines().take(512).any(|line| {
        line.split_once('=').is_some_and(|(key, value)| {
            key.trim() == "mode" && value.trim().trim_matches(['"', '\'']) == "light"
        })
    }) {
        LIGHT
    } else {
        DARK
    };
    for (name, value) in source.lines().take(512).filter_map(|l| l.split_once('=')) {
        let Some(raw) = value
            .split_ascii_whitespace()
            .next()
            .and_then(|v| v.trim_matches(['"', '\'']).strip_prefix('#'))
        else {
            continue;
        };
        if !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let expanded;
        let digits = match raw.len() {
            3 => {
                expanded = raw.chars().flat_map(|c| [c, c]).collect::<String>();
                expanded.as_str()
            }
            6 => raw,
            _ => continue,
        };
        let Ok(color) = u32::from_str_radix(digits, 16) else {
            continue;
        };
        match name.trim() {
            "background" => result.background = color,
            "foreground" => result.text = color,
            "accent" => result.accent = color,
            "red" => result.error = color,
            "dark_background" => result.rail = color,
            "lighter_background" => result.surface = color,
            "dark_foreground" => result.muted = color,
            "selection" => result.line = color,
            _ => {}
        }
    }
    result
}

#[cfg(test)]
mod tests;
