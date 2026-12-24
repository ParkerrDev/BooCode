//! Model scores. Every number comes from the public snapshot Slopalytics
//! publishes, which holds the Artificial Analysis results for each model and
//! effort: intelligence, cost, tokens and time per task, speed and prices.
//! No key is used, and Artificial Analysis itself is never read by a program,
//! which its terms do not allow.
mod featured;
mod plans;
mod scores;
pub(crate) mod sources;

pub use plans::{PlanReport, PlanUsage};
pub use scores::{Board, Standing, line, model_slug, order};
use serde::{Deserialize, Serialize};
pub use sources::{Entry, Listing, Metric, Reading, Source, number};

/// All measured models, as one reading of the snapshot.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    pub source: String,
    /// When this computer read the snapshot, in RFC 3339.
    pub retrieved: String,
    /// When the snapshot was made, in RFC 3339, or empty.
    pub published: String,
    pub variants: Vec<Variant>,
    #[serde(skip)]
    pub warning: Option<String>,
}

/// What one task of a benchmark took. Nothing here is estimated.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    pub intelligence: Option<f64>,
    /// US dollars per task, at the model's API price.
    pub cost: Option<f64>,
    pub cost_total: Option<f64>,
    pub tokens: Option<f64>,
    pub tokens_total: Option<f64>,
    /// Seconds per task.
    pub time: Option<f64>,
}

/// One model at one reasoning effort.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Variant {
    /// Its name in web addresses, such as `claude-opus-5-6-high`.
    pub id: String,
    /// The published name with its effort, as in "Claude Opus 5.6 (high)".
    pub name: String,
    pub maker: String,
    pub released: String,
    pub open: bool,
    pub deprecated: bool,
    /// The Artificial Analysis Intelligence Index.
    pub all: Task,
    /// Its coding part alone.
    pub code: Task,
    /// Output tokens per second.
    pub speed: Option<f64>,
    /// US dollars per million tokens.
    pub input: Option<f64>,
    pub output: Option<f64>,
    pub context: Option<f64>,
    /// Percent of T3 Code turns, all efforts of the model together.
    pub share: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum Ranking {
    #[default]
    Intelligence,
    Coding,
    Cost,
    Time,
    Tokens,
    Speed,
    Input,
    Output,
}

impl Ranking {
    pub const ALL: [Self; 8] = [
        Self::Intelligence,
        Self::Coding,
        Self::Cost,
        Self::Time,
        Self::Tokens,
        Self::Speed,
        Self::Input,
        Self::Output,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Intelligence => "Intelligence",
            Self::Coding => "Coding",
            Self::Cost => "Cost per task",
            Self::Time => "Time per task",
            Self::Tokens => "Tokens per task",
            Self::Speed => "Speed",
            Self::Input => "Input price",
            Self::Output => "Output price",
        }
    }

    #[must_use]
    pub fn unit(self) -> &'static str {
        match self {
            Self::Intelligence | Self::Coding => "points",
            Self::Cost => "USD",
            Self::Time => "seconds",
            Self::Tokens => "tokens",
            Self::Speed => "tokens/s",
            Self::Input | Self::Output => "USD / 1M tokens",
        }
    }

    /// Whether a larger number is the better one.
    #[must_use]
    pub fn highest(self) -> bool {
        matches!(self, Self::Intelligence | Self::Coding | Self::Speed)
    }
}

impl Variant {
    #[must_use]
    pub fn measure(&self, rank: Ranking) -> Option<f64> {
        match rank {
            Ranking::Intelligence => self.all.intelligence,
            Ranking::Coding => self.code.intelligence,
            Ranking::Cost => self.all.cost,
            Ranking::Time => self.all.time,
            Ranking::Tokens => self.all.tokens,
            Ranking::Speed => self.speed,
            Ranking::Input => self.input,
            Ranking::Output => self.output,
        }
    }

    /// This model's public page.
    #[must_use]
    pub fn url(&self) -> String {
        format!("https://artificialanalysis.ai/models/{}", self.id)
    }
}

impl Comparison {
    #[must_use]
    pub fn report(&self) -> String {
        let mut lines: Vec<String> = self.warning.iter().cloned().collect();
        lines.push(format!(
            "Artificial Analysis via Slopalytics · {}\n{}",
            self.date(),
            self.source
        ));
        if self.variants.is_empty() {
            lines.push("No measured models matched.".into());
        }
        for v in self.variants.iter().take(2000) {
            let values: Vec<String> = Ranking::ALL
                .iter()
                .map(|r| match v.measure(*r) {
                    Some(n) => format!("{} {} {}", r.label(), number(n), r.unit()),
                    None => format!("{} not reported", r.label()),
                })
                .collect();
            lines.push(format!("{}\n{}\n{}", v.name, values.join(" · "), v.url()));
        }
        lines.join("\n\n")
    }

    /// The day the numbers describe.
    #[must_use]
    pub fn date(&self) -> &str {
        let stamp = if self.published.is_empty() {
            &self.retrieved
        } else {
            &self.published
        };
        stamp.split_once('T').map_or(stamp.as_str(), |(day, _)| day)
    }
}

fn clean(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_control()).take(512).collect()
}
