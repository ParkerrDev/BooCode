//! Slopalytics compiles Artificial Analysis runs into tokens, cost and time
//! per task, and publishes how often T3 Code users pick each model. It has no
//! API: the model snapshot is a literal in the page's script, and the usage
//! is a public JSON file.
use super::{Entry, Listing, Metric, Reading, Source, clean, download, literal, now};
use crate::{Error, Result, check};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const HOME: &str = "https://slopalytics.com/";
const USAGE: &str = "https://slopalytics.com/data/t3-usage.json";
const LIMIT: u64 = 8_388_608;

/// Label, unit, whether larger is better, and the snapshot field.
const COLUMNS: [(&str, &str, bool, &str); 9] = [
    ("Intelligence", "points", true, "/intelligence"),
    ("Coding", "points", true, "/code/intelligence"),
    ("Tokens per task", "tokens", false, "/tokens"),
    ("Total cost", "USD to run the index", false, "/costTotal"),
    ("Speed", "tokens/s", true, "/speed"),
    ("Time per task", "seconds", false, "/time"),
    ("Input price", "USD / 1M tokens", false, "/inputPrice"),
    ("Output price", "USD / 1M tokens", false, "/outputPrice"),
    ("Context", "tokens", true, "/context"),
];

pub(super) fn fetch() -> Result<Listing> {
    let page = download(HOME, 65_536, 15)?;
    let script = bundle(&page)?;
    let code = download(&script, LIMIT, 30)?;
    let snapshot = literal::object_at(&code, "{fetchedAt:`")?;
    let usage = download(USAGE, LIMIT, 30).and_then(|raw| Usage::parse(&raw));
    build(&snapshot, usage, vec![HOME.into(), script, USAGE.into()])
}

/// The address of the page's script, which holds the model snapshot.
fn bundle(page: &str) -> Result<String> {
    let (_, rest) = page
        .split_once("src=\"/assets/")
        .ok_or_else(|| Error::Invalid("Slopalytics changed its page format (no script)".into()))?;
    let name = rest.split('"').next().unwrap_or_default();
    check(
        name.len() <= 64
            && name.rsplit_once('.').is_some_and(|(_, ext)| ext == "js")
            && !name.contains("..")
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')),
        "Slopalytics changed its page format (script name)",
    )?;
    Ok(format!("{HOME}assets/{name}"))
}

/// T3 Code usage by model: the average daily share of all turns.
#[derive(Debug)]
pub(super) struct Usage {
    shares: BTreeMap<String, f64>,
    window: String,
}

fn normal(name: &str) -> String {
    name.split_whitespace()
        .take(16)
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

impl Usage {
    pub(super) fn parse(raw: &str) -> Result<Self> {
        let data: Value = serde_json::from_str(raw)?;
        check(
            data.get("schemaVersion") == Some(&Value::from(4)),
            "Unsupported T3 Code usage format",
        )?;
        let rows = data
            .get("models")
            .and_then(Value::as_array)
            .ok_or_else(|| Error::Invalid("T3 Code usage has no models".into()))?;
        let mut totals: BTreeMap<String, f64> = BTreeMap::new();
        let mut days = BTreeSet::new();
        for row in rows.iter().take(200_000) {
            let day = row.get("day").and_then(Value::as_str);
            let model = row.get("model").and_then(Value::as_str);
            let turns = row.get("turns").and_then(Value::as_f64);
            let (Some(day), Some(model), Some(turns)) = (day, model, turns) else {
                continue;
            };
            if turns.is_finite() && turns >= 0. && day.len() == 10 {
                days.insert(day.to_owned());
                *totals.entry(normal(model)).or_default() += turns;
            }
        }
        let count = u32::try_from(days.len()).unwrap_or(u32::MAX);
        let (Some(first), Some(last)) = (days.first(), days.last()) else {
            return Err(Error::Invalid("T3 Code usage has no days".into()));
        };
        // Each day's turns are reported per 100,000 turns across all harnesses.
        let scale = f64::from(count) * 1000.;
        Ok(Self {
            window: format!("{first} to {last}"),
            shares: totals.into_iter().map(|(k, t)| (k, t / scale)).collect(),
        })
    }

    /// T3 Code names Claude models without the maker, as in "Opus 5.5".
    fn share(&self, name: &str) -> Option<f64> {
        let name = normal(name);
        let short = name.strip_prefix("claude ").unwrap_or(&name);
        self.shares
            .get(&name)
            .or_else(|| self.shares.get(short))
            .copied()
    }
}

fn day(stamp: &str) -> &str {
    stamp.split_once('T').map_or(stamp, |(d, _)| d)
}

pub(super) fn build(
    snapshot: &Value,
    usage: Result<Usage>,
    origin: Vec<String>,
) -> Result<Listing> {
    let models = snapshot
        .get("models")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::Invalid("Slopalytics snapshot has no models".into()))?;
    let published = snapshot
        .get("fetchedAt")
        .and_then(Value::as_str)
        .map(clean)
        .unwrap_or_default();
    let base = format!("Artificial Analysis via Slopalytics, {}", day(&published));
    let mut metrics: Vec<Metric> = COLUMNS
        .iter()
        .map(|(label, unit, higher, _)| Metric {
            label: (*label).into(),
            unit: (*unit).into(),
            higher: *higher,
            origin: base.clone(),
        })
        .collect();
    let mut limits = vec![
        "Slopalytics has no API. These numbers are read from the snapshot in its page.".to_owned(),
        "Models it marks deprecated are left out.".to_owned(),
        "T3 Code share counts every effort of a model and shows only where T3 Code uses the same model name."
            .to_owned(),
    ];
    let usage = usage
        .map_err(|e| limits.push(format!("T3 Code usage could not be read: {e}")))
        .ok();
    metrics.push(Metric {
        label: "T3 Code share".into(),
        unit: "% of turns".into(),
        higher: true,
        origin: usage.as_ref().map_or_else(
            || "T3 Code usage via Slopalytics, not read".into(),
            |u| format!("T3 Code usage via Slopalytics, {}", u.window),
        ),
    });
    let entries = models
        .iter()
        .take(2000)
        .filter(|m| m.get("deprecated") != Some(&Value::Bool(true)))
        .filter_map(|m| entry(m, usage.as_ref()))
        .collect();
    Ok(Listing {
        source: Source::Slopalytics,
        origin,
        published,
        retrieved: now(),
        metrics,
        entries,
        limits,
        warning: None,
    })
}

fn text(model: &Value, key: &str) -> String {
    model
        .get(key)
        .and_then(Value::as_str)
        .map(clean)
        .unwrap_or_default()
}

fn entry(model: &Value, usage: Option<&Usage>) -> Option<Entry> {
    let name = text(model, "variant");
    let family = text(model, "name");
    let mut readings: Vec<Option<Reading>> = COLUMNS
        .iter()
        .map(|column| {
            let value = model.pointer(column.3)?.as_f64()?;
            (value.is_finite() && value >= 0.).then(|| Reading {
                value,
                note: String::new(),
            })
        })
        .collect();
    readings.push(usage.and_then(|u| u.share(&family)).map(|value| Reading {
        value,
        note: format!("{family}, all efforts"),
    }));
    let id = text(model, "id");
    let safe = !id.is_empty()
        && id.len() <= 128
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if name.is_empty() || !safe || readings.iter().all(Option::is_none) {
        return None;
    }
    let released = text(model, "released");
    let open = model.get("open") == Some(&Value::Bool(true));
    Some(Entry {
        name,
        maker: text(model, "labName"),
        detail: format!(
            "Released {}{}",
            if released.is_empty() {
                "on an unreported date"
            } else {
                &released
            },
            if open { " · open weights" } else { "" }
        ),
        url: format!("https://artificialanalysis.ai/models/{id}"),
        readings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snapshot() -> Value {
        json!({"fetchedAt":"2026-12-12T23:32:40.347Z","models":[
            {"id":"claude-opus-5-5","name":"Claude Opus 5.5","variant":"Claude Opus 5.5 (max)","labName":"Anthropic","released":"2026-09-22","open":false,"deprecated":false,
             "intelligence":59.12,"costTotal":8909.66,"tokens":173_312.6,"speed":116.5,"time":1487.3,"inputPrice":4,"outputPrice":20,"context":1e6,"code":{"intelligence":61.0}},
            {"id":"gpt-6-3-astra","name":"GPT-6.3 Astra","variant":"GPT-6.3 Astra (high)","labName":"OpenAI","deprecated":false,"intelligence":null,"code":null,"speed":-3},
            {"id":"old","name":"Old","variant":"Old","deprecated":true,"intelligence":10},
            {"id":"blank","name":"Blank","variant":"Blank","deprecated":false}
        ]})
    }

    #[test]
    fn snapshot_numbers_keep_their_source_and_missing_ones_stay_empty() -> Result<()> {
        let usage = Usage::parse(
            &json!({"schemaVersion":4,"models":[
                {"day":"2026-11-14","harness":"claudeAgent","model":"Opus 5.5","turns":30000},
                {"day":"2026-11-14","harness":"codex","model":"GPT-6.3 Astra","turns":70000},
                {"day":"2026-11-15","harness":"claudeAgent","model":"Opus 5.5","turns":50000},
                {"day":"2026-11-15","harness":"codex","model":"Other models","turns":50000}
            ]})
            .to_string(),
        )?;
        let listing = build(&snapshot(), Ok(usage), vec![HOME.into()])?;
        assert_eq!(listing.published, "2026-12-12T23:32:40.347Z");
        assert_eq!(listing.date(), "2026-12-12");
        let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Claude Opus 5.5 (max)", "GPT-6.3 Astra (high)"]);
        let opus = listing
            .entries
            .first()
            .ok_or_else(|| Error::Invalid("opus".into()))?;
        assert_eq!(opus.reading(0).map(|r| r.value), Some(59.12));
        assert_eq!(opus.reading(1).map(|r| r.value), Some(61.0));
        let share = opus
            .reading(9)
            .ok_or_else(|| Error::Invalid("share".into()))?;
        assert!((share.value - 40.).abs() < 1e-9, "{}", share.value);
        assert_eq!(share.note, "Claude Opus 5.5, all efforts");
        let astra = listing
            .entries
            .get(1)
            .ok_or_else(|| Error::Invalid("astra".into()))?;
        assert!(astra.readings.iter().take(9).all(Option::is_none));
        assert!(
            astra
                .reading(9)
                .is_some_and(|r| (r.value - 35.).abs() < 1e-9)
        );
        let column = listing
            .metrics
            .get(9)
            .ok_or_else(|| Error::Invalid("column".into()))?;
        assert_eq!(
            column.origin,
            "T3 Code usage via Slopalytics, 2026-11-14 to 2026-11-15"
        );
        assert_eq!(
            listing.metrics.first().map(|m| m.origin.as_str()),
            Some("Artificial Analysis via Slopalytics, 2026-12-12")
        );
        Ok(())
    }

    #[test]
    fn unreadable_usage_is_said_plainly_and_the_scores_remain() -> Result<()> {
        let listing = build(&snapshot(), Err(Error::Invalid("HTTP 404".into())), vec![])?;
        assert_eq!(listing.entries.len(), 1);
        assert!(
            listing
                .limits
                .iter()
                .any(|l| l.contains("could not be read: HTTP 404"))
        );
        assert_eq!(listing.metrics.len(), 10);
        assert!(listing.entries.iter().all(|e| e.reading(9).is_none()));
        assert!(Usage::parse(r#"{"schemaVersion":5,"models":[]}"#).is_err());
        Ok(())
    }

    #[test]
    fn only_a_plain_script_name_is_followed() {
        let page = r#"<script type="module" crossorigin src="/assets/index-B0VPEIib.js"></script>"#;
        assert_eq!(
            bundle(page).ok().as_deref(),
            Some("https://slopalytics.com/assets/index-B0VPEIib.js")
        );
        assert!(bundle(r#"src="/assets/../x.js""#).is_err());
        assert!(bundle(r#"src="/assets/a?b.js""#).is_err());
        assert!(bundle("<html></html>").is_err());
    }
}
