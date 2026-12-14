//! Source pages for the render check and the runtime tests only. The numbers
//! are shaped like each source's published data; none of them is real.
use omarchycode::{ModelSource, SourceEntry, SourceListing, SourceMetric, SourceReading};

type Row = (&'static str, &'static str, [Option<f64>; 10], &'static str);

const SLOP: [Row; 6] = [
    (
        "Claude Opus 5.5 (max)",
        "Anthropic",
        [
            Some(59.1),
            Some(61.4),
            Some(173_312.),
            Some(8909.7),
            Some(116.5),
            Some(1487.3),
            Some(4.),
            Some(20.),
            Some(1e6),
            Some(51.2),
        ],
        "",
    ),
    (
        "GPT-6.3 Astra (high)",
        "OpenAI",
        [
            Some(57.8),
            Some(60.2),
            Some(98_410.),
            Some(3120.4),
            Some(141.2),
            Some(697.0),
            Some(2.5),
            Some(15.),
            Some(4e5),
            Some(1.6),
        ],
        "",
    ),
    (
        "Gemini 4 Neon (high)",
        "Google",
        [
            Some(55.3),
            Some(53.9),
            Some(121_004.),
            Some(2450.8),
            Some(188.9),
            Some(640.6),
            Some(2.),
            Some(12.),
            Some(1e6),
            Some(6.8),
        ],
        "",
    ),
    (
        "Claude Opus 5.5 (low)",
        "Anthropic",
        [
            Some(34.8),
            Some(38.2),
            Some(19_059.),
            Some(979.7),
            Some(107.4),
            Some(177.5),
            Some(4.),
            Some(20.),
            Some(1e6),
            Some(51.2),
        ],
        "",
    ),
    (
        "Amazon Ergo",
        "Amazon",
        [
            Some(38.0),
            Some(36.8),
            Some(141_086.),
            Some(1417.0),
            Some(333.4),
            Some(423.2),
            Some(1.),
            Some(3.),
            Some(1e6),
            None,
        ],
        "",
    ),
    (
        "A.X-K2",
        "SK Telecom",
        [
            Some(9.0),
            Some(0.),
            Some(140_713.),
            None,
            None,
            None,
            None,
            None,
            Some(262_144.),
            None,
        ],
        "",
    ),
];

const HUB: [Row; 6] = [
    (
        "Qwen/Qwen4-35B-A3B",
        "Qwen",
        [
            Some(8.),
            Some(0.04),
            Some(0.3),
            Some(187.),
            Some(0.243),
            Some(1_048_576.),
            Some(86.9),
            None,
            None,
            Some(290_818.),
        ],
        "2026-12-04 · pull request 47 · unverified",
    ),
    (
        "moonshotai/Kimi-K3.1-Pro",
        "moonshotai",
        [
            Some(6.),
            Some(0.6),
            Some(2.5),
            Some(96.),
            Some(0.61),
            Some(524_288.),
            Some(88.4),
            Some(41.2),
            Some(78.1),
            Some(120_355.),
        ],
        "2026-11-20 · model card · unverified",
    ),
    (
        "deepseek-ai/DeepSeek-V4.1-Flash",
        "deepseek-ai",
        [
            Some(9.),
            Some(0.07),
            Some(0.28),
            Some(241.),
            Some(0.33),
            Some(1_048_576.),
            Some(84.0),
            Some(30.5),
            Some(71.6),
            Some(812_004.),
        ],
        "2026-10-29 · model card · unverified",
    ),
    (
        "zai-org/GLM-5.3",
        "zai-org",
        [
            Some(5.),
            Some(0.45),
            Some(1.9),
            Some(118.),
            Some(0.52),
            Some(262_144.),
            Some(85.2),
            Some(33.8),
            Some(76.4),
            Some(98_772.),
        ],
        "2026-11-02 · model card · unverified",
    ),
    (
        "openai/gpt-oss-120b",
        "openai",
        [
            Some(12.),
            Some(0.05),
            Some(0.25),
            Some(612.),
            Some(0.18),
            Some(131_072.),
            Some(80.1),
            Some(19.0),
            None,
            Some(4_120_331.),
        ],
        "2025-08-05 · model card · verified",
    ),
    (
        "google/gemma-4-31B-it",
        "google",
        [
            Some(4.),
            Some(0.1),
            Some(0.4),
            Some(152.),
            Some(0.29),
            Some(262_144.),
            None,
            None,
            None,
            Some(1_506_118.),
        ],
        "",
    ),
];

fn metric(label: &str, unit: &str, higher: bool, origin: &str) -> SourceMetric {
    SourceMetric {
        label: label.into(),
        unit: unit.into(),
        higher,
        origin: origin.into(),
    }
}

fn metrics(source: ModelSource) -> Vec<SourceMetric> {
    let columns: [(&str, &str, bool); 10] = if source == ModelSource::Slopalytics {
        [
            ("Intelligence", "points", true),
            ("Coding", "points", true),
            ("Tokens per task", "tokens", false),
            ("Total cost", "USD to run the index", false),
            ("Speed", "tokens/s", true),
            ("Time per task", "seconds", false),
            ("Input price", "USD / 1M tokens", false),
            ("Output price", "USD / 1M tokens", false),
            ("Context", "tokens", true),
            ("T3 Code share", "% of turns", true),
        ]
    } else {
        [
            ("Providers", "live", true),
            ("Input price", "USD / 1M tokens", false),
            ("Output price", "USD / 1M tokens", false),
            ("Speed", "tokens/s", true),
            ("First token", "seconds", false),
            ("Context", "tokens", true),
            ("GPQA Diamond", "% as reported", true),
            ("HLE", "% as reported", true),
            ("SWE-bench Verified", "% as reported", true),
            ("Downloads", "last 30 days", true),
        ]
    };
    columns
        .iter()
        .enumerate()
        .map(|(i, (label, unit, higher))| {
            let origin = match (source, i) {
                (ModelSource::Slopalytics, 9) => {
                    "T3 Code usage via Slopalytics, 2026-11-14 to 2026-12-13"
                }
                (ModelSource::Slopalytics, _) => "Artificial Analysis via Slopalytics, 2026-12-12",
                (_, 6..=8) => "Model cards on the Hugging Face Hub",
                (_, 9) => "Hugging Face Hub, read 2026-12-14",
                _ => "Hugging Face Inference Providers, read 2026-12-14",
            };
            metric(label, unit, *higher, origin)
        })
        .collect()
}

fn entry(source: ModelSource, row: &Row) -> SourceEntry {
    let (name, maker, values, card) = *row;
    let readings = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            v.map(|value| SourceReading {
                value,
                note: match (source, i) {
                    (ModelSource::Slopalytics, 9) => "all efforts".into(),
                    (ModelSource::HuggingFace, 1..=5) => "DeepInfra".into(),
                    (ModelSource::HuggingFace, 6..=8) => card.into(),
                    _ => String::new(),
                },
            })
        })
        .collect();
    SourceEntry {
        name: name.into(),
        maker: maker.into(),
        detail: if source == ModelSource::Slopalytics {
            "Released 2026-09-22".into()
        } else {
            "5 live providers".into()
        },
        url: format!("https://example.invalid/{}", name.replace(' ', "-")),
        readings,
    }
}

pub(crate) fn listing(source: ModelSource) -> SourceListing {
    let (rows, published, limits) = if source == ModelSource::Slopalytics {
        (
            &SLOP,
            "2026-12-12T23:32:40.347Z",
            vec![
                "Slopalytics has no API. These numbers are read from the snapshot in its page."
                    .to_owned(),
            ],
        )
    } else {
        (&HUB, "", vec![
            "Hugging Face publishes no overall intelligence score. Benchmark columns are what each model card reports.".to_owned(),
        ])
    };
    SourceListing {
        source,
        origin: vec![source.website().into()],
        published: published.into(),
        retrieved: "2026-12-14T03:57:36Z".into(),
        metrics: metrics(source),
        entries: rows.iter().map(|r| entry(source, r)).collect(),
        limits,
        warning: None,
    }
}
