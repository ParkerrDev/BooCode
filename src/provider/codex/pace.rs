//! Model requests as Codex's app server reports them.
use crate::{
    meter::{Compacted, Meter},
    statistics::{Tokens, codex_total},
};
use serde_json::Value;

#[derive(Default)]
pub(super) struct Pace {
    total: Option<Tokens>,
}

impl Pace {
    pub fn observe(&mut self, data: &Value, mut emit: impl FnMut(Meter)) {
        let text = |path: &str| data.pointer(path).and_then(Value::as_str);
        let kind = text("/params/item/type");
        match text("/method") {
            Some("thread/tokenUsage/updated") => self.usage(data, emit),
            Some("item/started") => match kind {
                Some("reasoning" | "agentMessage" | "plan") => emit(Meter::Wrote),
                Some("contextCompaction") => emit(Meter::Compacting),
                _ => (),
            },
            Some("item/completed") => match kind {
                Some("contextCompaction") => emit(Meter::Compacted(Compacted::default())),
                Some(
                    "commandExecution"
                    | "fileChange"
                    | "mcpToolCall"
                    | "dynamicToolCall"
                    | "collabAgentToolCall"
                    | "webSearch",
                ) => emit(Meter::Returned),
                _ => (),
            },
            Some(method) if method.starts_with("item/") && method.ends_with("Delta") => {
                if method.starts_with("item/reasoning/") {
                    emit(Meter::Wrote);
                }
            }
            Some("item/agentMessage/delta") => emit(Meter::Wrote),
            _ => (),
        }
    }

    /// Codex repeats a report when only its rate limits changed, and reports an
    /// estimate without any request after a compaction.
    fn usage(&mut self, data: &Value, mut emit: impl FnMut(Meter)) {
        let Some(usage) = data.pointer("/params/tokenUsage") else {
            return;
        };
        if let Some(size) = usage.get("modelContextWindow").and_then(Value::as_u64) {
            emit(Meter::Window(size));
        }
        let Some(last) = usage.get("last") else {
            return;
        };
        let total = usage.get("total").and_then(codex_total);
        let repeated = total.is_some() && total == self.total;
        self.total = total;
        match codex_total(last) {
            Some(tokens) if tokens.processed() > 0 => {
                if !repeated {
                    emit(Meter::Ended {
                        tokens,
                        timed: true,
                    });
                }
            }
            _ => {
                if let Some(held) = last
                    .get("totalTokens")
                    .and_then(Value::as_u64)
                    .filter(|n| *n > 0)
                {
                    emit(Meter::Holds(held));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn repeated_reports_count_once_and_an_estimate_is_no_request() {
        let usage = |input: u64, output: u64, total: u64| {
            json!({"method":"thread/tokenUsage/updated","params":{"tokenUsage":{
                "last":{"inputTokens":input,"cachedInputTokens":0,"outputTokens":output,"reasoningOutputTokens":0,"totalTokens":input + output},
                "total":{"inputTokens":total,"outputTokens":output},"modelContextWindow":272_000}}})
        };
        let estimate = json!({"method":"thread/tokenUsage/updated","params":{"tokenUsage":{
            "last":{"inputTokens":0,"outputTokens":0,"totalTokens":9_000},"total":{"inputTokens":900,"outputTokens":7}}}});
        let mut pace = Pace::default();
        let mut seen = Vec::new();
        for event in [
            json!({"method":"item/started","params":{"item":{"type":"reasoning"}}}),
            usage(900, 7, 900),
            usage(900, 7, 900),
            json!({"method":"item/started","params":{"item":{"type":"contextCompaction"}}}),
            json!({"method":"item/completed","params":{"item":{"type":"contextCompaction"}}}),
            estimate,
        ] {
            pace.observe(&event, |meter| {
                if !matches!(meter, Meter::Window(_)) {
                    seen.push(meter);
                }
            });
        }
        let ended = Meter::Ended {
            tokens: Tokens {
                uncached: 900,
                output: 7,
                ..Tokens::default()
            },
            timed: true,
        };
        assert_eq!(
            seen,
            [
                Meter::Wrote,
                ended,
                Meter::Compacting,
                Meter::Compacted(Compacted::default()),
                Meter::Holds(9_000),
            ]
        );
    }
}
