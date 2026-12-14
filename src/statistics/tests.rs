use super::*;
use serde_json::json;

/// 10:30 UTC, so a minute earlier is the same local day in every time zone.
const NOW: i64 = 1_800_009_000;
const MINUTE_AGO: i64 = NOW - 60;
const TWO_DAYS_AGO: i64 = NOW - 2 * 86_400;
const THREE_DAYS_AGO: i64 = NOW - 3 * 86_400;
const FORTY_DAYS_AGO: i64 = NOW - 40 * 86_400;

fn used(model: &str, uncached: u64, output: u64, cost: Option<f64>) -> ModelUsage {
    ModelUsage {
        model: Some(model.into()),
        tokens: Some(Tokens {
            uncached,
            cached: uncached.saturating_mul(4),
            cache_write: 0,
            output,
            reasoning: output / 2,
        }),
        cost_usd: cost,
    }
}

#[test]
fn harness_reports_become_t3_categories() {
    let claude = json!({"type":"result","total_cost_usd":0.5,
        "usage":{"input_tokens":12,"cache_read_input_tokens":9000,"cache_creation_input_tokens":3000,"output_tokens":40},
        "modelUsage":{"claude-sonnet-4-5":{"inputTokens":12,"outputTokens":40,
            "cacheReadInputTokens":9000,"cacheCreationInputTokens":3000,"costUSD":0.5}}});
    let rows = claude_result(&claude, None);
    let row = rows.first().cloned().unwrap_or_default();
    assert_eq!(row.model.as_deref(), Some("claude-sonnet-4-5"));
    assert_eq!(row.tokens.map(|t| t.processed()), Some(12_052));
    assert_eq!(row.cost_usd, Some(0.5));
    let bare = json!({"usage":{"input_tokens":5,"output_tokens":2}});
    let rows = claude_result(&bare, Some("opus"));
    assert_eq!(rows.first().and_then(|r| r.cost_usd), None);
    assert_eq!(
        rows.first().and_then(|r| r.model.clone()).as_deref(),
        Some("opus")
    );
    assert_eq!(claude_result(&json!({}), None), Vec::new());

    let step = json!({"cost":0,"tokens":{"input":7,"output":3,"reasoning":2,"cache":{"read":50,"write":1}}});
    let (tokens, cost) = opencode_step(&step).unwrap_or_default();
    assert_eq!((tokens.output, tokens.reasoning, tokens.cached), (5, 2, 50));
    assert_eq!(cost, None, "OpenCode's zero cost is unknown, not free");

    let codex = json!({"inputTokens":100,"cachedInputTokens":60,"outputTokens":30,"reasoningOutputTokens":10});
    let t = codex_total(&codex).unwrap_or_default();
    assert_eq!(
        (t.uncached, t.cached, t.output, t.reasoning),
        (40, 60, 30, 10)
    );
}

/// Two Codex replies without cost, one priced Claude reply, one Claude reply
/// that reported nothing, and one outside every range but the quarter.
fn seed(store: &Store) -> anyhow::Result<()> {
    let (codex, claude) = (
        store.thread(1, "Codex", None)?,
        store.thread(1, "Claude", None)?,
    );
    let first = |tokens, lean| Some(crate::FirstRequest { tokens, lean });
    let gpt = |uncached, output| [used("gpt-5", uncached, output, None)];
    store.record_reply(
        (codex, "a"),
        ("codex", MINUTE_AGO),
        &gpt(100, 20),
        first(18_000, false),
    )?;
    store.record_reply(
        (codex, "b"),
        ("codex", TWO_DAYS_AGO),
        &gpt(300, 40),
        first(9_000, true),
    )?;
    let sonnet = [used("sonnet", 10, 5, Some(1.25))];
    store.record_reply((claude, "c"), ("claude", THREE_DAYS_AGO), &sonnet, None)?;
    store.record_reply((claude, "d"), ("claude", THREE_DAYS_AGO), &[], None)?;
    let old = [used("sonnet", 9, 9, Some(9.))];
    store.record_reply((claude, "e"), ("claude", FORTY_DAYS_AGO), &old, None)?;
    Ok(())
}

#[test]
fn statistics_keep_unreported_and_unpriced_replies_apart() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    seed(&store)?;
    let now = NOW;

    let week = store.usage_statistics(Range::Week, now)?;
    assert_eq!(week.periods.len(), 7);
    assert_eq!((week.threads, week.replies), (2, 4));
    assert_eq!(week.unreported(), 1);
    assert_eq!(week.unpriced(), 2);
    assert_eq!(week.cost_usd(), Some(1.25));
    let top = week
        .providers
        .first()
        .map(|p| (p.harness.as_str(), p.cost_usd, p.tokens.uncached));
    assert_eq!(top, Some(("codex", None, 400)));
    let series: u64 = week
        .providers
        .iter()
        .flat_map(|p| &p.series)
        .map(|p| p.tokens)
        .sum();
    assert_eq!(series, week.tokens().processed());
    let last = week
        .providers
        .first()
        .and_then(|p| p.series.last())
        .map(|p| p.tokens);
    assert_eq!(last, Some(520));
    assert_eq!(
        week.models.first().and_then(|m| m.model.as_deref()),
        Some("gpt-5")
    );
    assert_eq!(week.first.len(), 2);

    let day = store.usage_statistics(Range::Day, now)?;
    assert_eq!((day.periods.len(), day.replies), (24, 1));
    assert_eq!(
        store.usage_statistics(Range::Quarter, now)?.cost_usd(),
        Some(10.25)
    );
    Ok(())
}
