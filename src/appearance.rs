use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, serde::Serialize)]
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

/// T3 Code's stock dark palette: a black canvas and sidebar, raised surfaces
/// one step up, 8% white borders and its blue action color.
const BLACK: Palette = Palette {
    background: 0,
    rail: 0,
    surface: 0x0011_1111,
    text: 0x00f5_f5f5,
    muted: 0x00a3_a3a3,
    line: 0x001f_1f1f,
    accent: 0x0034_6bf1,
    error: 0x00fb_414a,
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
    background: 0x00fc_fcfc,
    rail: 0x00fa_fafa,
    surface: 0x00ff_ffff,
    text: 0x0018_181b,
    muted: 0x0071_717b,
    line: 0x00e4_e4e7,
    accent: 0x001b_4ed8,
    error: 0x00e4_0014,
};

#[must_use]
pub fn palette(choice: &str) -> Palette {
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
                return follow_omarchy(parse(&source));
            }
            DARK
        }
    }
}

/// Omarchy's shell draws every surface as the foreground over the background:
/// 4% for raised surfaces and 12% for borders. T3 Code's Omarchy theme does
/// the same, and keeps the sidebar on the canvas color.
fn follow_omarchy(palette: Palette) -> Palette {
    let Palette {
        background, text, ..
    } = palette;
    Palette {
        rail: background,
        surface: over(background, text, 4),
        line: over(background, text, 12),
        ..palette
    }
}

/// How long a reading of the desktop stands before it is taken again.
const DESKTOP_AGE: Duration = Duration::from_secs(10);

/// What the desktop draws with, for the themes that follow it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Desktop {
    corner: Option<f32>,
    font: Option<String>,
    sans: Option<String>,
}

static DESKTOP: Mutex<Option<(Instant, Desktop)>> = Mutex::new(None);

/// The desktop's answers. Only the first call waits for them: later ones get
/// what is known, and an old answer is asked for again in the background.
fn desktop() -> Desktop {
    let known = {
        let Ok(mut kept) = DESKTOP.lock() else {
            return Desktop::default();
        };
        kept.as_mut().map(|(at, value)| {
            let old = at.elapsed() >= DESKTOP_AGE;
            if old {
                *at = Instant::now();
            }
            (old, value.clone())
        })
    };
    let Some((old, value)) = known else {
        return ask_desktop();
    };
    if old {
        std::thread::spawn(ask_desktop);
    }
    value
}

fn ask_desktop() -> Desktop {
    let value = std::thread::scope(|scope| {
        let mono = scope.spawn(|| family("monospace"));
        let sans = scope.spawn(|| family("system-ui"));
        Desktop {
            corner: answer("hyprctl", &["getoption", "decoration:rounding"])
                .and_then(|text| corner(&text)),
            font: mono.join().ok().flatten(),
            sans: sans.join().ok().flatten(),
        }
    });
    if let Ok(mut kept) = DESKTOP.lock() {
        *kept = Some((Instant::now(), value.clone()));
    }
    value
}

/// The family fontconfig gives for one of CSS's generic names.
fn family(generic: &str) -> Option<String> {
    answer("fc-match", &["-f", "%{family[0]}", generic])
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty() && name.len() < 128)
}

fn answer(program: &str, arguments: &[&str]) -> Option<String> {
    let output = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    String::from_utf8(output.stdout).ok()
}

fn corner(text: &str) -> Option<f32> {
    let value = text
        .lines()
        .take(8)
        .find_map(|line| line.trim().strip_prefix("int:"))?;
    value
        .trim()
        .parse::<u8>()
        .ok()
        .map(|n| f32::from(n.min(28)))
}

/// Hyprland's window rounding, which T3 Code's Omarchy theme also takes.
#[must_use]
pub fn desktop_corner() -> Option<f32> {
    desktop().corner
}

/// The font fontconfig gives for `monospace`: Omarchy's system font.
#[must_use]
pub fn desktop_font() -> Option<String> {
    desktop().font
}

/// The font fontconfig gives for `system-ui`, which browsers set such text in.
#[must_use]
pub fn system_sans() -> Option<String> {
    desktop().sans
}

/// Whether Vetro is installed and drawing glass on this desktop.
#[must_use]
pub fn vetro() -> bool {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return false;
    };
    let place = |name: &str, fallback: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(fallback))
    };
    place("XDG_CONFIG_HOME", ".config").join("vetro").is_dir()
        && !place("XDG_STATE_HOME", ".local/state")
            .join("vetro/off")
            .exists()
}

/// `percent` of `top` laid over `base`, channel by channel.
#[must_use]
pub fn over(base: u32, top: u32, percent: u32) -> u32 {
    let below = base.to_be_bytes();
    let above = top.to_be_bytes();
    let percent = percent.min(100);
    let mix = |low: u8, high: u8| {
        let sum = u32::from(low)
            .saturating_mul(100_u32.saturating_sub(percent))
            .saturating_add(u32::from(high).saturating_mul(percent));
        u8::try_from(sum.saturating_add(50) / 100).unwrap_or(u8::MAX)
    };
    let mut mixed = [0; 4];
    for (out, (low, high)) in mixed.iter_mut().zip(below.into_iter().zip(above)).skip(1) {
        *out = mix(low, high);
    }
    u32::from_be_bytes(mixed)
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
mod tests {
    use super::{BLACK, corner, follow_omarchy, over, parse};

    #[test]
    fn follows_the_shell_steps_of_the_omarchy_palette() {
        let source = "background = \"#1b1512\"\nforeground = \"#efe3c8\"\naccent = \"#c8434f\"";
        let palette = follow_omarchy(parse(source));
        assert_eq!(palette.rail, 0x001b_1512);
        assert_eq!(palette.surface, 0x0023_1d19);
        assert_eq!(palette.line, 0x0034_2e28);
        assert_eq!(palette.accent, 0x00c8_434f);
    }

    #[test]
    fn reads_the_window_rounding_hyprland_reports() {
        assert_eq!(corner("int: 20\nset: true\n"), Some(20.));
        assert_eq!(corner("no such option"), None);
    }

    #[test]
    fn mixes_within_bounds() {
        assert_eq!(over(0, 0x00ff_ffff, 100), 0x00ff_ffff);
        assert_eq!(over(0x0012_3456, 0x00ff_ffff, 0), 0x0012_3456);
        assert_eq!(BLACK.background, BLACK.rail);
    }
}
