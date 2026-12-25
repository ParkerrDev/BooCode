//! Logos of providers, and a coloured pair of letters for what has none.
use rune::{Color, El, Icon, TextStyle, el, text};

macro_rules! artwork {
    ($id:literal, $dark:expr) => {{
        static DARK: Icon = Icon::svg(
            concat!($id, "-dark"),
            include_str!(concat!("../desktop/providers/", $id, "-dark.svg")),
        );
        static LIGHT: Icon = Icon::svg(
            concat!($id, "-light"),
            include_str!(concat!("../desktop/providers/", $id, "-light.svg")),
        );
        if $dark { &DARK } else { &LIGHT }
    }};
}

/// The logo behind a command such as `codex`, for a dark or a light page.
pub fn logo(command: &str, dark: bool) -> Option<&'static Icon> {
    Some(match command.to_ascii_lowercase().as_str() {
        "codex" | "openai" | "chatgpt" => artwork!("codex", dark),
        "claude" | "anthropic" => artwork!("claudeAgent", dark),
        "opencode" => artwork!("opencode", dark),
        "cursor" | "cursor-agent" | "grok-build" => artwork!("cursor", dark),
        "agy" | "antigravity" => {
            static MARK: Icon = Icon::svg(
                "antigravity",
                include_str!("../desktop/providers/antigravity.svg"),
            );
            &MARK
        }
        "grok" => artwork!("grok", dark),
        "kiro" | "kiro-cli" => artwork!("kiro", dark),
        "openrouter" => artwork!("openrouter", dark),
        "pi" => artwork!("pi", dark),
        "muse" => artwork!("muse", dark),
        _ => return None,
    })
}

/// The color a name keeps wherever it is shown.
pub fn hue(name: &str) -> Color {
    let hash = name
        .bytes()
        .take(128)
        .fold(0_u32, |a, b| a.wrapping_mul(31).wrapping_add(u32::from(b)));
    Color::srgb(match hash % 9 {
        0 => 0x0056_c8ab,
        1 => 0x00a7_95f7,
        2 => 0x0070_b2fb,
        3 => 0x00f0_ac75,
        4 => 0x00e4_8bad,
        5 => 0x0088_c576,
        6 => 0x00e2_c55c,
        7 => 0x00ee_7f74,
        _ => 0x004f_c3dc,
    })
}

/// That color as text.
pub fn readable(ink: Color, dark: bool) -> Color {
    if dark {
        ink
    } else {
        ink.mix(Color::BLACK, 0.68)
    }
}

pub fn monogram(name: &str, size: f32, dark: bool) -> El {
    let token = name
        .split(|ch: char| !ch.is_alphanumeric())
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect::<String>();
    let initials = if token.chars().count() == 1 && size >= 19. {
        name.chars()
            .filter(|c| c.is_alphanumeric())
            .take(2)
            .collect::<String>()
    } else {
        token
    };
    let ink = hue(name);
    let foreground = readable(ink, dark);
    let glyph = if initials.is_empty() {
        "?".to_owned()
    } else {
        initials.to_uppercase()
    };
    el().w(size)
        .h(size)
        .radius(size * 0.27)
        .fill(ink.alpha(0.14))
        .center()
        .child(
            text(glyph)
                .font(TextStyle::new(size * 0.49, 700.))
                .color(foreground)
                .truncate(),
        )
}
