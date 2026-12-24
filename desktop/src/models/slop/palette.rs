//! Slopalytics's own colors: its page, and the color it gives each model.
use crate::theme::{Colors, Window};
use omarchycode::{Comparison, Variant, model_line as line};
use rune::Color;
use std::collections::BTreeMap;

/// The site's page, light or dark as the app is.
pub(in crate::models) fn colors(app: Colors) -> Colors {
    let dark = app.dark();
    let pick = |light: u32, night: u32| Color::srgb(if dark { night } else { light });
    let background = pick(0x00ff_ffff, 0x0000_0000);
    let line = pick(0x00cc_c5be, 0x0036_312d);
    Colors {
        background,
        surface: pick(0x00f8_f6f3, 0x000d_0b0a),
        rail: background,
        line,
        text: pick(0x0020_201e, 0x00ff_ffff),
        muted: pick(0x0062_5d57, 0x00aa_a39d),
        accent: pick(0x0080_6047, 0x00c5_ac98),
        tint: pick(0x00e8_e4df, 0x001c_1a18),
        signal: pick(0x0080_6047, 0x00c5_ac98),
        bubble: pick(0x00f8_f6f3, 0x000d_0b0a),
        glass: background,
        edge: line,
        canvas: background,
        corner: None,
        curve: app.curve,
        window: Window::Solid,
        error: app.error,
    }
}

/// The part of the site's list a model is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Group {
    Frontier,
    Notable,
    Other,
}

/// One line of models, light and dark color, and whether it is on at first.
type Known = (&'static str, u32, u32, bool);

/// By line and not by version, so a new release keeps its line's color.
const FRONTIER: [Known; 9] = [
    ("gpt-astra", 0x0030_3840, 0x00f1_f3f5, true),
    ("gpt-sol", 0x0058_6878, 0x00c5_cbd3, true),
    ("gpt-luna", 0x0074_8292, 0x0093_9daa, true),
    ("claude-sonnet", 0x00bd_6948, 0x00f0_b99f, true),
    ("claude-opus", 0x00ae_5235, 0x00df_9477, true),
    ("claude-fable", 0x0090_3e2b, 0x00cc_785c, true),
    ("claude-haiku", 0x00c4_805f, 0x00b9_8a74, false),
    ("gemini-helium", 0x0000_8064, 0x004a_deac, true),
    ("gemini-neon", 0x004d_7c0f, 0x00a3_e635, true),
];

const NOTABLE: [Known; 5] = [
    ("muse-spark-open", 0x0023_6bbd, 0x005e_a4ff, false),
    ("kimi-k3-pro", 0x00ab_3f83, 0x00ee_86c4, false),
    ("deepseek-flash", 0x0015_7d83, 0x0052_cdd2, false),
    ("step-preview", 0x0000_8c83, 0x0000_f5e7, false),
    ("reflection-beam", 0x0048_6d30, 0x00a8_cd79, false),
];

const MAKERS: [(&str, u32, u32); 12] = [
    ("OpenAI", 0x0030_3840, 0x00f1_f3f5),
    ("Anthropic", 0x00ae_5235, 0x00df_9477),
    ("Google", 0x0021_8347, 0x0056_ca80),
    ("SpaceXAI", 0x006d_55bd, 0x009b_94ee),
    ("Meta", 0x0023_6bbd, 0x005e_a4ff),
    ("Kimi", 0x00ab_3f83, 0x00ee_86c4),
    ("Z.ai", 0x008e_7318, 0x00ec_d36e),
    ("DeepSeek", 0x0015_7d83, 0x0052_cdd2),
    ("Xiaomi", 0x00b8_5212, 0x00ff_8b45),
    ("StepFun", 0x0000_8c83, 0x0000_f5e7),
    ("InclusionAI", 0x002d_72a0, 0x0073_bff1),
    ("Reflection", 0x0048_6d30, 0x00a8_cd79),
];

/// One model with its measured efforts, weakest first.
#[derive(Clone, Debug)]
pub(super) struct Line<'a> {
    /// The model's ID without its effort.
    pub(super) key: String,
    /// Its name as the site shortens it, "Opus 5.6".
    pub(super) name: String,
    pub(super) maker: &'a str,
    pub(super) group: Group,
    pub(super) first: bool,
    pub(super) efforts: Vec<&'a Variant>,
    paint: (u32, u32),
}

impl Line<'_> {
    pub(super) fn color(&self, dark: bool) -> Color {
        Color::srgb(if dark { self.paint.1 } else { self.paint.0 })
    }
}

/// The ID of a model without the effort at its end.
fn family(v: &Variant) -> &str {
    let effort = v.effort().to_ascii_lowercase();
    let short = v.id.strip_suffix(effort.as_str());
    short
        .filter(|_| !effort.is_empty())
        .and_then(|id| id.strip_suffix('-'))
        .unwrap_or(&v.id)
}

/// How hard an effort works, for the order along a line.
pub(super) fn rank(effort: &str) -> u8 {
    match effort.to_ascii_lowercase().as_str() {
        "none" | "non-reasoning" => 0,
        "minimal" => 1,
        "low" => 2,
        "medium" => 3,
        "xhigh" => 5,
        "max" => 6,
        "ultra" | "persistent" => 7,
        _ => 4,
    }
}

/// The level a variant is left out by, in the words of the site's list.
pub(super) fn level(v: &Variant) -> &'static str {
    match rank(v.effort()) {
        0 => "none",
        1 => "minimal",
        2 => "low",
        3 => "medium",
        5 => "xhigh",
        6 => "max",
        7 => "persistent",
        _ => "high",
    }
}

/// Every model with a score, the site's own groups first. Of a known line
/// only the newest release counts as known.
pub(super) fn lines(list: &Comparison) -> Vec<Line<'_>> {
    let mut found: BTreeMap<&str, Line<'_>> = BTreeMap::new();
    let measured = |v: &&Variant| v.all.intelligence.is_some() && !v.deprecated;
    for v in list.variants.iter().take(2000).filter(measured) {
        let key = family(v);
        let entry = found.entry(key).or_insert_with(|| Line {
            key: key.to_owned(),
            name: v.model().trim_start_matches("Claude ").to_owned(),
            maker: &v.maker,
            group: Group::Other,
            first: false,
            efforts: Vec::new(),
            paint: maker(&v.maker),
        });
        entry.efforts.push(v);
    }
    for (group, known) in [
        (Group::Frontier, FRONTIER.as_slice()),
        (Group::Notable, NOTABLE.as_slice()),
    ] {
        for (name, light, dark, first) in known {
            let newest = found
                .values_mut()
                .filter(|l| line(&l.key).0 == *name)
                .max_by_key(|l| line(&l.key).1);
            if let Some(l) = newest {
                (l.group, l.first, l.paint) = (group, *first, (*light, *dark));
            }
        }
    }
    let mut all: Vec<Line<'_>> = found.into_values().collect();
    for l in &mut all {
        l.efforts.sort_by_key(|v| rank(v.effort()));
    }
    let place = |l: &Line<'_>| {
        let known = FRONTIER.iter().chain(&NOTABLE);
        let mut names = known.map(|k| k.0);
        names.position(|n| l.group != Group::Other && n == line(&l.key).0)
    };
    all.sort_by(|a, b| {
        let best = |l: &Line<'_>| {
            l.efforts
                .iter()
                .filter_map(|v| v.all.intelligence)
                .fold(0., f64::max)
        };
        (a.group, place(a))
            .cmp(&(b.group, place(b)))
            .then_with(|| best(b).total_cmp(&best(a)))
    });
    all
}

fn maker(name: &str) -> (u32, u32) {
    let known = MAKERS.iter().find(|m| m.0.eq_ignore_ascii_case(name));
    known.map_or((0x0063_7082, 0x00a4_adb9), |m| (m.1, m.2))
}
