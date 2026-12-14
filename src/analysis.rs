use crate::{Error, Result, check};
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
};

mod plans;
mod scores;
mod sources;
pub use plans::{PlanReport, PlanUsage};
pub use sources::{Entry, Listing, Metric, Reading, Source, number};

const INDEX: &str = "evaluations.artificial_analysis_intelligence_index";
const SPEED: &str = "performance_v3.mean_output_tokens_per_second";
const FIRST: &str = "performance_v3.mean_time_to_first_token_seconds";
const ANSWER: &str = "performance_v3.mean_time_to_first_answer_token_seconds";
const INPUT: &str = "pricing.price_1m_input_tokens";
const OUTPUT: &str = "pricing.price_1m_output_tokens";
const FRONTIER: &str = "evaluations.frontiercode-2-0";
const TERMINAL: &str = "evaluations.terminalbench-4-1";

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Comparison {
    pub source: String,
    pub retrieved: String,
    pub version: String,
    pub variants: Vec<Variant>,
    #[serde(skip)]
    pub warning: Option<String>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Variant {
    pub id: Option<String>,
    pub name: String,
    pub measurements: [String; 6],
    /// Fractions from `FrontierCode` 2.0 and Terminal-Bench 4.1.
    #[serde(default)]
    pub tasks: [Option<f64>; 2],
    pub url: String,
    #[serde(skip)]
    pub link: Option<crate::ModelLink>,
}

impl Comparison {
    #[must_use]
    pub fn report(&self) -> String {
        let mut lines: Vec<_> = self.warning.iter().cloned().collect();
        lines.push(format!(
            "Artificial Analysis · {}\n{}\nIntelligence Index · version {} · performance v3",
            self.retrieved, self.source, self.version
        ));
        if self.variants.is_empty() {
            lines.push("No measured models matched.".into());
        }
        for v in &self.variants {
            let [index, speed, first, answer, input, output] = &v.measurements;
            let [code, terminal] = v.tasks.map(percent);
            lines.push(format!(
                "{}\nIndex {index} · {speed} tokens/s · first token {first} s · first answer {answer} s\nUSD per 1M tokens, input {input} / output {output}\nFrontierCode 2.0 {code} · Terminal-Bench 4.1 {terminal}\n{}",
                v.name, v.url
            ));
        }
        lines.join("\n\n")
    }

    fn parse(data: &Value) -> Result<Self> {
        let rows = data
            .get("models")
            .and_then(Value::as_array)
            .ok_or_else(|| Error::Invalid("Missing leaderboard".into()))?;
        Ok(Self {
            retrieved: text(data, "retrieved_at"),
            source: text(data, "source"),
            version: text(data, "intelligence_index_version"),
            variants: rows.iter().take(50).map(variant).collect(),
            warning: None,
        })
    }
}

fn percent(value: Option<f64>) -> String {
    value.map_or_else(|| "n/a".into(), |n| format!("{:.1}%", n * 100.))
}

fn variant(model: &Value) -> Variant {
    let id = model.get("id").and_then(Value::as_str).filter(|id| {
        !id.is_empty()
            && id.len() <= 128
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    });
    let measurement = |key: &str| {
        model
            .get("values")
            .and_then(|v| v.get(key))
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite() && *n >= 0.)
    };
    let value = |key: &str| {
        measurement(key).map_or_else(
            || "n/a".to_owned(),
            |n| {
                if n > 0. && n < 0.01 {
                    n.to_string()
                } else {
                    format!("{n:.2}")
                }
            },
        )
    };
    Variant {
        id: id.map(str::to_owned),
        name: text(model, "name"),
        measurements: [INDEX, SPEED, FIRST, ANSWER, INPUT, OUTPUT].map(value),
        tasks: [FRONTIER, TERMINAL].map(|key| measurement(key).filter(|n| *n <= 1.)),
        url: text(model, "url"),
        link: None,
    }
}

impl crate::Store {
    /// Query public measurements and retain the last successful result for offline use.
    /// # Errors
    /// Reports storage failures and unavailable results with no cached match.
    pub fn compare_models(&self, query: &str) -> Result<Comparison> {
        self.rank_models(query, Ranking::Intelligence)
    }

    fn lookup(
        &self,
        query: &str,
        fetch: impl FnOnce(&str) -> Result<Comparison>,
    ) -> Result<Comparison> {
        let key = blake3::hash(query.as_bytes()).to_hex().to_string();
        let wait: i64 = self.db()?.query_row(
            "SELECT coalesce((SELECT until-unixepoch() FROM analysis_backoff),0)",
            [],
            |r| r.get(0),
        )?;
        let result = if wait > 0 {
            Err(Error::Invalid(format!(
                "Artificial Analysis rate limit. Retry after {wait} seconds."
            )))
        } else {
            fetch(query)
        };
        match result {
            Ok(list) => {
                self.write(|db| {
                    db.execute(
                        "INSERT OR REPLACE INTO analysis_cache VALUES(?,?)",
                        rusqlite::params![key, serde_json::to_string(&list)?],
                    )?;
                    db.execute(
                        "DELETE FROM analysis_cache WHERE rowid NOT IN
                         (SELECT rowid FROM analysis_cache ORDER BY rowid DESC LIMIT 32)",
                        [],
                    )?;
                    Ok(())
                })?;
                Ok(list)
            }
            Err(error) => self.fallback(&key, wait, error),
        }
    }
    fn fallback(&self, key: &str, wait: i64, error: Error) -> Result<Comparison> {
        use rusqlite::OptionalExtension;
        let reason = error.to_string();
        if wait <= 0
            && let Some(delay) = retry_after(&reason)
        {
            self.db()?.execute(
                "INSERT INTO analysis_backoff VALUES(1,unixepoch()+?)
                         ON CONFLICT(singleton) DO UPDATE SET until=max(until,excluded.until)",
                [delay],
            )?;
        }
        let cached: Option<String> = self
            .db()?
            .query_row(
                "SELECT result FROM analysis_cache WHERE lookup=?",
                [key],
                |r| r.get(0),
            )
            .optional()?;
        let Some(raw) = cached else { return Err(error) };
        let mut list: Comparison = serde_json::from_str(&raw)?;
        list.warning = Some(format!("Saved results · {reason}"));
        Ok(list)
    }
}

fn retry_after(reason: &str) -> Option<u32> {
    let text = reason.to_ascii_lowercase();
    let delay = ["retry after ", "retry in "].iter().find_map(|prefix| {
        let (_, remaining) = text.split_once(prefix)?;
        remaining
            .split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse::<u32>()
            .ok()
    });
    delay.or_else(|| (text.contains("429") || text.contains("rate limit")).then_some(60))
}

const BOARD: &str = "https://artificialanalysis.ai/leaderboards/models";

fn page_version(html: &str) -> Option<String> {
    let normalized = html.replace(r#"\""#, "\"");
    let prefix = r#""name":"Artificial Analysis Intelligence Index v"#;
    let suffix = r#"","shortName":"Artificial Analysis Intelligence Index","href":"/evaluations/artificial-analysis-intelligence-index""#;
    let mut versions = normalized.match_indices(prefix).filter_map(|(start, _)| {
        let label = normalized.get(start.checked_add(prefix.len())?..)?;
        let end = label.find('"')?;
        let version = label.get(..end)?;
        if version.len() > 16 || !label.get(end..)?.starts_with(suffix) {
            return None;
        }
        let mut parts = version.split('.');
        let valid = parts
            .by_ref()
            .take(3)
            .all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()));
        (valid && parts.next().is_none()).then_some(version)
    });
    let first = versions.next()?;
    versions
        .all(|other| first == other)
        .then(|| format!("unreported · website v{first}"))
}

async fn leaderboard_version() -> Option<String> {
    const LIMIT: u64 = 4_194_304;
    let mut child = Command::new("curl")
        .args([
            "--disable",
            "--silent",
            "--fail",
            "--max-time",
            "5",
            "--max-filesize",
            "4194304",
            BOARD,
        ])
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut html = String::new();
    let n = child
        .stdout
        .take()?
        .take(LIMIT.saturating_add(1))
        .read_to_string(&mut html)
        .await
        .ok()?;
    if u64::try_from(n).ok()? > LIMIT || !child.wait().await.ok()?.success() {
        return None;
    }
    page_version(&html)
}

fn fetch(query: &str, rank: Ranking, pages: usize) -> Result<Comparison> {
    let args = rank.request(query);
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let mut result = tokio::time::timeout(Duration::from_secs(35), request(args, pages))
                .await
                .map_err(|_| Error::Invalid("Artificial Analysis timed out".into()))??;
            if result.version == "n/a"
                && result.source == BOARD
                && let Ok(Some(label)) =
                    tokio::time::timeout(Duration::from_secs(6), leaderboard_version()).await
            {
                result.version = label;
            }
            Ok(result)
        })
}

fn clean(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_control()).take(512).collect()
}

fn text(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) if !s.trim().is_empty() => clean(s),
        Some(Value::Number(n)) => n.to_string(),
        _ => "n/a".into(),
    }
}

fn response(reply: &Value) -> Result<Value> {
    if reply.pointer("/result/isError") != Some(&Value::Bool(true))
        && reply.get("error").is_none()
        && let Some(data) = reply.pointer("/result/structuredContent")
    {
        return Ok(data.clone());
    }
    let reason = reply
        .pointer("/result/content/0/text")
        .or_else(|| reply.pointer("/error/message"))
        .and_then(Value::as_str)
        .unwrap_or("Model lookup failed");
    Err(Error::Invalid(clean(reason)))
}

async fn request(mut args: Value, pages: usize) -> Result<Comparison> {
    let mut child = Command::new("artificial-analysis-mcp")
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Error::Invalid(format!("Cannot launch artificial-analysis-mcp: {e}")))?;
    let fail = || Error::Invalid("Artificial Analysis returned an incomplete response".into());
    let mut input = child.stdin.take().ok_or_else(fail)?;
    let mut lines = BufReader::new(child.stdout.take().ok_or_else(fail)?.take(2_097_152)).lines();
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"tasto","version":"0.1"},"capabilities":{}}});
    input.write_all(format!("{init}\n").as_bytes()).await?;
    let init: Value = serde_json::from_str(&lines.next_line().await?.ok_or_else(fail)?)?;
    check(
        init.get("result").is_some(),
        "Artificial Analysis initialization failed",
    )?;
    let ready = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
    input.write_all(format!("{ready}\n").as_bytes()).await?;
    let mut all: Option<Comparison> = None;
    for id in 2..2_usize.saturating_add(pages.min(8)) {
        let call = json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"query_models","arguments":args}});
        input.write_all(format!("{call}\n").as_bytes()).await?;
        let mut page = None;
        for _ in 0..16 {
            let reply: Value = serde_json::from_str(&lines.next_line().await?.ok_or_else(fail)?)?;
            if reply.get("id") == Some(&json!(id)) {
                page = Some(response(&reply)?);
                break;
            }
        }
        let page = page.ok_or_else(fail)?;
        let rows = scores::append(&mut all, &page)?;
        if id.saturating_sub(1) == pages || page.get("next_offset").is_none_or(Value::is_null) {
            return all.ok_or_else(fail);
        }
        check(
            page.get("next_offset") == Some(&json!(rows)),
            "Invalid leaderboard offset",
        )?;
        args.as_object_mut()
            .ok_or_else(fail)?
            .insert("offset".into(), json!(rows));
    }
    Err(fail())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_an_unambiguous_index_label_can_supplement_a_missing_version() {
        let page = r#"{"name":"Artificial Analysis Intelligence Index v5.0.2","shortName":"Artificial Analysis Intelligence Index","href":"/evaluations/artificial-analysis-intelligence-index"}"#;
        assert_eq!(
            super::page_version(page).as_deref(),
            Some("unreported · website v5.0.2")
        );
        assert_eq!(
            super::page_version(&page.replace('"', r#"\""#)),
            super::page_version(page)
        );
        assert_eq!(
            super::page_version("News about Intelligence Index v1"),
            None
        );
        assert_eq!(super::page_version(&page.replace("5.0.2", "0.1x")), None);
        assert_eq!(
            super::page_version(&format!("{page}{}", page.replace("5.0.2", "4"))),
            None
        );
    }

    #[test]
    fn comparison_keeps_units_variants_and_unknown_measurements() -> Result<()> {
        let data = json!({"source":"https://example.test","retrieved_at":"2026-12-11","intelligence_index_version":"4.1",
        "models":[{"name":"Test (High)","values":{(INDEX):72,(FIRST):0.65,(ANSWER):2.5,(INPUT):0,(OUTPUT):5,(SPEED):null}}]});
        let result = Comparison::parse(&data)?.report();
        for token in [
            "https://example.test",
            "2026-12-11",
            "version 4.1",
            "Test (High)",
            "Index 72.00",
            "first token 0.65 s",
            "first answer 2.50 s",
            "n/a tokens/s",
            "USD per 1M tokens, input 0.00 / output 5.00",
        ] {
            assert!(result.contains(token), "{token}");
        }
        Ok(())
    }

    #[test]
    fn error_beats_partial_data_and_keeps_retry_instructions() {
        let data = json!({"result":{"isError":true,"structuredContent":{},"content":[{"text":"429 retry in 12s\u{1b}"}]}});
        assert!(matches!(response(&data),Err(Error::Invalid(e)) if e=="429 retry in 12s"));
    }

    #[test]
    fn saved_results_keep_their_source_and_throttle_across_processes() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = crate::Store::at(dir.path())?;
        let data = json!({"retrieved_at":"a prior time", "source":"test", "models":[{"id":"one","name":"Original"}]});
        let fresh = store.lookup("one", |_| Comparison::parse(&data))?;
        let cached = store.lookup("one", |_| Err(Error::Invalid("Offline".into())))?;
        assert!(cached.report().contains(&fresh.report()));
        assert!(cached.report().contains("Saved results · Offline"));
        let throttled = store.lookup("one", |_| {
            Err(Error::Invalid("HTTP 429. Retry after 123 seconds.".into()))
        })?;
        assert!(throttled.report().contains("123 seconds"));
        let reopened = crate::Store::at(dir.path())?;
        let call = |_: &str| Comparison::parse(&json!({"models":[]}));
        assert!(reopened.lookup("two", call).is_err());
        assert!(reopened.lookup("one", call)?.report().contains("Original"));
        store
            .db()?
            .execute("UPDATE analysis_backoff SET until=unixepoch()-1", [])?;
        let updated = reopened.lookup("one", call)?;
        assert!(updated.variants.is_empty() && updated.warning.is_none());
        Ok(())
    }

    #[test]
    fn links_distinguish_profiles_and_reasoning_variants_and_reject_stale_choices()
    -> anyhow::Result<()> {
        use crate::{Store, Target};
        use anyhow::Context;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("providers.json");
        std::fs::write(
            &path,
            r#"[{"name":"A","command":"bs"},{"name":"B","command":"bs"}]"#,
        )?;
        let store = Store::at(dir.path())?;
        let list = Comparison::parse(&json!({"models":[
            {"name":"Foo High","slug":"foo","id":"high"},
            {"name":"Foo Low","slug":"foo","id":"low"},
            {"name":"Foo","slug":"foo"}
        ]}))?;
        let original = store.model_choices("A", list.clone())?;
        let first = original
            .variants
            .first()
            .and_then(|v| v.link.as_ref())
            .context("high")?;
        let blank = Target::blank(1);
        assert!(store.choose_model(first, blank, "invalid").is_err());
        assert!(store.snapshot()?.threads.is_empty());
        let id = store.choose_model(first, blank, "local/high")?;
        assert!(store.choose_model(first, blank, "local/stale").is_err());
        let reopened = Store::at(dir.path())?;
        let saved = reopened.model_choices("A", list.clone())?;
        let high = saved
            .variants
            .first()
            .and_then(|v| v.link.as_ref())
            .context("saved")?;
        assert_eq!(high.saved(), Some("local/high"));
        let low = saved
            .variants
            .get(1)
            .and_then(|v| v.link.as_ref())
            .context("low")?;
        assert!(low.saved().is_none());
        assert!(saved.variants.last().context("unnamed")?.link.is_none());
        let other = reopened.model_choices("B", list)?;
        let separate = other
            .variants
            .first()
            .and_then(|v| v.link.as_ref())
            .context("other")?;
        assert!(separate.saved().is_none());
        let target = Target {
            thread: Some(id),
            ..blank
        };
        assert!(store.choose_model(separate, target, "local/other").is_err());
        std::fs::write(&path, r#"[{"name":"A","command":"bs","args":["run"]}]"#)?;
        assert!(store.choose_model(high, target, "local/new").is_err());
        assert_eq!(store.thread_by_id(id)?.model.as_deref(), Some("local/high"));
        assert_eq!(store.snapshot()?.threads.len(), 1);
        assert!(store.messages(id)?.is_empty());
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Ranking {
    #[default]
    Intelligence,
    Speed,
    Latency,
    Input,
    Output,
    Frontier,
    Terminal,
}

impl Ranking {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Intelligence => "Intelligence",
            Self::Speed => "Speed",
            Self::Latency => "First answer",
            Self::Input => "Input price",
            Self::Output => "Output price",
            Self::Frontier => "FrontierCode",
            Self::Terminal => "Terminal-Bench",
        }
    }
    fn sort(self) -> (&'static str, &'static str) {
        match self {
            Self::Intelligence => (INDEX, "desc"),
            Self::Speed => (SPEED, "desc"),
            Self::Latency => (ANSWER, "asc"),
            Self::Input => (INPUT, "asc"),
            Self::Output => (OUTPUT, "asc"),
            Self::Frontier => (FRONTIER, "desc"),
            Self::Terminal => (TERMINAL, "desc"),
        }
    }
    fn request(self, query: &str) -> Value {
        let (field, order) = self.sort();
        json!({"text":query,"limit":50,"fields":[INDEX,SPEED,FIRST,ANSWER,INPUT,OUTPUT,FRONTIER,TERMINAL],"sort_by":field,"order":order})
    }
    #[must_use]
    pub fn title(self) -> String {
        let direction = if self.sort().1 == "asc" {
            "lowest first"
        } else {
            "highest first"
        };
        format!("{}, {direction}", self.label())
    }
}

impl crate::Store {
    /// Rank the public leaderboard before limiting results.
    /// # Errors
    /// Reports storage or source failures when no matching result was cached.
    pub fn rank_models(&self, query: &str, rank: Ranking) -> Result<Comparison> {
        check(
            query.len() <= 128 && !query.contains('\0'),
            "Shorten the model name",
        )?;
        if query.is_empty()
            && rank == Ranking::Intelligence
            && let Some(mut list) = self.recent_scores()?
        {
            list.variants.truncate(50);
            return Ok(list);
        }
        let key = if rank == Ranking::Intelligence {
            query.to_string()
        } else {
            format!("{}\0{query}", rank.sort().0)
        };
        self.lookup(&key, |_| fetch(query, rank, 1))
    }
}
