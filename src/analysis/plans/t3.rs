use super::{PlanReport, PlanUsage};
use crate::Profile;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};
use time::{Date, OffsetDateTime, format_description::well_known::Rfc3339};

const CACHE: &str = ".t3/userdata/usage-summary-cache-v1.json";
const LIMIT: u64 = 8 * 1024 * 1024;
const MAX_ROWS: usize = 16_384;
const MISSING: &str = "Open Usage in T3 Code to save a daily report.";
const BAD: &str = "T3 usage report unavailable. Refresh Usage in T3 Code.";
const PARTIAL: &str = "Incomplete T3 pricing";
type Report<T> = Result<T, &'static str>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Cache {
    version: u8,
    contract_version: u8,
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    summary: Summary,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    contract_version: u8,
    read_at: String,
    since_day: String,
    until_day: String,
    time_zone: String,
    model_filter: Option<serde_json::Value>,
    buckets: Vec<Bucket>,
    sources: Vec<Source>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Bucket {
    day: String,
    hour_start: Option<String>,
    provider: String,
    source_path: Option<PathBuf>,
    totals: Totals,
    cost_usd: f64,
    cost_source: String,
    unpriced_records: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Totals {
    #[serde(rename = "uncachedInputTokens")]
    uncached_input: u64,
    #[serde(rename = "cachedInputTokens")]
    cached_input: u64,
    #[serde(rename = "cacheCreationTokens")]
    cache_creation: u64,
    #[serde(rename = "outputTokens")]
    output: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Source {
    fingerprint: Fingerprint,
    status: String,
    malformed_records: u64,
    refreshing: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fingerprint {
    provider: String,
    resolved_home_path: PathBuf,
}

fn latest(home: &Path) -> Report<Summary> {
    let path = home.join(CACHE);
    let meta = path.symlink_metadata().map_err(|_| MISSING)?;
    if !meta.is_file() || meta.len() > LIMIT {
        return Err(BAD);
    }
    let mut bytes = vec![];
    File::open(path)
        .map_err(|_| BAD)?
        .take(LIMIT.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| BAD)?;
    if u64::try_from(bytes.len()) != Ok(meta.len()) {
        return Err(BAD);
    }
    let cache: Cache = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
    if cache.version != 1 || cache.contract_version != 6 || cache.entries.len() > 6 {
        return Err(BAD);
    }
    cache
        .entries
        .into_iter()
        .take(6)
        .map(|e| e.summary)
        .filter(|s| {
            s.contract_version == 6
                && s.model_filter.is_none()
                && s.buckets.len() <= MAX_ROWS
                && s.sources.len() <= 256
                && s.buckets.iter().all(|b| b.hour_start.is_none())
        })
        .filter_map(|s| Some((OffsetDateTime::parse(&s.read_at, &Rfc3339).ok()?, s)))
        .max_by_key(|(time, _)| *time)
        .map(|(_, s)| s)
        .ok_or(MISSING)
}

fn date(s: &str) -> Option<Date> {
    if s.len() != 10 {
        return None;
    }
    let year = s.get(..4)?.parse().ok()?;
    let month = s.get(5..7)?.parse::<u8>().ok()?.try_into().ok()?;
    let day = s.get(8..10)?.parse().ok()?;
    let date = Date::from_calendar_date(year, month, day).ok()?;
    (date.to_string() == s).then_some(date)
}

fn months(s: &Summary) -> Report<f64> {
    let mut current = date(&s.since_day).ok_or(BAD)?;
    let end = date(&s.until_day).ok_or(BAD)?;
    if end < current || s.time_zone.len() > 64 || s.time_zone.contains(char::is_control) {
        return Err(BAD);
    }
    let mut billing = 0.;
    for _ in 0..366 {
        billing += 1. / f64::from(current.month().length(current.year()));
        if current == end {
            return Ok(billing);
        }
        current = current.next_day().ok_or(BAD)?;
    }
    Err("Choose a T3 usage window of one year or less.")
}

fn directory(p: &Profile, home: &Path) -> Option<PathBuf> {
    let (variable, folder, logs) = match p.command.as_str() {
        "codex" => ("CODEX_HOME", ".codex", "sessions"),
        "claude" => ("CLAUDE_CONFIG_DIR", ".claude", "projects"),
        "grok" => ("GROK_HOME", ".grok", "sessions"),
        _ => return None,
    };
    let base = p
        .home
        .clone()
        .or_else(|| std::env::var_os(variable).map(PathBuf::from))
        .unwrap_or_else(|| home.join(folder));
    if !base.is_absolute() {
        return None;
    }
    base.join(logs).canonicalize().ok()
}

fn add(plan: &mut PlanUsage, bucket: &Bucket) -> Report<()> {
    let t = &bucket.totals;
    let plus = |left: u64, right: u64| left.checked_add(right).ok_or(BAD);
    let input = plus(t.uncached_input, plus(t.cached_input, t.cache_creation)?)?;
    plan.input_tokens = plus(plan.input_tokens, input)?;
    plan.output_tokens = plus(plan.output_tokens, t.output)?;
    if bucket.cost_source != "modelPriced"
        || bucket.unpriced_records > 0
        || !bucket.cost_usd.is_finite()
        || bucket.cost_usd < 0.
    {
        plan.warning = Some(PARTIAL);
        plan.api_usd = None;
    } else if plan.warning.is_none() {
        let cost = plan.api_usd.unwrap_or_default() + bucket.cost_usd;
        if !cost.is_finite() {
            return Err(BAD);
        }
        plan.api_usd = Some(cost);
    }
    Ok(())
}

fn total(s: &Summary, key: &(&str, PathBuf), plan: &mut PlanUsage) -> Report<()> {
    let (provider, root) = key;
    let mut sources = s.sources.iter().take(256).filter(|source| {
        let fp = &source.fingerprint;
        fp.provider == *provider && fp.resolved_home_path == *root
    });
    let scan = sources.next().ok_or("No matching T3 folder")?;
    if sources.next().is_some()
        || scan.status != "ok"
        || scan.malformed_records > 0
        || scan.refreshing == Some(true)
    {
        return Err("Incomplete T3 scan");
    }
    let mut matched = false;
    for bucket in s
        .buckets
        .iter()
        .take(MAX_ROWS)
        .filter(|b| b.provider == *provider)
    {
        let path = bucket.source_path.as_ref().ok_or("Unknown T3 folder")?;
        if path != root {
            continue;
        }
        if bucket.day < s.since_day || bucket.day > s.until_day || date(&bucket.day).is_none() {
            return Err(BAD);
        }
        add(plan, bucket)?;
        matched = true;
    }
    if !matched {
        return Err("No T3 activity");
    }
    Ok(())
}

pub(super) fn load(report: &mut PlanReport, profiles: &[Profile], home: &Path) -> Report<()> {
    let summary = latest(home)?;
    let fraction = months(&summary)?;
    report.period = Some(format!(
        "{} to {} · {}",
        summary.since_day, summary.until_day, summary.time_zone
    ));
    report.retrieved = Some(summary.read_at.clone());
    let mut roots = BTreeMap::new();
    for p in profiles.iter().take(64) {
        if let Some(path) = directory(p, home) {
            roots
                .entry((p.command.as_str(), path))
                .or_insert_with(Vec::new)
                .push(p.name.as_str());
        } else if let Some(plan) = report.accounts.get_mut(&p.name) {
            plan.warning = Some("No linked T3 folder");
        }
    }
    for (root, names) in roots {
        for name in &names {
            let Some(plan) = report.accounts.get_mut(*name) else {
                continue;
            };
            plan.months = fraction;
            if names.len() > 1 {
                plan.warning = Some("Shared T3 folder");
            } else if let Err(reason) = total(&summary, &root, plan) {
                plan.api_usd = None;
                plan.input_tokens = 0;
                plan.output_tokens = 0;
                plan.warning = Some(reason);
            }
        }
    }
    Ok(())
}
