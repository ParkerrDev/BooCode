//! Render captures of the model charts: the composer's popup and the page.
//! The numbers only look like the published ones. None is real.
use crate::{Studio, check::click, picker::Input};
use anyhow::Result;
use omarchycode::{Comparison, Task, Variant};
use rune::Runtime;

/// Name, maker, ID, score, dollars per task, and whether it is open.
type Row = (
    &'static str,
    &'static str,
    &'static str,
    f64,
    Option<f64>,
    bool,
);

const ROWS: [Row; 39] = [
    (
        "Claude Opus 5.6 (max)",
        "Anthropic",
        "claude-opus-5-6",
        65.1,
        Some(11.6),
        false,
    ),
    (
        "Claude Opus 5.6 (xhigh)",
        "Anthropic",
        "claude-opus-5-6-xhigh",
        62.4,
        Some(3.5),
        false,
    ),
    (
        "Claude Opus 5.6 (medium)",
        "Anthropic",
        "claude-opus-5-6-medium",
        59.2,
        Some(1.6),
        false,
    ),
    (
        "Claude Fable 5.2 (max)",
        "Anthropic",
        "claude-fable-5-2",
        61.9,
        Some(33.),
        false,
    ),
    (
        "Claude Fable 5.2 (high)",
        "Anthropic",
        "claude-fable-5-2-high",
        58.3,
        Some(11.),
        false,
    ),
    (
        "Claude Fable 5.2 (low)",
        "Anthropic",
        "claude-fable-5-2-low",
        50.6,
        Some(3.8),
        false,
    ),
    (
        "GPT-6.3 Astra (max)",
        "OpenAI",
        "gpt-6-3-astra",
        61.3,
        Some(8.1),
        false,
    ),
    (
        "GPT-6.3 Astra (xhigh)",
        "OpenAI",
        "gpt-6-3-astra-xhigh",
        58.8,
        Some(3.4),
        false,
    ),
    (
        "GPT-6.3 Astra (high)",
        "OpenAI",
        "gpt-6-3-astra-high",
        57.6,
        Some(2.4),
        false,
    ),
    (
        "GPT-6.3 Astra (medium)",
        "OpenAI",
        "gpt-6-3-astra-medium",
        53.5,
        Some(1.2),
        false,
    ),
    (
        "GPT-6.3 Astra (low)",
        "OpenAI",
        "gpt-6-3-astra-low",
        38.6,
        Some(0.41),
        false,
    ),
    (
        "Claude Sonnet 5.6 (max)",
        "Anthropic",
        "claude-sonnet-5-6",
        59.3,
        Some(7.8),
        false,
    ),
    (
        "Claude Sonnet 5.6 (high)",
        "Anthropic",
        "claude-sonnet-5-6-high",
        54.1,
        Some(1.4),
        false,
    ),
    (
        "Claude Sonnet 5.6 (low)",
        "Anthropic",
        "claude-sonnet-5-6-low",
        45.9,
        Some(0.55),
        false,
    ),
    (
        "Gemini 4 Neon (xhigh)",
        "Google",
        "gemini-4-neon",
        59.1,
        Some(7.5),
        false,
    ),
    (
        "Gemini 4 Neon (medium)",
        "Google",
        "gemini-4-neon-medium",
        50.4,
        Some(2.2),
        false,
    ),
    (
        "Gemini 4 Neon (low)",
        "Google",
        "gemini-4-neon-low",
        38.8,
        Some(1.),
        false,
    ),
    (
        "Gemini 4 Carbon (high)",
        "Google",
        "gemini-4-carbon",
        55.2,
        Some(5.1),
        false,
    ),
    (
        "Gemini Helium (xhigh)",
        "Google",
        "gemini-helium",
        54.7,
        Some(3.8),
        false,
    ),
    (
        "Gemini Helium (medium)",
        "Google",
        "gemini-helium-medium",
        39.9,
        Some(0.91),
        false,
    ),
    (
        "Gemini Helium (minimal)",
        "Google",
        "gemini-helium-minimal",
        20.8,
        Some(0.15),
        false,
    ),
    (
        "GPT-6.2 Sol (max)",
        "OpenAI",
        "gpt-6-2-sol",
        53.8,
        Some(1.1),
        false,
    ),
    (
        "GPT-6.2 Sol (high)",
        "OpenAI",
        "gpt-6-2-sol-high",
        47.9,
        Some(0.47),
        false,
    ),
    (
        "GPT-6.2 Sol (low)",
        "OpenAI",
        "gpt-6-2-sol-low",
        35.9,
        Some(0.22),
        false,
    ),
    (
        "GPT-6.1 Terra (max)",
        "OpenAI",
        "gpt-6-1-terra",
        47.,
        Some(2.9),
        false,
    ),
    (
        "Muse Wonder Full (max)",
        "Meta",
        "muse-wonder-full",
        46.4,
        None,
        false,
    ),
    (
        "Kimi K3.1 Pro (max)",
        "Kimi",
        "kimi-k3-1-pro",
        43.1,
        Some(0.9),
        true,
    ),
    (
        "MiniMax-M4 (max)",
        "MiniMax",
        "minimax-m4",
        42.7,
        Some(0.6),
        true,
    ),
    ("Qwen4 Max", "Alibaba", "qwen4-max", 39.2, Some(0.8), false),
    (
        "DeepSeek V4.1 Flash 1214 (max)",
        "DeepSeek",
        "deepseek-v4-1-flash",
        37.6,
        Some(0.1),
        true,
    ),
    ("GLM-5.4 (max)", "Z.ai", "glm-5-4", 37.2, Some(0.7), true),
    (
        "Mistral 5 Flash (max)",
        "Mistral",
        "mistral-5-0-flash",
        36.6,
        Some(0.4),
        true,
    ),
    (
        "Amazon Ergo",
        "Amazon",
        "amazon-ergo",
        35.,
        Some(0.5),
        false,
    ),
    (
        "Claude Haiku 5.5 (max)",
        "Anthropic",
        "claude-haiku-5-5",
        34.1,
        Some(0.6),
        false,
    ),
    (
        "Grok 4.7 (xhigh)",
        "SpaceXAI",
        "grok-4-7",
        34.,
        Some(1.2),
        false,
    ),
    (
        "GPT-6 Luna (max)",
        "OpenAI",
        "gpt-6-luna",
        24.3,
        Some(0.27),
        false,
    ),
    (
        "GPT-6 Luna (low)",
        "OpenAI",
        "gpt-6-luna-low",
        16.2,
        Some(0.05),
        false,
    ),
    (
        "Qwen4 35B A3B (xhigh)",
        "Alibaba",
        "qwen4-35b-a3b",
        23.8,
        Some(0.08),
        true,
    ),
    (
        "Nemotron 3.5 Super VL",
        "NVIDIA",
        "nemotron-3-5-super-vl",
        12.6,
        Some(0.05),
        true,
    ),
];

pub fn board() -> Comparison {
    let variant = |(name, maker, id, score, cost, open): Row| Variant {
        id: id.into(),
        name: name.into(),
        maker: maker.into(),
        released: "2026-12-01".into(),
        open,
        all: Task {
            intelligence: Some(score),
            cost,
            cost_total: cost.map(|n| n * 814.),
            tokens: cost.map(|n| n * 22_000.),
            tokens_total: cost.map(|n| n * 17_900_000.),
            time: cost.map(|n| 90. + n * 160.),
        },
        code: Task {
            intelligence: Some(score - 2.),
            cost: cost.map(|n| n * 1.2),
            ..Task::default()
        },
        speed: Some(96.),
        input: cost.map(|_| 4.),
        output: cost.map(|_| 20.),
        context: Some(1_000_000.),
        ..Variant::default()
    };
    Comparison {
        source: "https://slopalytics.com/".into(),
        retrieved: "2026-12-22T09:00:00Z".into(),
        published: "2026-12-22T08:44:00Z".into(),
        variants: ROWS.into_iter().map(variant).collect(),
        warning: None,
    }
}

fn theme(rt: &mut Runtime<Studio>, name: &'static str) {
    rt.update(move |s, tx| {
        s.data.colors = crate::theme::Colors::current(name);
        tx.settle();
    });
    rt.frame(0.);
}

fn step(rt: &mut Runtime<Studio>, input: Input) {
    rt.update(move |s, tx| {
        s.act(crate::Action::Pick(input), tx);
        tx.settle();
    });
    rt.frame(0.);
}

type Capture<'a> = &'a mut dyn FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>;

/// Both sites' charts in the popup, with what opens over them.
pub fn analysis_samples(rt: &mut Runtime<Studio>, capture: Capture<'_>) -> Result<()> {
    let colors = rt.state.data.colors;
    for (look, name) in [("light", "index-light"), ("black", "index")] {
        theme(rt, look);
        click(rt, "pane-1/model")?;
        rt.update(|s, tx| {
            s.accept_scores(crate::models::scores::Update::Board(Ok(board())));
            tx.settle();
        });
        rt.frame(0.);
        capture(rt, name, 1420, 900)?;
        rt.update(Studio::dismiss);
        rt.frame(0.);
    }
    click(rt, "pane-1/model")?;
    click(rt, "index-models")?;
    capture(rt, "index-picker", 1420, 900)?;
    rt.update(|s, tx| {
        s.selector.index.close();
        tx.settle();
    });
    rt.frame(0.);
    click(rt, "bar-gpt-6-3-astra")?;
    capture(rt, "index-model", 1420, 900)?;
    rt.update(|s, tx| {
        s.selector.index.close();
        tx.settle();
    });
    rt.frame(0.);
    click(rt, "index-view-Country")?;
    capture(rt, "index-country", 1420, 900)?;
    click(rt, "index-view-Creator")?;
    slop_samples(rt, capture)?;
    rt.update(move |s, tx| {
        s.data.colors = colors;
        tx.settle();
    });
    rt.frame(0.);
    Ok(())
}

fn slop_samples(rt: &mut Runtime<Studio>, capture: Capture<'_>) -> Result<()> {
    use crate::models::slop::{Chart, Step};
    click(rt, "popup-Slopalytics")?;
    capture(rt, "slopalytics", 1420, 900)?;
    step(rt, Input::Slop(Step::Pareto));
    click(rt, "slop-models")?;
    capture(rt, "slopalytics-models", 1420, 900)?;
    step(rt, Input::Slop(Step::Menu));
    step(rt, Input::Slop(Step::Chart(Chart::CostTask)));
    capture(rt, "slopalytics-cost", 1420, 900)?;
    theme(rt, "light");
    step(rt, Input::Slop(Step::Chart(Chart::Cost)));
    capture(rt, "slopalytics-light", 1420, 900)?;
    click(rt, "popup-Analysis")?;
    rt.update(Studio::dismiss);
    rt.frame(0.);
    Ok(())
}
