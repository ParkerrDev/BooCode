//! A source page for the render check and the runtime tests only. The numbers
//! are shaped like Hugging Face's published data; none of them is real.
use omarchycode::{ModelSource, SourceEntry, SourceListing, SourceMetric, SourceReading};

type Row = (&'static str, &'static str, [Option<f64>; 10], &'static str);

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

fn metrics() -> Vec<SourceMetric> {
    let columns = [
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
    ];
    let origin = |i: usize| match i {
        6..=8 => "Model cards on the Hugging Face Hub",
        9 => "Hugging Face Hub, read 2026-12-14",
        _ => "Hugging Face Inference Providers, read 2026-12-14",
    };
    let columns = columns.iter().enumerate();
    columns
        .map(|(i, (label, unit, higher))| metric(label, unit, *higher, origin(i)))
        .collect()
}

fn entry(row: &Row) -> SourceEntry {
    let (name, maker, values, card) = *row;
    let note = |i: usize| match i {
        1..=5 => "DeepInfra",
        6..=8 => card,
        _ => "",
    };
    let readings = values.iter().enumerate().map(|(i, v)| {
        v.map(|value| SourceReading {
            value,
            note: note(i).into(),
        })
    });
    SourceEntry {
        name: name.into(),
        maker: maker.into(),
        detail: "5 live providers".into(),
        url: format!("https://example.invalid/{}", name.replace(' ', "-")),
        readings: readings.collect(),
    }
}

pub(crate) fn listing() -> SourceListing {
    let source = ModelSource::HuggingFace;
    SourceListing {
        source,
        origin: vec![source.website().into()],
        published: String::new(),
        retrieved: "2026-12-14T03:57:36Z".into(),
        metrics: metrics(),
        entries: HUB.iter().map(entry).collect(),
        limits: vec!["Hugging Face publishes no overall intelligence score. Benchmark columns are what each model card reports.".to_owned()],
        warning: None,
    }
}
