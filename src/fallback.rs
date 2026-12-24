//! Which account a thread continues on when its own runs out of usage.
//!
//! The order is worked out here from what the caller knows: how capable each
//! account's best fitting model is, how much usage is left and when it comes
//! back. Nothing in this file starts an agent.
mod limit;
mod saved;

use crate::ladder::Strategy;
use std::collections::BTreeMap;

pub use limit::{Limit, OUT_OF_USAGE, exhausted, limit, moment, signed_out};
pub(crate) use limit::{
    claude, claude_event, claude_failed, codex, codex_failed, opencode, opencode_failed,
};
pub use saved::{Mode, Note, Settings, State};

/// Models this close on the Intelligence Index count as equally capable.
pub const SAME_LEVEL: f64 = 3.;
/// With this little left, an account goes behind the ones with room.
pub const NEARLY_OUT: f64 = 10.;
/// A nearly spent window that comes back this soon does not count against it.
const SOON: i64 = 30 * 60;
/// The most accounts ranked.
pub const MAX_ACCOUNTS: usize = 64;

/// One usage window of an account.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub label: String,
    /// Percent of the window left, 0 to 100.
    pub left: f64,
    /// Unix seconds when it starts over.
    pub resets_at: Option<i64>,
    pub minutes: Option<u64>,
}

/// Whether an account can take a turn at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Ready,
    SignedOut,
    Disabled,
    Offline,
    /// This provider has no way to check the sign-in from here.
    Unchecked,
}

/// An account and the model it would run.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub account: String,
    /// The provider's pool of accounts it belongs to.
    pub pool: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The model's name for reading.
    pub label: String,
    /// The model the thread already uses.
    pub same_model: bool,
    /// The Intelligence Index of this model at this effort.
    pub score: Option<f64>,
    /// Seconds this model takes for a task, when measured.
    pub time: Option<f64>,
    /// It runs on the user's own machine, so it only fills in for the rest.
    pub local: bool,
    /// Only the limits that count for this model. Empty when the account has no reading.
    pub windows: Vec<Window>,
    pub access: Access,
    /// The provider refused a turn for usage, and has not answered since.
    pub limit: Option<Limit>,
}

/// Why an account cannot be picked now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    SignedOut,
    Disabled,
    Offline,
    Unchecked,
    /// Out of usage, until a known time or not.
    Spent(Option<i64>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub candidate: Candidate,
    pub block: Option<Block>,
    /// Why it sits where it does, in one short line.
    pub reason: String,
}

/// The whole order, with a note when part of the data is missing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Order {
    pub entries: Vec<Entry>,
    pub note: Option<String>,
}

/// "3d 4h", "5h 12m" or "8m" until a moment, or nothing once it has passed.
#[must_use]
pub fn span(at: i64, now: i64) -> Option<String> {
    let secs = at.checked_sub(now).filter(|s| *s > 0)?;
    let (days, hours, mins) = (secs / 86_400, secs % 86_400 / 3600, secs % 3600 / 60);
    Some(if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{}m", mins.max(1))
    })
}

/// How long a window lasts when only its usual name is known.
#[must_use]
pub fn window_minutes(label: &str) -> Option<u64> {
    let name = label.trim().to_ascii_lowercase();
    if name == "daily" {
        return Some(1_440);
    }
    if name.starts_with("weekly") {
        return Some(10_080);
    }
    let digits = name.trim_end_matches(|c: char| !c.is_ascii_digit());
    let unit = name.get(digits.len()..)?.trim();
    let n: u64 = digits.parse().ok().filter(|n| (1..=366).contains(n))?;
    match unit {
        "h" | "hour" | "hours" => n.checked_mul(60),
        "d" | "day" | "days" => n.checked_mul(1_440),
        _ => None,
    }
}

impl Window {
    /// Percent that would be left if the window were spent evenly.
    pub(crate) fn even(&self, now: i64) -> Option<f64> {
        let minutes = self.minutes.or_else(|| window_minutes(&self.label))?;
        let whole = u32::try_from(minutes.checked_mul(60)?).ok()?;
        let rest = self.resets_at?.checked_sub(now)?;
        let rest = u32::try_from(rest.clamp(0, i64::from(whole))).ok()?;
        Some(f64::from(rest) / f64::from(whole.max(1)) * 100.)
    }

    pub(crate) fn past(&self, now: i64) -> bool {
        self.resets_at.is_some_and(|at| at <= now)
    }
}

impl Candidate {
    /// Windows still counting. One whose reset has passed says nothing now.
    fn open(&self, now: i64) -> impl Iterator<Item = &Window> {
        self.windows.iter().take(16).filter(move |w| !w.past(now))
    }

    /// The window that runs out first.
    #[must_use]
    pub fn tightest(&self, now: i64) -> Option<&Window> {
        self.open(now).min_by(|a, b| a.left.total_cmp(&b.left))
    }

    /// Percent left beyond an even pace, over the tightest window. No
    /// reading counts as exactly on pace.
    fn room(&self, now: i64) -> f64 {
        self.tightest(now)
            .map_or(0., |w| w.left - w.even(now).unwrap_or(50.))
    }

    fn nearly_out(&self, now: i64) -> bool {
        self.open(now).any(|w| {
            w.left < NEARLY_OUT && w.resets_at.is_none_or(|at| at > now.saturating_add(SOON))
        })
    }

    /// Why this account cannot take a turn, if it cannot.
    #[must_use]
    pub fn block(&self, now: i64) -> Option<Block> {
        match self.access {
            Access::SignedOut => return Some(Block::SignedOut),
            Access::Disabled => return Some(Block::Disabled),
            Access::Offline => return Some(Block::Offline),
            Access::Ready | Access::Unchecked => (),
        }
        // Every spent window has to come back, so the last one decides.
        let spent: Vec<_> = self.open(now).filter(|w| w.left <= 0.).collect();
        if !spent.is_empty() {
            let known = spent.iter().all(|w| w.resets_at.is_some());
            let last = spent.iter().filter_map(|w| w.resets_at).max();
            return Some(Block::Spent(last.filter(|_| known)));
        }
        if let Some(limit) = self.limit.as_ref().filter(|l| l.holds(now)) {
            return Some(Block::Spent(limit.until));
        }
        (self.access == Access::Unchecked).then_some(Block::Unchecked)
    }

    fn usage(&self, now: i64) -> String {
        let Some(w) = self.tightest(now) else {
            return "usage unknown".into();
        };
        let left = format!("{:.0}% of {} left", w.left, w.label);
        match w.resets_at.and_then(|at| span(at, now)) {
            Some(time) => format!("{left}, resets in {time}"),
            None => left,
        }
    }

    fn capability(&self) -> String {
        match (self.score, self.same_model) {
            (Some(score), true) => format!("Same model, index {score:.1}"),
            (Some(score), false) => format!("Index {score:.1}"),
            (None, true) => "Same model, no index".into(),
            (None, false) => "No index".into(),
        }
    }

    /// Its capability and usage without times that go stale, for a note that
    /// stays: "same model, index 62.0, 72% of Weekly left".
    #[must_use]
    pub fn standing(&self, now: i64) -> String {
        let usage = self.tightest(now).map_or_else(
            || "usage unknown".into(),
            |w| format!("{:.0}% of {} left", w.left, w.label),
        );
        let capability = self.capability();
        let mut chars = capability.chars();
        let first = chars.next().map(|c| c.to_ascii_lowercase());
        format!("{}{}, {usage}", first.unwrap_or_default(), chars.as_str())
    }

    fn reason(&self, block: Option<Block>, now: i64) -> String {
        match block {
            Some(Block::SignedOut) => "Signed out. Skipped.".into(),
            Some(Block::Disabled) => "Turned off. Skipped.".into(),
            Some(Block::Offline) => "Offline. Skipped.".into(),
            Some(Block::Unchecked) => {
                "Its sign-in cannot be checked here. Only used in your own order.".into()
            }
            Some(Block::Spent(at)) => at.and_then(|at| span(at, now)).map_or_else(
                || "Out of usage. Reset time unknown.".into(),
                |time| format!("Out of usage, resets in {time}."),
            ),
            None if self.nearly_out(now) => {
                format!("{}. Nearly out: {}.", self.capability(), self.usage(now))
            }
            None => format!("{}. {}.", self.capability(), capital(&self.usage(now))),
        }
    }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// Which step of the order an account falls in: ready, nearly out, blocked.
fn step(c: &Candidate, now: i64) -> u8 {
    match (c.block(now), c.nearly_out(now)) {
        (None, false) => 0,
        (None, true) => 1,
        (Some(_), _) => 2,
    }
}

/// Each candidate's capability group, 0 the best. A group spans `same` points
/// below its best model. Unmeasured models come after the measured ones, and
/// models on the user's own machine last.
fn levels(candidates: &[Candidate], same: f64) -> Vec<usize> {
    let mut scores: Vec<f64> = candidates
        .iter()
        .filter_map(|c| c.score)
        .filter(|s| s.is_finite())
        .collect();
    scores.sort_by(|a, b| b.total_cmp(a));
    let mut tops: Vec<f64> = Vec::new();
    for score in scores {
        if tops.last().is_none_or(|top| score < top - same) {
            tops.push(score);
        }
    }
    candidates
        .iter()
        .map(|c| {
            if c.local {
                return tops.len().saturating_add(1);
            }
            c.score
                .and_then(|s| tops.iter().position(|top| s >= top - same))
                .unwrap_or(tops.len())
        })
        .collect()
}

/// The account of one pool to use when nobody chose: one that can take a turn,
/// with a reading if any has one, and with the most usage left for the time
/// until its reset. The first wins a tie.
#[must_use]
pub fn roomiest(candidates: &[Candidate], now: i64) -> Option<&Candidate> {
    candidates.iter().take(MAX_ACCOUNTS).min_by(|a, b| {
        let unread = |c: &Candidate| c.tightest(now).is_none();
        step(a, now)
            .cmp(&step(b, now))
            .then(unread(a).cmp(&unread(b)))
            .then(b.room(now).total_cmp(&a.room(now)))
    })
}

type Row = (u8, usize, usize, Candidate);

/// Put the accounts of each pool together, at the place of its first one.
fn gather(rows: &mut [Row], place: impl Fn(usize, &Candidate) -> usize) {
    let mut pools: BTreeMap<String, usize> = BTreeMap::new();
    for (at, row) in rows.iter().enumerate() {
        let at = place(at, &row.3);
        pools
            .entry(row.3.pool.clone())
            .and_modify(|first| *first = at.min(*first))
            .or_insert(at);
    }
    rows.sort_by_key(|row| pools.get(&row.3.pool).copied().unwrap_or(usize::MAX));
}

/// Rank accounts for a fallback. `candidates` come in the user's own account
/// order, which breaks ties. `manual` names accounts in the order the user
/// chose, which places their pools; pools it leaves out follow in automatic
/// order. The accounts of a pool stay together, at the place of its best one.
///
/// Accounts that can take a turn come first. Among those, ones with room come
/// before ones nearly out, then more capable models before less capable ones.
/// Equally capable accounts sort by the same model first, then by who has the
/// most usage left for the time until its reset. `strategy` sets how close two
/// models are to count as equal, and lets speed or usage decide between them.
#[must_use]
pub fn rank(
    mut candidates: Vec<Candidate>,
    manual: Option<&[String]>,
    strategy: Strategy,
    now: i64,
) -> Order {
    candidates.truncate(MAX_ACCOUNTS);
    let levels = levels(&candidates, strategy.same_level());
    let measured = candidates.iter().filter(|c| c.score.is_some()).count();
    let mut rows: Vec<Row> = candidates
        .into_iter()
        .zip(levels)
        .enumerate()
        .map(|(at, (c, level))| (step(&c, now), level, at, c))
        .collect();
    rows.sort_by(|a, b| {
        let same = b.3.same_model.cmp(&a.3.same_model);
        let room = b.3.room(now).total_cmp(&a.3.room(now));
        let inner = if measured == 0 {
            a.2.cmp(&b.2)
        } else {
            let quick = crate::measured_order(a.3.time, b.3.time, false);
            let by = match strategy {
                Strategy::Balanced | Strategy::Smartest => same.then(room),
                Strategy::Saver => room.then(same),
                Strategy::Fastest => quick.then(same).then(room),
            };
            by.then(a.2.cmp(&b.2))
        };
        a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(inner)
    });
    if let Some(order) = manual {
        let place = |c: &Candidate| order.iter().position(|n| *n == c.account);
        gather(&mut rows, |_, c| place(c).unwrap_or(usize::MAX));
    }
    gather(&mut rows, |at, _| at);
    let total = rows.len();
    let entries = rows
        .into_iter()
        .map(|(_, _, _, candidate)| {
            let block = candidate.block(now).filter(|b| {
                // The user put it in the order, so the user vouches for it.
                *b != Block::Unchecked
                    || manual.is_none_or(|order| !order.contains(&candidate.account))
            });
            Entry {
                reason: match block {
                    None if candidate.access == Access::Unchecked => format!(
                        "{} Its sign-in cannot be checked first.",
                        candidate.reason(None, now)
                    ),
                    _ => candidate.reason(block, now),
                },
                block,
                candidate,
            }
        })
        .collect();
    Order {
        entries,
        note: missing(measured, total, manual.is_some()),
    }
}

fn missing(measured: usize, total: usize, manual: bool) -> Option<String> {
    let text = match (measured, total) {
        _ if manual || total == 0 => return None,
        (0, _) => {
            "No intelligence scores to go by. Accounts follow your own order, with the ones nearly out of usage last."
        }
        (n, total) if n < total => {
            "Some models have no intelligence score. They come after the measured ones."
        }
        _ => return None,
    };
    Some(text.into())
}

impl Order {
    /// The accounts to try, best first, leaving out `current` and every
    /// account that cannot take a turn. The rest of its own pool comes before
    /// every other pool.
    pub fn usable<'a>(&'a self, current: &'a str) -> impl Iterator<Item = &'a Entry> {
        let home = self.get(current).map(|e| e.candidate.pool.as_str());
        let near = move |e: &&Entry| Some(e.candidate.pool.as_str()) == home;
        self.entries
            .iter()
            .filter(near)
            .chain(self.entries.iter().filter(move |e| !near(e)))
            .filter(move |e| e.block.is_none() && e.candidate.account != current)
    }

    #[must_use]
    pub fn get(&self, account: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.candidate.account == account)
    }
}

#[cfg(test)]
mod tests;
