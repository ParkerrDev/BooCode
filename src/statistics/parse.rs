//! Reading each harness's own usage report into T3 Code's token categories.
use super::{MAX_MODELS, ModelUsage, Tokens};
use serde_json::Value;

fn number(v: &Value, key: &str) -> Option<u64> {
    v.get(key).and_then(Value::as_u64)
}

fn part(v: &Value, key: &str) -> u64 {
    number(v, key).unwrap_or_default()
}

fn dollars(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64)
        .filter(|usd| usd.is_finite() && *usd >= 0.)
}

/// Claude Code's `result`: per model when it lists them, else the turn's totals.
/// Claude reports fresh input apart from cache reads and writes; thinking is
/// part of output and not split out.
pub(crate) fn claude_result(v: &Value, model: Option<&str>) -> Vec<ModelUsage> {
    let listed: Vec<ModelUsage> = v
        .get("modelUsage")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .take(MAX_MODELS)
        .filter_map(|(name, row)| {
            let tokens = Tokens {
                uncached: number(row, "inputTokens")?,
                cached: part(row, "cacheReadInputTokens"),
                cache_write: part(row, "cacheCreationInputTokens"),
                output: number(row, "outputTokens")?,
                reasoning: 0,
            };
            Some(ModelUsage {
                model: Some(name.clone()),
                tokens: Some(tokens),
                cost_usd: dollars(row.get("costUSD")),
            })
        })
        .collect();
    if !listed.is_empty() {
        return listed;
    }
    let Some(usage) = v.get("usage") else {
        return Vec::new();
    };
    let tokens = (|| {
        Some(Tokens {
            uncached: number(usage, "input_tokens")?,
            cached: part(usage, "cache_read_input_tokens"),
            cache_write: part(usage, "cache_creation_input_tokens"),
            output: number(usage, "output_tokens")?,
            reasoning: 0,
        })
    })();
    vec![ModelUsage {
        model: model.map(str::to_owned),
        tokens,
        cost_usd: dollars(v.get("total_cost_usd")),
    }]
}

/// One `OpenCode` `step_finish` part. `OpenCode` counts reasoning apart from
/// output and records zero cost for unknown rates and subscriptions alike, so
/// only a positive cost counts as reported, as in T3 Code.
pub(crate) fn opencode_step(part: &Value) -> Option<(Tokens, Option<f64>)> {
    let t = part.get("tokens")?;
    let cache = t.get("cache");
    let reasoning = number(t, "reasoning").unwrap_or_default();
    let tokens = Tokens {
        uncached: number(t, "input")?,
        cached: cache.map_or(0, |c| self::part(c, "read")),
        cache_write: cache.map_or(0, |c| self::part(c, "write")),
        output: number(t, "output")?.saturating_add(reasoning),
        reasoning,
    };
    Some((tokens, dollars(part.get("cost")).filter(|usd| *usd > 0.)))
}

/// Codex's `tokenUsage.total` for an ephemeral thread is the whole turn.
/// Codex counts cached input inside input and reasoning inside output.
pub(crate) fn codex_total(total: &Value) -> Option<Tokens> {
    let input = number(total, "inputTokens")?;
    let cached = part(total, "cachedInputTokens").min(input);
    let output = number(total, "outputTokens")?;
    Some(Tokens {
        uncached: input.saturating_sub(cached),
        cached,
        cache_write: 0,
        output,
        reasoning: part(total, "reasoningOutputTokens").min(output),
    })
}
