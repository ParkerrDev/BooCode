//! Artificial Analysis's own look: its mark, its palette, the color it gives
//! each model creator and the parts its pages share. The site has a light
//! appearance only; the dark one here keeps its hues on a dark ground.
use crate::{Action, Studio, identity::monogram, theme::Colors};
use rune::{Color, El, Family, icon};

/// The mark in the site's header, on its own 16 point grid.
pub(crate) static MARK: rune::Icon = rune::Icon {
    name: "Artificial Analysis",
    view: 16.,
    body: r#"<path fill="currentColor" d="M13.982 16h1.996v-3.997h-3.992V16zM7.984 0 3.992 3.997H0v3.998h5.988L9.98 3.997h2.006V0zM7.984 7.995l-3.992 4.008H0V16h5.988l3.992-3.997h2.006V7.995zM15.978 7.995V3.997h-3.992v3.998h3.992"/>"#,
};

/// Headings and the wordmark are set in a serif on the site.
/// What the sites set their numbers in, whatever the app's own font is.
pub(super) const SANS: Family = Family::Named("Inter");
pub(super) const SERIF: Family = Family::Named("Noto Serif, Liberation Serif, Georgia, serif");

/// The Model scores button: a tool button with the Artificial Analysis mark.
pub(crate) fn analysis_button(
    key: impl Into<String>,
    label: &'static str,
    c: Colors,
    action: Action,
) -> El {
    crate::controls::button(key, label, c, action)
        .px(0.)
        .w(28.)
        .h(28.)
        .center()
        .help(format!("{label} from Artificial Analysis"))
        .child(icon(&MARK, 14.).color(c.muted))
}

/// The site's palette in the shape the app's controls take. `rail` is the
/// pale blue of its table heads and filter chips.
pub(super) fn palette(app: Colors) -> Colors {
    let dark = app.dark();
    let pick = |light: u32, night: u32| Color::srgb(if dark { night } else { light });
    let text = pick(0x0000_0000, 0x00fa_fafa);
    let background = pick(0x00ff_ffff, 0x000d_0e11);
    Colors {
        background,
        surface: pick(0x00ff_ffff, 0x0015_171c),
        rail: pick(0x00f3_f6fd, 0x001a_1e27),
        line: pick(0x00e5_e5e5, 0x002b_2f38),
        text,
        muted: pick(0x0073_7373, 0x009a_9fa9),
        accent: text,
        tint: text.alpha(0.08),
        signal: text,
        bubble: pick(0x00f5_f5f5, 0x001f_232b),
        glass: background,
        edge: pick(0x00e5_e5e5, 0x002b_2f38),
        canvas: background,
        corner: None,
        curve: app.curve,
        window: crate::theme::Window::Solid,
        error: app.error,
    }
}

/// Who makes a model, with the color the site gives them and their logo.
/// Makers without a logo here get a monogram.
#[derive(Clone, Copy)]
pub(crate) struct Creator {
    pub(crate) name: &'static str,
    color: u32,
    logo: Option<&'static rune::Icon>,
}

macro_rules! maker {
    ($name:literal, $color:literal) => {
        Creator {
            name: $name,
            color: $color,
            logo: None,
        }
    };
    ($name:literal, $color:literal, $file:literal) => {{
        static LOGO: rune::Icon = rune::Icon::svg(
            concat!("maker-", $file),
            include_str!(concat!("../../providers/makers/", $file, ".svg")),
        );
        Creator {
            name: $name,
            color: $color,
            logo: Some(&LOGO),
        }
    }};
}

static CREATORS: [Creator; 58] = [
    maker!("AI21 Labs", 0x00d6_3864, "ai21"),
    maker!("AI9Stars", 0x0079_5bcf),
    maker!("Alibaba", 0x00ff_7018, "alibaba"),
    maker!("Allen Institute for AI", 0x00f0_529c, "ai2"),
    maker!("Amazon", 0x00ff_9900, "aws"),
    maker!("Anthropic", 0x00cc_785c, "anthropic"),
    maker!("Apodex", 0x000f_d9d2),
    maker!("Arcee AI", 0x0000_8c8d, "arcee"),
    maker!("Baidu", 0x0024_36d8, "baidu"),
    maker!("Celeris", 0x00ff_8a75),
    maker!("China Mobile", 0x0000_b8ea),
    maker!("Cohere", 0x00d1_8ee2, "cohere"),
    maker!("Deep Cogito", 0x0050_80ec, "deepcogito"),
    maker!("DeepSeek", 0x0022_43e6, "deepseek"),
    maker!("Google", 0x0034_a853, "google"),
    maker!("IBM", 0x000f_62fe, "ibm"),
    maker!("Inception", 0x0002_1b30, "inception"),
    maker!("InclusionAI", 0x004f_b5ff, "ling"),
    maker!("Institute of Foundation Models", 0x0015_21a9),
    maker!("Joy Future Academy", 0x00e1_251b),
    maker!("Kimi", 0x0004_7afe, "kimi"),
    maker!("Korea Telecom", 0x0000_0000),
    maker!("KwaiKAT", 0x0048_9034, "kwaikat"),
    maker!("LG AI Research", 0x00df_3b8a, "lg"),
    maker!("Liquid AI", 0x007b_3aed, "liquid"),
    maker!("LongCat", 0x002a_db65, "longcat"),
    maker!("Meta", 0x0000_89f4, "meta"),
    maker!("Microsoft", 0x0000_78d5, "microsoft"),
    maker!("MiniMax", 0x00eb_3568, "minimax"),
    maker!("Mistral", 0x00f3_2e02, "mistral"),
    maker!("Motif Technologies", 0x006a_93eb),
    maker!("Multiverse Computing", 0x00f1_1338),
    maker!("Nanbeige", 0x0002_3c3e),
    maker!("Naver", 0x0003_c75b),
    maker!("Nous Research", 0x0000_6fa8),
    maker!("NVIDIA", 0x0076_b900, "nvidia"),
    maker!("OpenAI", 0x001f_1f1f, "openai"),
    maker!("OpenBMB", 0x003b_62ec),
    maker!("Perplexity", 0x001b_818e, "perplexity"),
    maker!("Prime Intellect", 0x0000_0000),
    maker!("Reflection", 0x0019_5428, "reflection"),
    maker!("Reka AI", 0x0017_2136),
    maker!("Sapiens AI", 0x0015_21a9),
    maker!("Sarvam", 0x0080_7d77),
    maker!("ServiceNow", 0x0080_b6a1),
    maker!("Shanghai Innovation Institute", 0x0003_51bc),
    maker!("SK Telecom", 0x00e1_002a),
    maker!("SpaceXAI", 0x0073_6cd3, "xai"),
    maker!("StepFun", 0x0000_f5e7, "stepfun"),
    maker!("Subquadratic", 0x0000_0000),
    maker!("Swiss AI Initiative", 0x00be_e9fa),
    maker!("Tencent", 0x005c_b9ff, "hunyuan"),
    maker!("Thinking Machines", 0x0067_6767),
    maker!("TII UAE", 0x0065_02ff, "tii"),
    maker!("Trillion Labs", 0x001f_2120),
    maker!("Upstage", 0x007c_59f5, "upstage"),
    maker!("Xiaomi", 0x00ff_6900, "xiaomimimo"),
    maker!("Z.ai", 0x001c_7ff8, "zai"),
];

/// The maker of a model as its scores name it. One the site gives no color
/// is gray and keeps its own name.
pub(crate) fn creator(maker: &str) -> Creator {
    let known = CREATORS.iter().find(|c| c.name.eq_ignore_ascii_case(maker));
    known.copied().unwrap_or(maker!("Other", 0x0080_8080))
}

impl Creator {
    /// The creator's color, lifted off a dark ground when it is nearly black.
    pub(crate) fn tone(&self, dark: bool) -> Color {
        let color = Color::srgb(self.color);
        if dark && color.luminance() < 0.09 {
            color.mix(Color::WHITE, 0.62)
        } else {
            color
        }
    }

    /// The logo, drawn in the ink of the page where it has no color itself.
    pub(crate) fn mark(&self, maker: &str, size: f32, c: Colors) -> El {
        match self.logo {
            Some(logo) => icon(logo, size).color(c.text),
            None => monogram(maker, size, c),
        }
    }
}

impl Studio {
    /// The colors of the model page: the site's, light or dark as the app is.
    pub(crate) fn site(&self) -> Colors {
        palette(self.data.colors)
    }
}

#[cfg(test)]
mod tests {
    use super::{creator, palette};
    use crate::theme::Colors;

    #[test]
    fn makers_have_the_sites_colors_and_unknown_ones_are_gray() {
        assert_eq!(creator("Anthropic").color, 0x00cc_785c);
        assert_eq!(creator("anthropic").name, "Anthropic");
        assert!(creator("Kimi").logo.is_some());
        assert_eq!(creator("Nobody Yet").name, "Other");
    }

    #[test]
    fn the_palette_follows_the_app_and_near_black_creators_stay_visible() {
        for choice in ["black", "dark", "light"] {
            let app = Colors::current(choice);
            let site = palette(app);
            assert_eq!(site.dark(), app.dark(), "{choice}");
            let ink = creator("OpenAI").tone(site.dark());
            let gap = (ink.luminance() - site.background.luminance()).abs();
            assert!(gap > 0.12, "{choice}: {gap}");
        }
    }
}
