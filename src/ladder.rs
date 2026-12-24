//! The recommended stops of the model slider: which model, effort and account
//! give the most for what they take. Intelligence and the cost and time of a
//! task are measured. What a task takes from an account also counts how far
//! its session, weekly, monthly and per-model limits are along.
use crate::{
    Standing,
    fallback::{NEARLY_OUT, Window},
    interface::Preset,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What the automatic choices favor.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Strategy {
    /// From light to strongest, each stop the smartest for what it takes.
    #[default]
    Balanced,
    /// Only models close to the best one.
    Smartest,
    /// Stops where the next points start to cost a lot.
    Saver,
    /// The smartest model for each amount of time.
    Fastest,
}

impl Strategy {
    pub const ALL: [Self; 4] = [Self::Balanced, Self::Smartest, Self::Saver, Self::Fastest];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Balanced => "Balanced",
            Self::Smartest => "Smartest",
            Self::Saver => "Saver",
            Self::Fastest => "Fastest",
        }
    }

    #[must_use]
    pub fn about(self) -> &'static str {
        match self {
            Self::Balanced => "From light to strongest, each stop the smartest for what it takes",
            Self::Smartest => "Only models close to the best one",
            Self::Saver => "Leaves out efforts that cost a lot for little more",
            Self::Fastest => "The smartest model for each amount of time",
        }
    }

    /// Points on the Intelligence Index within which two accounts count as
    /// equally capable, so usage or speed decides between them.
    #[must_use]
    pub fn same_level(self) -> f64 {
        match self {
            Self::Balanced => crate::fallback::SAME_LEVEL,
            Self::Smartest => 0.5,
            Self::Saver | Self::Fastest => 10.,
        }
    }

    /// How far below the best model a stop may be.
    fn reach(self) -> f64 {
        match self {
            Self::Smartest => 8.,
            Self::Balanced | Self::Fastest => 30.,
            Self::Saver => 40.,
        }
    }

    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// How an account pays for a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Billing {
    /// Part of a subscription, bounded by its limits.
    Included,
    /// Every token is paid for.
    Metered,
    Free,
    /// Runs on the user's own machine.
    Local,
}

/// One thing an account can run now.
#[derive(Clone, Debug)]
pub struct Rung {
    pub preset: Preset,
    pub pool: String,
    pub standing: Option<Standing>,
    pub billing: Billing,
    /// The limits that apply to this model, none when nothing was read.
    pub windows: Vec<Window>,
}

/// A recommended stop with what it was chosen on.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub preset: Preset,
    pub standing: Standing,
    /// The limit that runs out first and the percent left of it.
    pub left: Option<(String, f64)>,
}

/// The most stops recommended.
const STOPS: usize = 6;
/// A task inside a subscription costs nothing extra, only some of its limits.
const INCLUDED: f64 = 0.1;
/// Dollars per point after which Saver stops.
const DEAR: f64 = 1.;
/// The most rungs looked at.
const MOST: usize = 4096;

/// Words in the name of a limit that say how long it runs, not what it is for.
const PLAIN: [&str; 18] = [
    "weekly", "week", "session", "monthly", "month", "daily", "day", "days", "h", "hour", "hours",
    "limit", "current", "all", "models", "usage", "d", "rolling",
];

impl Window {
    /// Whether this limit counts for a model. "Weekly Fable" holds back Fable
    /// only; "Weekly" and "5h" hold back everything.
    #[must_use]
    pub fn covers(&self, model: &str) -> bool {
        let model = model.to_ascii_lowercase();
        let label = self.label.to_ascii_lowercase();
        let mut named = label
            .split(|c: char| !c.is_ascii_alphabetic())
            .filter(|w| !w.is_empty() && !PLAIN.contains(w))
            .take(8)
            .peekable();
        named.peek().is_none() || named.any(|word| model.contains(word))
    }

    /// Percent left beyond an even pace. Below zero it runs out early.
    #[must_use]
    pub fn room(&self, now: i64) -> f64 {
        self.left - self.even(now).unwrap_or(50.)
    }
}

/// The open limit with the least room for the time until its reset.
fn tightest(windows: &[Window], now: i64) -> Option<&Window> {
    let open = windows.iter().take(16).filter(|w| !w.past(now));
    open.min_by(|a, b| a.room(now).total_cmp(&b.room(now)))
}

impl Rung {
    fn spent(&self, now: i64) -> bool {
        self.windows
            .iter()
            .take(16)
            .any(|w| !w.past(now) && w.left <= 0.)
    }

    fn nearly_out(&self, now: i64) -> bool {
        self.windows
            .iter()
            .take(16)
            .any(|w| !w.past(now) && w.left < NEARLY_OUT)
    }

    /// What a task takes: its price, less inside a subscription, more the
    /// further the account is ahead of its limits. A model with no known
    /// price is as dear as its account is full.
    fn spend(&self, now: i64) -> f64 {
        let room = tightest(&self.windows, now).map_or(0., |w| w.room(now));
        let pressure = 2_f64.powf(-room.clamp(-100., 100.) / 50.);
        let share = match self.billing {
            Billing::Included => INCLUDED,
            Billing::Metered => 1.,
            Billing::Free => 0.001,
            Billing::Local => 0.000_1,
        };
        let price = self.standing.as_ref().and_then(|s| s.cost).unwrap_or(1.);
        price.max(0.000_1) * share * pressure
    }

    fn time(&self) -> f64 {
        self.standing
            .as_ref()
            .and_then(|s| s.time)
            .unwrap_or(f64::MAX)
    }

    fn score(&self) -> f64 {
        self.standing.as_ref().map_or(0., |s| s.intelligence)
    }

    fn pick(self, now: i64) -> Option<Pick> {
        let left = tightest(&self.windows, now).map(|w| (w.label.clone(), w.left));
        Some(Pick {
            preset: self.preset,
            standing: self.standing?,
            left,
        })
    }
}

/// One rung for each model and effort of a pool: the account with the most
/// room takes it. The first account wins a tie.
fn one_account_each(rungs: Vec<Rung>, now: i64) -> Vec<Rung> {
    let mut best: BTreeMap<(String, String, Option<String>), Rung> = BTreeMap::new();
    for rung in rungs.into_iter().take(MOST) {
        let key = (
            rung.pool.clone(),
            rung.preset.model.clone(),
            rung.preset.effort.clone(),
        );
        let rank = |r: &Rung| (r.nearly_out(now), r.spend(now));
        let better = best.get(&key).is_none_or(|old| {
            let ((a, x), (b, y)) = (rank(&rung), rank(old));
            a.cmp(&b).then(x.total_cmp(&y)).is_lt()
        });
        if better {
            best.insert(key, rung);
        }
    }
    best.into_values().collect()
}

/// The rungs worth having: going right takes more and is always smarter.
fn frontier(mut rungs: Vec<Rung>, take: impl Fn(&Rung) -> f64) -> Vec<Rung> {
    rungs.sort_by(|a, b| {
        take(a)
            .total_cmp(&take(b))
            .then(b.score().total_cmp(&a.score()))
    });
    let mut kept: Vec<Rung> = Vec::new();
    for rung in rungs {
        if kept.last().is_none_or(|last| rung.score() > last.score()) {
            kept.push(rung);
        }
    }
    kept
}

/// Leave out the stops that say the least, the ends never, until few remain.
fn thin(mut rungs: Vec<Rung>, take: impl Fn(&Rung) -> f64) -> Vec<Rung> {
    for _ in 0..MOST {
        if rungs.len() <= STOPS {
            break;
        }
        let place = |r: &Rung| (take(r).max(f64::MIN_POSITIVE).ln(), r.score());
        let weakest = rungs
            .windows(3)
            .enumerate()
            .filter_map(|(at, three)| {
                let [a, b, c] = three else { return None };
                let ((ax, ay), (bx, by), (cx, cy)) = (place(a), place(b), place(c));
                let twice = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay);
                // Above the line between its neighbors a stop earns its place.
                Some((at.saturating_add(1), -twice))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((at, _)) = weakest else { break };
        rungs.remove(at);
    }
    rungs
}

/// Drop the strong end while a point more costs more than it should.
fn affordable(mut rungs: Vec<Rung>) -> Vec<Rung> {
    let price = |r: &Rung| r.standing.as_ref().and_then(|s| s.cost).unwrap_or(0.);
    for _ in 0..MOST {
        let Some([.., before, last]) = rungs.get(..) else {
            break;
        };
        let gain = (last.score() - before.score()).max(0.01);
        if rungs.len() <= 2 || (price(last) - price(before)) / gain <= DEAR {
            break;
        }
        rungs.pop();
    }
    rungs
}

/// The recommended stops, light first and strongest last. A model on the
/// user's own machine, one without scores and an account nearly out of usage
/// are used only when nothing else can fill the slider.
#[must_use]
pub fn ladder(rungs: Vec<Rung>, strategy: Strategy, now: i64) -> Vec<Pick> {
    let known = rungs
        .into_iter()
        .take(MOST)
        .filter(|r| r.standing.is_some() && !r.spent(now))
        .collect();
    let all = one_account_each(known, now);
    let (own, hosted): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|r| r.billing == Billing::Local);
    let (tight, roomy): (Vec<_>, Vec<_>) = hosted.into_iter().partition(|r| r.nearly_out(now));
    let mut found = Vec::new();
    let mut pool = Vec::new();
    for group in [roomy, tight, own] {
        pool.extend(group);
        found = climb(pool.clone(), strategy, now);
        if found.len() >= 2 {
            break;
        }
    }
    found.into_iter().filter_map(|r| r.pick(now)).collect()
}

fn climb(mut rungs: Vec<Rung>, strategy: Strategy, now: i64) -> Vec<Rung> {
    let best = rungs.iter().map(Rung::score).fold(0., f64::max);
    rungs.retain(|r| r.score() >= best - strategy.reach());
    match strategy {
        Strategy::Fastest => thin(frontier(rungs, Rung::time), Rung::time),
        Strategy::Saver => {
            let spend = |r: &Rung| r.spend(now);
            thin(affordable(frontier(rungs, spend)), spend)
        }
        Strategy::Balanced | Strategy::Smartest => {
            let spend = |r: &Rung| r.spend(now);
            thin(frontier(rungs, spend), spend)
        }
    }
}

/// Connections whose models run on the user's own machine.
const HOME: [&str; 10] = [
    "local",
    "localhost",
    "ollama",
    "lmstudio",
    "lm-studio",
    "llama-cpp",
    "llama.cpp",
    "llamacpp",
    "vllm",
    "mlx",
];

/// How a provider's tool pays for a model.
#[must_use]
pub fn billing(command: &str, model: &str) -> Billing {
    let connection = model.split_once('/').map_or("", |(name, _)| name);
    let connection = connection.to_ascii_lowercase();
    if HOME.contains(&connection.as_str()) {
        Billing::Local
    } else if model.ends_with("-free") || model.ends_with(":free") {
        Billing::Free
    } else if matches!(command, "codex" | "claude" | "agy" | "grok")
        || connection.ends_with("-unlimited")
    {
        Billing::Included
    } else {
        Billing::Metered
    }
}

#[cfg(test)]
mod tests;
