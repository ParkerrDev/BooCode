//! Token and cost statistics for T3 Code's Usage page, built only from what each
//! reply's provider reported. A reply whose provider reported nothing is kept as
//! a row without numbers, so the page can say so instead of counting it as zero.
mod parse;
mod query;

pub(crate) use parse::{claude_result, codex_total, opencode_step};
pub use query::{FirstRequests, ModelTotals, Point, ProviderTotals, Range, Statistics};

use crate::{Result, Store, check};
use rusqlite::{Connection, params};
use serde::Serialize;

/// Most rows one reply can add: one per model it used.
pub const MAX_MODELS: usize = 8;
const MAX_TOKENS: u64 = 1_000_000_000_000;
const MAX_COST_USD: f64 = 1_000_000.;

/// Token counts as T3 Code keeps them. Output already includes reasoning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Tokens {
    pub uncached: u64,
    pub cached: u64,
    pub cache_write: u64,
    pub output: u64,
    pub reasoning: u64,
}

impl Tokens {
    /// T3's processed tokens: every input token read plus every output token.
    #[must_use]
    pub fn processed(&self) -> u64 {
        self.uncached
            .saturating_add(self.cached)
            .saturating_add(self.cache_write)
            .saturating_add(self.output)
    }

    pub fn add(&mut self, other: &Self) {
        self.uncached = self.uncached.saturating_add(other.uncached);
        self.cached = self.cached.saturating_add(other.cached);
        self.cache_write = self.cache_write.saturating_add(other.cache_write);
        self.output = self.output.saturating_add(other.output);
        self.reasoning = self.reasoning.saturating_add(other.reasoning);
    }

    fn valid(&self) -> bool {
        [
            self.uncached,
            self.cached,
            self.cache_write,
            self.output,
            self.reasoning,
        ]
        .iter()
        .all(|n| *n <= MAX_TOKENS)
            && self.reasoning <= self.output
    }
}

/// What a provider reported for one model during one reply. `None` means it
/// did not report that number.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ModelUsage {
    pub model: Option<String>,
    pub tokens: Option<Tokens>,
    pub cost_usd: Option<f64>,
}

fn micros(cost: Option<f64>) -> Result<Option<i64>> {
    let Some(usd) = cost else { return Ok(None) };
    check(
        usd.is_finite() && (0. ..=MAX_COST_USD).contains(&usd),
        "Invalid reported cost",
    )?;
    // Bounded above, so the product fits an i64 exactly enough for cents.
    Ok(format!("{:.0}", usd * 1_000_000.).parse::<i64>().ok())
}

fn count(n: u64) -> i64 {
    i64::try_from(n.min(MAX_TOKENS)).unwrap_or(0)
}

/// The harness a profile runs, as T3 groups usage: `codex`, `claude`, `opencode`.
#[must_use]
pub fn harness(command: &str) -> String {
    std::path::Path::new(command)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(command)
        .to_ascii_lowercase()
}

impl Store {
    /// Keep what a reply's provider reported. No rows means it reported nothing.
    pub(crate) fn save_usage(
        db: &Connection,
        message: i64,
        (harness, at): (&str, Option<i64>),
        rows: &[ModelUsage],
    ) -> Result<()> {
        let empty = [ModelUsage::default()];
        let rows = if rows.is_empty() { &empty[..] } else { rows };
        for row in rows.iter().take(MAX_MODELS) {
            let model = row.model.as_deref().unwrap_or("");
            check(model.len() <= 200, "Model name too long")?;
            let tokens = row.tokens.filter(Tokens::valid);
            let t = tokens.unwrap_or_default();
            let known = tokens.is_some();
            db.execute(
                "INSERT INTO reply_usage(message,model,harness,at,input,cached,cache_write,output,reasoning,cost_micros)
                 VALUES(?1,?2,?3,COALESCE(?4,unixepoch()),?5,?6,?7,?8,?9,?10)
                 ON CONFLICT(message,model) DO NOTHING",
                params![
                    message,
                    model,
                    harness,
                    at,
                    known.then(|| count(t.uncached)),
                    known.then(|| count(t.cached)),
                    known.then(|| count(t.cache_write)),
                    known.then(|| count(t.output)),
                    known.then(|| count(t.reasoning)),
                    micros(row.cost_usd)?,
                ],
            )?;
        }
        Ok(())
    }

    /// Append a finished reply with what its provider reported at `at` (Unix
    /// seconds), for imports and render checks. Returns the reply's message.
    /// # Errors
    /// Rejects unknown threads and malformed numbers.
    pub fn record_reply(
        &self,
        (thread, body): (i64, &str),
        (harness, at): (&str, i64),
        rows: &[ModelUsage],
        first: Option<crate::FirstRequest>,
    ) -> Result<i64> {
        crate::store::validate(body)?;
        self.write(|db| {
            db.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?,'assistant',?)",
                params![thread, body],
            )?;
            let message = db.last_insert_rowid();
            Self::save_usage(db, message, (harness, Some(at)), rows)?;
            if let Some(first) = first {
                Self::save_first_request(db, message, first)?;
            }
            Ok(message)
        })
    }
}

#[cfg(test)]
mod tests;
