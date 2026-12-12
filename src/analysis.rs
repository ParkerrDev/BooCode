use crate::{Error, Result, check};
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
};

const INDEX: &str = "evaluations.artificial_analysis_intelligence_index";
const SPEED: &str = "performance_v3.mean_output_tokens_per_second";
const FIRST: &str = "performance_v3.mean_time_to_first_token_seconds";
const ANSWER: &str = "performance_v3.mean_time_to_first_answer_token_seconds";
const INPUT: &str = "pricing.price_1m_input_tokens";
const OUTPUT: &str = "pricing.price_1m_output_tokens";

/// Compare public language models on a worker thread.
/// # Errors
/// Requires the Artificial Analysis MCP server on PATH and a network connection.
pub fn models(query: &str) -> Result<String> {
    check(query.len() <= 128, "Shorten the model name")?;
    let args = json!({"text":query,"limit":12,"fields":[INDEX,SPEED,FIRST,ANSWER,INPUT,OUTPUT],"sort_by":INDEX,"order":"desc"});
    let data = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(35), request(args))
                .await
                .map_err(|_| Error::Invalid("Artificial Analysis timed out".into()))?
        })?;
    report(&data)
}

fn report(data: &Value) -> Result<String> {
    let rows = data
        .get("models")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::Invalid("Missing leaderboard".into()))?;
    let mut lines = vec![format!(
        "Artificial Analysis · {}\n{}\nIntelligence Index, highest first · version {} · performance v3",
        text(data, "retrieved_at"),
        text(data, "source"),
        text(data, "intelligence_index_version")
    )];
    if rows.is_empty() {
        lines.push("No measured models matched.".into());
    }
    for model in rows.iter().take(12) {
        let value = |key: &str| {
            model
                .get("values")
                .and_then(|v| v.get(key))
                .and_then(Value::as_f64)
                .map_or_else(|| "n/a".to_owned(), |n| format!("{n:.2}"))
        };
        lines.push(format!(
            "{}\nIndex {} · {} tokens/s · first token {} s · first answer {} s\nUSD per 1M tokens, input {} / output {}\n{}",
            text(model, "name"),
            value(INDEX),
            value(SPEED),
            value(FIRST),value(ANSWER),
            value(INPUT),
            value(OUTPUT),text(model,"url")
        ));
    }
    Ok(lines.join("\n\n"))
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

async fn request(args: Value) -> Result<Value> {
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
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"omarchycode","version":"0.1"},"capabilities":{}}});
    input.write_all(format!("{init}\n").as_bytes()).await?;
    let init: Value = serde_json::from_str(&lines.next_line().await?.ok_or_else(fail)?)?;
    check(
        init.get("result").is_some(),
        "Artificial Analysis initialization failed",
    )?;
    let ready = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
    let call = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"query_models","arguments":args}});
    input
        .write_all(format!("{ready}\n{call}\n").as_bytes())
        .await?;
    for _ in 0..16 {
        let reply: Value = serde_json::from_str(&lines.next_line().await?.ok_or_else(fail)?)?;
        if reply.get("id").and_then(Value::as_u64) == Some(2) {
            return response(&reply);
        }
    }
    Err(fail())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comparison_keeps_units_variants_and_unknown_measurements() -> Result<()> {
        let data = json!({"source":"https://example.test","retrieved_at":"2026-12-11","intelligence_index_version":"4.1",
        "models":[{"name":"Test (High)","values":{(INDEX):72,(FIRST):0.65,(ANSWER):2.5,(INPUT):0,(OUTPUT):5,(SPEED):null}}]});
        let result = report(&data)?;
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
}
