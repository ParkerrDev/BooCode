use crate::{Studio, controls::Icon, theme::Colors};
use rune::{Color, El, TextStyle, el, icon, text};
use std::path::Path;

macro_rules! artwork {
    ($id:literal, $dark:expr) => {{
        static DARK: rune::Icon = rune::Icon::svg(
            concat!($id, "-dark"),
            include_str!(concat!("../providers/", $id, "-dark.svg")),
        );
        static LIGHT: rune::Icon = rune::Icon::svg(
            concat!($id, "-light"),
            include_str!(concat!("../providers/", $id, "-light.svg")),
        );
        if $dark { &DARK } else { &LIGHT }
    }};
}

impl Studio {
    pub fn provider_mark(&self, name: &str, size: f32) -> El {
        let command = self
            .data
            .profiles
            .iter()
            .find(|p| p.name == name)
            .and_then(|p| Path::new(&p.command).file_name()?.to_str());
        let c = self.data.colors;
        let dark = c.background.luminance() < 0.35;
        let symbol = match command.unwrap_or(name).to_ascii_lowercase().as_str() {
            "codex" | "openai" | "chatgpt" => artwork!("codex", dark),
            "tasto" | "omarchycode" | "pbraincode" if name == "ChatGPT" => artwork!("codex", dark),
            "claude" | "anthropic" => artwork!("claudeAgent", dark),
            "opencode" => artwork!("opencode", dark),
            "cursor" | "cursor-agent" | "grok-build" => artwork!("cursor", dark),
            "agy" | "antigravity" => {
                static MARK: rune::Icon =
                    rune::Icon::svg("antigravity", include_str!("../providers/antigravity.svg"));
                &MARK
            }
            "grok" => artwork!("grok", dark),
            "kiro" | "kiro-cli" => artwork!("kiro", dark),
            "openrouter" => artwork!("openrouter", dark),
            "pi" => artwork!("pi", dark),
            "muse" => artwork!("muse", dark),
            "bs" | "brainshell" | "pbrainshell" => return Icon::Terminal.draw(size, c.text),
            _ => return monogram(name, size, c),
        };
        icon(symbol, size).color(c.text)
    }
}

pub fn monogram(name: &str, size: f32, c: Colors) -> El {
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
    let hash = name
        .bytes()
        .take(128)
        .fold(0_u32, |a, b| a.wrapping_mul(31).wrapping_add(u32::from(b)));
    let tone = match hash % 6 {
        0 => 0x0056_c8ab,
        1 => 0x00a7_95f7,
        2 => 0x0070_b2fb,
        3 => 0x00f0_ac75,
        4 => 0x00e4_8bad,
        _ => 0x0088_c576,
    };
    let ink = Color::srgb(tone);
    let deep = c.background.luminance() > 0.35;
    let foreground = if deep {
        ink.mix(Color::BLACK, 0.68)
    } else {
        ink
    };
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
