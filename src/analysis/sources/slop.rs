//! Slopalytics compiles Artificial Analysis runs into tokens, cost and time
//! per task, and publishes how often T3 Code users pick each model. It has no
//! API: the model snapshot is a literal in the page's script, and the usage
//! is a public JSON file.
use super::{clean, download, literal, now};
use crate::{Comparison, Error, Result, Variant, analysis::Task, check};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const HOME: &str = "https://slopalytics.com/";
const USAGE: &str = "https://slopalytics.com/data/t3-usage.json";
const LIMIT: u64 = 8_388_608;

pub(in crate::analysis) fn fetch() -> Result<Comparison> {
    let page = download(HOME, 65_536, 15)?;
    let script = bundle(&page)?;
    let code = download(&script, LIMIT, 30)?;
    let snapshot = literal::object_at(&code, "{fetchedAt:`")?;
    let usage = download(USAGE, LIMIT, 30).and_then(|raw| Usage::parse(&raw));
    build(&snapshot, usage.ok().as_ref())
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
        check(count > 0, "T3 Code usage has no days")?;
        // Each day's turns are reported per 100,000 turns across all harnesses.
        let scale = f64::from(count) * 1000.;
        Ok(Self {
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

/// The snapshot as scores. Usage that could not be read leaves the shares out.
fn build(snapshot: &Value, usage: Option<&Usage>) -> Result<Comparison> {
    let models = snapshot
        .get("models")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::Invalid("Slopalytics snapshot has no models".into()))?;
    let variants: Vec<Variant> = models
        .iter()
        .take(2000)
        .filter_map(|m| variant(m, usage))
        .collect();
    check(!variants.is_empty(), "Slopalytics snapshot has no scores")?;
    Ok(Comparison {
        source: HOME.into(),
        retrieved: now(),
        published: text(snapshot, "fetchedAt"),
        variants,
        warning: None,
    })
}

fn text(model: &Value, key: &str) -> String {
    model.get(key).and_then(Value::as_str).map_or_default(clean)
}

fn amount(model: &Value, key: &str) -> Option<f64> {
    let value = model.get(key)?.as_f64()?;
    (value.is_finite() && value >= 0.).then_some(value)
}

fn task(run: &Value) -> Task {
    let get = |key| amount(run, key);
    Task {
        intelligence: get("intelligence"),
        cost: get("cost"),
        cost_total: get("costTotal"),
        tokens: get("tokens"),
        tokens_total: get("tokensTotal"),
        time: get("time"),
    }
}

fn variant(model: &Value, usage: Option<&Usage>) -> Option<Variant> {
    let (id, name) = (text(model, "id"), text(model, "variant"));
    let safe = !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'));
    let yes = |key: &str| model.get(key) == Some(&Value::Bool(true));
    (safe && !name.is_empty()).then(|| Variant {
        maker: text(model, "labName"),
        released: text(model, "released"),
        open: yes("open"),
        deprecated: yes("deprecated"),
        all: task(model),
        code: model.get("code").map_or_default(task),
        speed: amount(model, "speed"),
        input: amount(model, "inputPrice"),
        output: amount(model, "outputPrice"),
        context: amount(model, "context"),
        share: usage.and_then(|u| u.share(&text(model, "name"))),
        id,
        name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;
    use serde_json::json;

    fn snapshot() -> Value {
        json!({"fetchedAt":"2026-12-12T23:32:40.347Z","models":[
            {"id":"claude-opus-5-5","name":"Claude Opus 5.5","variant":"Claude Opus 5.5 (max)","labName":"Anthropic","released":"2026-09-22","open":false,"deprecated":false,
             "intelligence":59.12,"cost":11.5,"costTotal":8909.66,"tokens":173_312.6,"speed":116.5,"time":1487.3,"inputPrice":4,"outputPrice":20,"context":1e6,"code":{"intelligence":61.0}},
            {"id":"gpt-6-3-astra","name":"GPT-6.3 Astra","variant":"GPT-6.3 Astra (high)","labName":"OpenAI","deprecated":false,"intelligence":null,"code":null,"speed":-3},
            {"id":"old","name":"Old","variant":"Old","deprecated":true,"intelligence":10},
            {"id":"blank","name":"Blank","variant":"Blank","deprecated":false}
        ]})
    }

    #[test]
    fn snapshot_numbers_keep_their_effort_and_missing_ones_stay_empty() -> anyhow::Result<()> {
        let usage = Usage::parse(
            &json!({"schemaVersion":4,"models":[
                {"day":"2026-11-14","model":"Opus 5.5","turns":30000},
                {"day":"2026-11-15","model":"Opus 5.5","turns":50000},
                {"day":"2026-11-15","model":"Other models","turns":50000}
            ]})
            .to_string(),
        )?;
        let list = build(&snapshot(), Some(&usage))?;
        assert_eq!(list.date(), "2026-12-12");
        let names: Vec<&str> = list.variants.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Claude Opus 5.5 (max)",
                "GPT-6.3 Astra (high)",
                "Old",
                "Blank"
            ]
        );
        let opus = list.variants.first().context("opus")?;
        assert_eq!(opus.all.intelligence, Some(59.12));
        assert_eq!(opus.code.intelligence, Some(61.0));
        assert_eq!(opus.all.cost, Some(11.5));
        assert!(opus.share.is_some_and(|n| (n - 40.).abs() < 1e-9));
        let astra = list.variants.get(1).context("astra")?;
        assert_eq!((astra.all.intelligence, astra.speed), (None, None));
        assert!(list.variants.get(2).context("old")?.deprecated);
        let bare = build(&snapshot(), None)?;
        assert!(bare.variants.iter().all(|v| v.share.is_none()));
        assert!(Usage::parse(r#"{"schemaVersion":5,"models":[]}"#).is_err());
        assert!(build(&json!({"models":[]}), None).is_err());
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
