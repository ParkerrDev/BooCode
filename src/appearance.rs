use std::io::Read;
use std::path::PathBuf;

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

/// The brain mark's mid tone. In Pure black it marks the primary action and
/// what is switched on; text and selection stay neutral.
const PINK: u32 = 0x00f2_2980;

const BLACK: Palette = Palette {
    background: 0,
    rail: 0x000c_0c0c,
    surface: 0x0018_1818,
    text: 0x00ff_ffff,
    muted: 0x00b3_b3b3,
    line: 0x0033_3333,
    accent: PINK,
    error: 0x00ff_ffff,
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
mod tests {
    use super::*;

    #[test]
    fn pure_black_keeps_neutral_surfaces_and_a_pink_accent() {
        let p = palette("black");
        assert_eq!((p.background, p.text, p.accent), (0, 0x00ff_ffff, PINK));
        assert_eq!(PINK, 0x00f2_2980);
    }

    #[test]
    fn palette_accepts_quoted_and_bare_colors() {
        let p = parse("background = #eee\nforeground='#141313' # note\naccent = \"#165678\"\n");
        assert_eq!(p.text, 0x0014_1313);
        assert_eq!(p.accent, 0x0016_5678);
        assert_eq!(p.background, 0x00ee_eeee);
    }
}
