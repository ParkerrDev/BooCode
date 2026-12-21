//! The Usage page's numbers for one range, grouped the way T3 Code groups them:
//! by provider, by model and by local day or hour.
use super::Tokens;
use crate::{Result, Store};
use rusqlite::{Connection, Row, params};
use serde::Serialize;
use std::collections::BTreeMap;

/// T3 Code's usage periods: the past 24 hours by hour, or the last 7, 30 or 90 days by day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub enum Range {
    Day,
    Week,
    #[default]
    Month,
    Quarter,
}

impl Range {
    pub const ALL: [Self; 4] = [Self::Day, Self::Week, Self::Month, Self::Quarter];

    #[must_use]
    pub const fn days(self) -> u32 {
        match self {
            Self::Day => 1,
            Self::Week => 7,
            Self::Month => 30,
            Self::Quarter => 90,
        }
    }

    #[must_use]
    pub const fn hourly(self) -> bool {
        matches!(self, Self::Day)
    }

    const fn periods(self) -> u32 {
        if self.hourly() { 24 } else { self.days() }
    }
}

/// One period of a provider or model. A reported zero counts as priced.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Point {
    pub tokens: u64,
    pub cost_usd: f64,
    pub priced: u64,
    pub unpriced: u64,
}

impl Point {
    #[must_use]
    pub const fn active(self) -> bool {
        self.priced > 0 || self.unpriced > 0
    }

    /// A quiet period contributes zero. Activity without a price leaves a gap.
    #[must_use]
    pub fn cost(self) -> Option<f64> {
        (self.priced > 0 || self.unpriced == 0).then_some(self.cost_usd)
    }

    pub fn add(&mut self, point: Self) {
        self.tokens = self.tokens.saturating_add(point.tokens);
        self.cost_usd += point.cost_usd;
        self.priced = self.priced.saturating_add(point.priced);
        self.unpriced = self.unpriced.saturating_add(point.unpriced);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ProviderTotals {
    pub harness: String,
    pub threads: u64,
    pub replies: u64,
    /// Replies whose provider reported no token counts.
    pub unreported: u64,
    pub tokens: Tokens,
    /// Only what the provider reported; `None` when it reported no cost at all.
    pub cost_usd: Option<f64>,
    /// Model rows with token counts but no reported cost.
    pub unpriced: u64,
    /// Aligned with [`Statistics::periods`].
    pub series: Vec<Point>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ModelTotals {
    pub harness: String,
    /// `None` when the provider did not name the model.
    pub model: Option<String>,
    pub replies: u64,
    pub tokens: Tokens,
    pub cost_usd: Option<f64>,
    pub unpriced: u64,
    /// Aligned with [`Statistics::periods`].
    pub series: Vec<Point>,
}

/// First-request sizes in the range, for one launch (the harness's own or lean).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct FirstRequests {
    pub lean: bool,
    pub replies: u64,
    pub average: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Statistics {
    pub range: Range,
    /// Local days (`2026-12-13`) or hours (`2026-12-13 14:00`), oldest first.
    pub periods: Vec<String>,
    pub providers: Vec<ProviderTotals>,
    pub models: Vec<ModelTotals>,
    pub threads: u64,
    pub replies: u64,
    pub first: Vec<FirstRequests>,
}

impl Statistics {
    /// The full period, including providers outside the visible columns.
    #[must_use]
    pub fn period_total(&self, index: usize) -> Point {
        let mut total = Point::default();
        for p in self.providers.iter().take(64) {
            if let Some(point) = p.series.get(index) {
                total.add(*point);
            }
        }
        total
    }

    #[must_use]
    pub fn tokens(&self) -> Tokens {
        let mut total = Tokens::default();
        for p in &self.providers {
            total.add(&p.tokens);
        }
        total
    }

    /// Reported cost, or `None` when no provider in the range reported one.
    #[must_use]
    pub fn cost_usd(&self) -> Option<f64> {
        self.providers
            .iter()
            .filter_map(|p| p.cost_usd)
            .reduce(|a, b| a + b)
    }

    #[must_use]
    pub fn unreported(&self) -> u64 {
        self.providers
            .iter()
            .fold(0, |n, p| n.saturating_add(p.unreported))
    }

    #[must_use]
    pub fn unpriced(&self) -> u64 {
        self.providers
            .iter()
            .fold(0, |n, p| n.saturating_add(p.unpriced))
    }
}

const SCOPE: &str = "WITH scope AS (
 SELECT u.message,u.model,u.harness,u.input,u.cached,u.cache_write,u.output,u.reasoning,
  u.cost_micros,m.thread,
  CASE WHEN ?2 THEN strftime('%Y-%m-%d %H:00',u.at,'unixepoch','localtime')
   ELSE date(u.at,'unixepoch','localtime') END AS period
 FROM reply_usage u JOIN messages m ON m.id=u.message
 WHERE u.at>=?3 AND u.at<=?1)";

fn whole(n: Option<i64>) -> u64 {
    n.and_then(|n| u64::try_from(n).ok()).unwrap_or_default()
}

fn usd(micros: Option<i64>) -> Option<f64> {
    let micros = micros?.max(0);
    let dollars = u32::try_from(micros / 1_000_000).ok()?;
    let rest = u32::try_from(micros % 1_000_000).ok()?;
    Some(f64::from(dollars) + f64::from(rest) / 1_000_000.)
}

/// Five token columns starting at `at`: uncached, cached, cache write, output, reasoning.
fn tokens(row: &Row<'_>, at: usize) -> rusqlite::Result<Tokens> {
    let column =
        |offset: usize| -> rusqlite::Result<u64> { Ok(whole(row.get(at.saturating_add(offset))?)) };
    Ok(Tokens {
        uncached: column(0)?,
        cached: column(1)?,
        cache_write: column(2)?,
        output: column(3)?,
        reasoning: column(4)?,
    })
}

fn periods(db: &Connection, range: Range, now: i64) -> Result<(Vec<String>, i64)> {
    let mut stmt = db.prepare(
        "WITH RECURSIVE n(i) AS (SELECT ?3 UNION ALL SELECT i-1 FROM n WHERE i>0 LIMIT 90)
         SELECT CASE WHEN ?2 THEN strftime('%Y-%m-%d %H:00',?1,'unixepoch','localtime','-'||i||' hours')
          ELSE date(?1,'unixepoch','localtime','-'||i||' days') END FROM n",
    )?;
    let oldest = range.periods().saturating_sub(1);
    let list = stmt
        .query_map(params![now, range.hourly(), oldest], |r| {
            r.get::<_, String>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let first = list.first().cloned().unwrap_or_default();
    let since: Option<i64> = db.query_row("SELECT unixepoch(?,'utc')", [first], |r| r.get(0))?;
    Ok((list, since.unwrap_or(now)))
}

fn providers(db: &Connection, scope: (i64, bool, i64)) -> Result<Vec<ProviderTotals>> {
    let mut stmt = db.prepare(&format!(
        "{SCOPE} SELECT harness,COUNT(DISTINCT thread),COUNT(DISTINCT message),
          COUNT(DISTINCT CASE WHEN input IS NULL THEN message END),
          SUM(input),SUM(cached),SUM(cache_write),SUM(output),SUM(reasoning),
          SUM(cost_micros),SUM(input IS NOT NULL AND cost_micros IS NULL)
         FROM scope GROUP BY harness ORDER BY harness LIMIT 64"
    ))?;
    let rows = stmt.query_map(params![scope.0, scope.1, scope.2], |r| {
        Ok(ProviderTotals {
            harness: r.get(0)?,
            threads: whole(r.get(1)?),
            replies: whole(r.get(2)?),
            unreported: whole(r.get(3)?),
            tokens: tokens(r, 4)?,
            cost_usd: usd(r.get(9)?),
            unpriced: whole(r.get(10)?),
            series: Vec::new(),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Provider and model queries stay separate so the model limit cannot
/// discard activity from a provider's totals. Both use the same snapshot.
fn series<'a>(
    db: &Connection,
    scope: (i64, bool, i64),
    periods: &[String],
    by_model: bool,
    groups: impl Iterator<Item = ((&'a str, &'a str), &'a mut Vec<Point>)>,
) -> Result<()> {
    let mut lines = BTreeMap::new();
    for (key, line) in groups.take(256) {
        line.resize(periods.len(), Point::default());
        lines.insert((key.0.to_owned(), key.1.to_owned()), line);
    }
    if lines.is_empty() {
        return Ok(());
    }
    // Order by the same keys as the bounded group queries. At most 256
    // models times 90 days, even when a period has many replies.
    let mut stmt = db.prepare(&format!(
        "{SCOPE} SELECT harness,CASE WHEN ?4 THEN model ELSE '' END,period,
          SUM(COALESCE(input,0)+COALESCE(cached,0)+COALESCE(cache_write,0)+COALESCE(output,0)),
          SUM(cost_micros),COUNT(cost_micros),SUM(input IS NOT NULL AND cost_micros IS NULL)
         FROM scope WHERE NOT ?4 OR input IS NOT NULL
         GROUP BY 1,2,3 ORDER BY 1,2,3 LIMIT 23040"
    ))?;
    let mut rows = stmt.query(params![scope.0, scope.1, scope.2, by_model])?;
    for _ in 0..23_040 {
        let Some(row) = rows.next()? else { break };
        let harness: String = row.get(0)?;
        let model: String = row.get(1)?;
        let period: String = row.get(2)?;
        let Ok(i) = periods.binary_search(&period) else {
            continue;
        };
        let key = (harness, model);
        if let Some(point) = lines.get_mut(&key).and_then(|line| line.get_mut(i)) {
            *point = Point {
                tokens: whole(row.get(3)?),
                cost_usd: usd(row.get(4)?).unwrap_or_default(),
                priced: whole(row.get(5)?),
                unpriced: whole(row.get(6)?),
            };
        }
    }
    Ok(())
}

fn models(db: &Connection, scope: (i64, bool, i64)) -> Result<Vec<ModelTotals>> {
    let mut stmt = db.prepare(&format!(
        "{SCOPE} SELECT harness,model,COUNT(DISTINCT message),
          SUM(input),SUM(cached),SUM(cache_write),SUM(output),SUM(reasoning),
          SUM(cost_micros),SUM(cost_micros IS NULL)
         FROM scope WHERE input IS NOT NULL GROUP BY harness,model ORDER BY harness,model LIMIT 256"
    ))?;
    let rows = stmt.query_map(params![scope.0, scope.1, scope.2], |r| {
        let model: String = r.get(1)?;
        Ok(ModelTotals {
            harness: r.get(0)?,
            model: (!model.is_empty()).then_some(model),
            replies: whole(r.get(2)?),
            tokens: tokens(r, 3)?,
            cost_usd: usd(r.get(8)?),
            unpriced: whole(r.get(9)?),
            series: Vec::new(),
        })
    })?;
    let mut list = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    list.sort_by(|a, b| {
        b.tokens.processed().cmp(&a.tokens.processed()).then(
            b.cost_usd
                .unwrap_or_default()
                .total_cmp(&a.cost_usd.unwrap_or_default()),
        )
    });
    Ok(list)
}

fn first(db: &Connection, scope: (i64, bool, i64)) -> Result<Vec<FirstRequests>> {
    let mut stmt = db.prepare(&format!(
        "{SCOPE} SELECT c.lean,COUNT(*),CAST(AVG(c.tokens) AS INTEGER) FROM reply_context c
         WHERE c.message IN (SELECT message FROM scope) GROUP BY c.lean ORDER BY c.lean LIMIT 2"
    ))?;
    let rows = stmt.query_map(params![scope.0, scope.1, scope.2], |r| {
        Ok(FirstRequests {
            lean: r.get(0)?,
            replies: whole(r.get(1)?),
            average: whole(r.get(2)?),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

impl Store {
    /// The Usage page's statistics for `range`, ending at `now` (Unix seconds),
    /// bucketed by this computer's local day or hour.
    /// # Errors
    /// Returns storage errors.
    pub fn usage_statistics(&self, range: Range, now: i64) -> Result<Statistics> {
        let mut connection = self.db()?;
        let db = connection.transaction()?;
        let (periods, since) = periods(&db, range, now)?;
        let scope = (now, range.hourly(), since);
        let mut providers = providers(&db, scope)?;
        let mut models = models(&db, scope)?;
        let by_provider = providers
            .iter_mut()
            .map(|p| ((p.harness.as_str(), ""), &mut p.series));
        series(&db, scope, &periods, false, by_provider)?;
        let by_model = models.iter_mut().map(|m| {
            (
                (m.harness.as_str(), m.model.as_deref().unwrap_or_default()),
                &mut m.series,
            )
        });
        series(&db, scope, &periods, true, by_model)?;
        providers.sort_by_key(|p| std::cmp::Reverse(p.tokens.processed()));
        let (threads, replies): (Option<i64>, Option<i64>) = db.query_row(
            &format!("{SCOPE} SELECT COUNT(DISTINCT thread),COUNT(DISTINCT message) FROM scope"),
            params![scope.0, scope.1, scope.2],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let first = first(&db, scope)?;
        db.commit()?;
        Ok(Statistics {
            range,
            models,
            first,
            threads: whole(threads),
            replies: whole(replies),
            providers,
            periods,
        })
    }
}
