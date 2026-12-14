//! Hugging Face: the open models its Inference Providers serve, from the
//! public router list, joined with Hub metadata and the benchmark results
//! that model cards report. The Hub's results are self-reported, so each one
//! keeps its card, date and whether Hugging Face verified it.
use super::{Entry, Listing, Metric, Reading, Source, clean, download, now};
use crate::{Error, Result};
use serde_json::Value;
use std::collections::BTreeMap;

const ROUTER: &str = "https://router.huggingface.co/v1/models";
const HUB: [&str; 2] = [
    "https://huggingface.co/api/models?inference_provider=all&pipeline_tag=text-generation&limit=100&expand%5B%5D=downloads&expand%5B%5D=evalResults",
    "https://huggingface.co/api/models?inference_provider=all&pipeline_tag=image-text-to-text&limit=100&expand%5B%5D=downloads&expand%5B%5D=evalResults",
];
const LIMIT: u64 = 8_388_608;

/// Benchmarks shown as columns: label, Hub dataset and, when it matters, task.
const BENCHMARKS: [(&str, &str, &str); 3] = [
    ("GPQA Diamond", "Idavidrein/gpqa", "diamond"),
    ("HLE", "cais/hle", "hle"),
    ("SWE-bench Verified", "SWE-bench/SWE-bench_Verified", ""),
];

pub(super) fn fetch() -> Result<Listing> {
    let router: Value = serde_json::from_str(&download(ROUTER, LIMIT, 30)?)?;
    let mut hub = Vec::new();
    let mut limits = Vec::new();
    for url in HUB {
        match download(url, LIMIT, 30).and_then(|raw| Ok(serde_json::from_str::<Value>(&raw)?)) {
            Ok(Value::Array(rows)) => hub.extend(rows.into_iter().take(200)),
            Ok(_) => limits.push("The Hub returned an unexpected model list.".to_owned()),
            Err(e) => limits.push(format!("Hub details could not be read: {e}")),
        }
    }
    let mut origin = vec![ROUTER.to_owned()];
    origin.extend(HUB.map(str::to_owned));
    build(&router, &hub, origin, limits)
}

fn metric(label: &str, unit: &str, higher: bool, origin: &str) -> Metric {
    Metric {
        label: label.into(),
        unit: unit.into(),
        higher,
        origin: origin.into(),
    }
}

fn metrics(read: &str) -> Vec<Metric> {
    let router = format!("Hugging Face Inference Providers, read {read}");
    let hub = format!("Hugging Face Hub, read {read}");
    let cards = "Model cards on the Hugging Face Hub";
    let mut list = vec![
        metric("Providers", "live", true, &router),
        metric("Input price", "USD / 1M tokens", false, &router),
        metric("Output price", "USD / 1M tokens", false, &router),
        metric("Speed", "tokens/s", true, &router),
        metric("First token", "seconds", false, &router),
        metric("Context", "tokens", true, &router),
    ];
    list.extend(BENCHMARKS.map(|(label, ..)| metric(label, "% as reported", true, cards)));
    list.push(metric("Downloads", "last 30 days", true, &hub));
    list
}

pub(super) fn build(
    router: &Value,
    hub: &[Value],
    origin: Vec<String>,
    mut limits: Vec<String>,
) -> Result<Listing> {
    let models = router
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::Invalid("Hugging Face returned no model list".into()))?;
    let details: BTreeMap<&str, &Value> = hub
        .iter()
        .take(400)
        .filter_map(|m| Some((m.get("id")?.as_str()?, m)))
        .collect();
    let retrieved = now();
    let read = retrieved
        .split_once('T')
        .map_or(retrieved.as_str(), |(d, _)| d);
    limits.extend([
        "Hugging Face publishes no overall intelligence score. Benchmark columns are what each model card reports.".to_owned(),
        "Prices, speed and first token are the best live provider for each model.".to_owned(),
    ]);
    let entries = models
        .iter()
        .take(400)
        .filter_map(|m| entry(m, details.get(m.get("id")?.as_str()?).copied()))
        .collect();
    Ok(Listing {
        source: Source::HuggingFace,
        origin,
        published: String::new(),
        metrics: metrics(read),
        retrieved,
        entries,
        limits,
        warning: None,
    })
}

fn number(v: &Value, pointer: &str) -> Option<f64> {
    v.pointer(pointer)?
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.)
}

/// The best value among live providers, named by provider.
fn best(providers: &[&Value], pointer: &str, higher: bool, scale: f64) -> Option<Reading> {
    providers
        .iter()
        .filter_map(|p| Some((number(p, pointer)? * scale, p)))
        .reduce(|a, b| {
            let order = b.0.total_cmp(&a.0);
            if (higher && order.is_gt()) || (!higher && order.is_lt()) {
                b
            } else {
                a
            }
        })
        .map(|(value, p)| Reading {
            value,
            note: p
                .get("provider_name")
                .or_else(|| p.get("provider"))
                .and_then(Value::as_str)
                .map(clean)
                .unwrap_or_default(),
        })
}

fn entry(model: &Value, hub: Option<&Value>) -> Option<Entry> {
    let id = clean(model.get("id")?.as_str()?);
    let safe = id.len() <= 128
        && id.split('/').count() == 2
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'));
    if !safe || id.contains("..") {
        return None;
    }
    let providers: Vec<&Value> = model
        .get("providers")
        .and_then(Value::as_array)
        .map(|all| {
            all.iter()
                .take(64)
                .filter(|p| p.get("status").and_then(Value::as_str) == Some("live"))
                .collect()
        })
        .unwrap_or_default();
    let count = u32::try_from(providers.len()).unwrap_or(u32::MAX);
    let mut readings = vec![
        Some(Reading {
            value: f64::from(count),
            note: String::new(),
        }),
        best(&providers, "/pricing/input", false, 1.),
        best(&providers, "/pricing/output", false, 1.),
        best(&providers, "/throughput", true, 1.),
        best(&providers, "/first_token_latency_ms", false, 0.001),
        best(&providers, "/context_length", true, 1.),
    ];
    readings
        .extend(BENCHMARKS.map(|(_, dataset, task)| hub.and_then(|h| result(h, dataset, task))));
    readings.push(
        hub.and_then(|h| number(h, "/downloads"))
            .map(|value| Reading {
                value,
                note: String::new(),
            }),
    );
    let maker = model
        .get("owned_by")
        .and_then(Value::as_str)
        .map(clean)
        .unwrap_or_default();
    Some(Entry {
        detail: format!("{count} live provider{}", if count == 1 { "" } else { "s" }),
        url: format!("https://huggingface.co/{id}"),
        name: id,
        maker,
        readings,
    })
}

/// One model card result. A merged result beats a pull request, a verified one
/// beats an unverified one, and a newer one beats an older one.
fn result(model: &Value, dataset: &str, task: &str) -> Option<Reading> {
    let results = model.get("evalResults")?.as_array()?;
    let pick = results
        .iter()
        .take(256)
        .filter_map(|r| {
            let data = r.get("data")?;
            let found = data.pointer("/dataset/id")?.as_str()?;
            let kind = data
                .pointer("/dataset/task_id")
                .and_then(Value::as_str)
                .unwrap_or("");
            let value = number(data, "/value").filter(|v| *v <= 100.)?;
            (found == dataset && (task.is_empty() || kind == task)).then_some((r, data, value))
        })
        .max_by_key(|(r, data, _)| {
            (
                r.get("pullRequest").is_none(),
                r.get("verified") == Some(&Value::Bool(true)),
                data.get("date")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
            )
        })?;
    let (record, data, value) = pick;
    Some(Reading {
        value,
        note: card_note(record, data),
    })
}

fn card_note(record: &Value, data: &Value) -> String {
    let stamp = data.get("date").and_then(Value::as_str).unwrap_or("");
    let day = stamp.split_once('T').map_or(stamp, |(d, _)| d);
    let place = record
        .get("pullRequest")
        .and_then(Value::as_u64)
        .map_or_else(|| "model card".to_owned(), |n| format!("pull request {n}"));
    let checked = if record.get("verified") == Some(&Value::Bool(true)) {
        "verified"
    } else {
        "unverified"
    };
    let mut note = format!(
        "{} · {place} · {checked}",
        if day.is_empty() { "undated" } else { day }
    );
    if let Some(extra) = data.get("notes").and_then(Value::as_str).map(clean) {
        let extra: String = extra.chars().take(160).collect();
        if !extra.trim().is_empty() {
            note = format!("{note}. {}", extra.trim());
        }
    }
    note
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn providers_and_model_cards_keep_who_reported_each_number() -> Result<()> {
        let router = json!({"data":[
            {"id":"Lab/Open-1","owned_by":"Lab","providers":[
                {"provider":"a","provider_name":"Alpha","status":"live","pricing":{"input":0.2,"output":0.9},"throughput":80,"first_token_latency_ms":900,"context_length":131_072},
                {"provider":"b","provider_name":"Beta","status":"live","pricing":{"input":0.1,"output":1.2},"throughput":140,"first_token_latency_ms":400},
                {"provider":"c","provider_name":"Gamma","status":"offline","pricing":{"input":0.01},"throughput":900}
            ]},
            {"id":"Lab/Closed","owned_by":"Lab","providers":[]},
            {"id":"../evil","providers":[]}
        ]});
        let hub = [json!({"id":"Lab/Open-1","downloads":1234,"evalResults":[
            {"filename":"a.yaml","verified":false,"pullRequest":2,"data":{"dataset":{"id":"Idavidrein/gpqa","task_id":"diamond"},"value":91.0,"date":"2026-12-09T15:42:21.000Z"}},
            {"filename":"b.yaml","verified":false,"data":{"dataset":{"id":"Idavidrein/gpqa","task_id":"diamond"},"value":88.5,"date":"2026-11-01T00:00:00.000Z","notes":"Thinking mode."}},
            {"filename":"c.yaml","error":"invalid"},
            {"filename":"d.yaml","verified":true,"data":{"dataset":{"id":"cais/hle","task_id":"hle"},"value":140}}
        ]})];
        let listing = build(&router, &hub, vec![ROUTER.into()], vec![])?;
        assert_eq!(listing.entries.len(), 2);
        assert_eq!(listing.published, "");
        let open = listing
            .entries
            .first()
            .ok_or_else(|| Error::Invalid("open".into()))?;
        let value = |i: usize| open.reading(i).map(|r| (r.value, r.note.clone()));
        assert_eq!(value(0), Some((2., String::new())));
        assert_eq!(value(1), Some((0.1, "Beta".into())));
        assert_eq!(value(2), Some((0.9, "Alpha".into())));
        assert_eq!(value(3), Some((140., "Beta".into())));
        assert_eq!(value(4), Some((0.4, "Beta".into())));
        assert_eq!(value(5), Some((131_072., "Alpha".into())));
        assert_eq!(
            value(6),
            Some((
                88.5,
                "2026-11-01 · model card · unverified. Thinking mode.".into()
            ))
        );
        assert_eq!(value(7), None, "a score above 100 is not a percentage");
        assert_eq!(value(8), None);
        assert_eq!(value(9), Some((1234., String::new())));
        let closed = listing
            .entries
            .get(1)
            .ok_or_else(|| Error::Invalid("closed".into()))?;
        assert_eq!(closed.reading(0).map(|r| r.value), Some(0.));
        assert!(closed.readings.iter().skip(1).all(Option::is_none));
        assert_eq!(closed.detail, "0 live providers");
        Ok(())
    }
}
