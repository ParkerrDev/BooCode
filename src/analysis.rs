use crate::{Error, Result, check};
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
};

const INDEX: &str = "evaluations.artificial_analysis_intelligence_index";
const SPEED: &str = "performance_v3.mean_output_tokens_per_second";
const INPUT: &str = "pricing.price_1m_input_tokens";
const OUTPUT: &str = "pricing.price_1m_output_tokens";

/// Compare public language models on a worker thread.
/// # Errors
/// Requires the Artificial Analysis MCP server on PATH and a network connection.
pub fn models(query: &str) -> Result<String> {
    check(query.len() <= 128, "Shorten the model name")?;
    let args = json!({"text":query,"limit":12,"fields":[INDEX,SPEED,INPUT,OUTPUT],"sort_by":INDEX,"order":"desc"});
    let data = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(35), request(args))
                .await
                .map_err(|_| Error::Invalid("Artificial Analysis timed out".into()))?
        })?;
    let rows = data
        .get("models")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::Invalid("Missing leaderboard".into()))?;
    let mut lines = vec![format!(
        "Artificial Analysis · {}\n{}",
        text(&data, "retrieved_at"),
        text(&data, "source")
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
            "{}\nIndex {} · {} tokens/s · USD per 1M tokens, input {} / output {}",
            text(model, "name"),
            value(INDEX),
            value(SPEED),
            value(INPUT),
            value(OUTPUT)
        ));
    }
    Ok(lines.join("\n\n"))
}
fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("Unavailable")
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
            if let Some(data) = reply.pointer("/result/structuredContent") {
                return Ok(data.clone());
            }
            return Err(Error::Invalid(
                reply
                    .pointer("/result/content/0/text")
                    .and_then(Value::as_str)
                    .unwrap_or("Model lookup failed")
                    .into(),
            ));
        }
    }
    Err(fail())
}
