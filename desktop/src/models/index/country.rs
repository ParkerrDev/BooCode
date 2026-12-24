//! Where a maker is from, as the site's "By Country" tab colors it.
use super::View;
use crate::models::site::creator;
use omarchycode::Variant;
use rune::Color;

fn hex(color: u32) -> Color {
    Color::srgb(color)
}

fn country(maker: &str) -> (&'static str, Color) {
    match maker {
        "Anthropic"
        | "OpenAI"
        | "Google"
        | "Meta"
        | "NVIDIA"
        | "Amazon"
        | "IBM"
        | "Microsoft"
        | "SpaceXAI"
        | "Thinking Machines"
        | "Liquid AI"
        | "Reflection"
        | "Arcee AI"
        | "Allen Institute for AI"
        | "Perplexity"
        | "ServiceNow"
        | "Nous Research"
        | "Prime Intellect"
        | "Inception"
        | "Reka AI"
        | "Deep Cogito"
        | "Subquadratic" => ("United States", hex(0x000a_1f44)),
        "Alibaba"
        | "DeepSeek"
        | "Kimi"
        | "Z.ai"
        | "MiniMax"
        | "Tencent"
        | "Baidu"
        | "Xiaomi"
        | "StepFun"
        | "InclusionAI"
        | "China Mobile"
        | "OpenBMB"
        | "Nanbeige"
        | "LongCat"
        | "KwaiKAT"
        | "Joy Future Academy"
        | "Shanghai Innovation Institute" => ("China", hex(0x00c0_0000)),
        "Mistral" => ("France", hex(0x00ff_7a00)),
        "Upstage" | "LG AI Research" | "SK Telecom" | "Korea Telecom" | "Naver"
        | "Motif Technologies" | "Trillion Labs" => ("South Korea", hex(0x0014_65d8)),
        "Cohere" => ("Canada", hex(0x00d1_8ee2)),
        "AI21 Labs" => ("Israel", hex(0x004f_9ee8)),
        "TII UAE" | "Institute of Foundation Models" => ("United Arab Emirates", hex(0x0000_843d)),
        "Sarvam" => ("India", hex(0x00ff_9933)),
        "Swiss AI Initiative" => ("Switzerland", hex(0x00e0_6c75)),
        "Multiverse Computing" => ("Spain", hex(0x00f1_bf00)),
        _ => ("Other", hex(0x0080_8080)),
    }
}

/// A color that stays apart from a dark page.
fn lifted(color: Color, dark: bool) -> Color {
    if dark && color.luminance() < 0.09 {
        color.mix(Color::WHITE, 0.45)
    } else {
        color
    }
}

impl View {
    /// What a bar stands for in this view, with its color.
    pub(super) fn paint(self, v: &Variant, dark: bool) -> (&'static str, Color) {
        match self {
            Self::Creator => {
                let maker = creator(&v.maker);
                (maker.name, maker.tone(dark))
            }
            Self::Weights if v.open => ("Open Weights", hex(0x004b_a3ff)),
            Self::Weights => ("Proprietary", if dark { hex(0x00a3_a3a3) } else { hex(0) }),
            Self::Country => {
                let (name, color) = country(&v.maker);
                (name, lifted(color, dark))
            }
        }
    }
}
