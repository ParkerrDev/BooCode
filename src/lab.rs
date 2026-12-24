//! Experiments with what a request carries. All of it is off until the person
//! turns it on, and a thread's saved messages are never changed by it.
use crate::{Result, Store};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Which earlier messages go along with a prompt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum History {
    /// The latest, as many as fit.
    Newest,
    /// Those that are about what the prompt is about.
    #[default]
    Relevant,
    None,
}

/// Something left out of a request or asked of the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Trick {
    /// No code from earlier replies.
    Code,
    /// No MCP servers and no skills.
    Lean,
    /// None of `BooCode`'s own tools.
    Tools,
    /// Answers in a few sentences.
    Brief,
    /// Only the lines that change.
    Diffs,
}

impl Trick {
    pub const ALL: [Self; 5] = [
        Self::Code,
        Self::Lean,
        Self::Tools,
        Self::Brief,
        Self::Diffs,
    ];

    /// What the request asks for, for the ones that ask.
    fn asks(self) -> Option<&'static str> {
        match self {
            Self::Brief => Some("Answer in a few short sentences."),
            Self::Diffs => Some("Show only the lines you change, never whole files."),
            Self::Code | Self::Lean | Self::Tools => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lab {
    pub on: bool,
    pub history: History,
    /// The latest exchanges that always go along.
    pub keep: u8,
    /// The most tokens of history, counted as four bytes each.
    pub budget: u32,
    /// The longest one message may be, in tokens. Zero leaves it whole.
    pub shorten: u32,
    pub tricks: BTreeSet<Trick>,
}

impl Default for Lab {
    fn default() -> Self {
        Self {
            on: false,
            history: History::default(),
            keep: 1,
            budget: 8_000,
            shorten: 0,
            tricks: BTreeSet::new(),
        }
    }
}

const TOKEN: usize = 4;
/// Messages looked at for what a prompt is about.
pub(crate) const LOOKED: u32 = 200;
/// An exchange this much weaker than the best one is about something else.
const WEAK: f64 = 0.2;

impl Lab {
    #[must_use]
    pub fn has(&self, trick: Trick) -> bool {
        self.on && self.tricks.contains(&trick)
    }

    /// For a prompt that goes without history, whether or not the rest is on.
    fn empty(&mut self) {
        if !self.on {
            self.tricks.clear();
        }
        self.on = true;
        self.history = History::None;
    }

    fn most(&self) -> usize {
        usize::try_from(self.budget)
            .unwrap_or(usize::MAX)
            .saturating_mul(TOKEN)
    }

    /// The prompt with what the switches ask of the answer.
    pub(crate) fn asking(&self, prompt: String) -> String {
        if !self.on {
            return prompt;
        }
        let asks = self.tricks.iter().filter_map(|t| t.asks());
        asks.fold(prompt, |text, ask| format!("{text}\n\n{ask}"))
    }

    fn cut(&self, item: &Past) -> String {
        let mut text = if self.has(Trick::Code) && !item.asked {
            without_code(&item.text)
        } else {
            item.text.clone()
        };
        let most = usize::try_from(self.shorten)
            .unwrap_or(usize::MAX)
            .saturating_mul(TOKEN);
        if most > 0 && text.len() > most {
            let half = most / 2;
            let head = text.floor_char_boundary(half);
            let tail = text.ceil_char_boundary(text.len().saturating_sub(half));
            text = format!(
                "{}\n[Shortened]\n{}",
                text.get(..head).unwrap_or_default(),
                text.get(tail..).unwrap_or_default().trim_end(),
            );
            text.push('\n');
        }
        text
    }

    /// The earlier messages that go along, oldest first.
    pub(crate) fn choose(&self, past: &[Past], prompt: &str) -> Vec<String> {
        if self.history == History::None {
            return Vec::new();
        }
        let groups = exchanges(past);
        let texts: Vec<Vec<String>> = groups
            .iter()
            .map(|g| g.iter().map(|item| self.cut(item)).collect())
            .collect();
        let mut order: Vec<usize> = (0..groups.len()).rev().collect();
        if self.history == History::Relevant {
            let marks = marks(&groups, prompt);
            let best = marks.iter().copied().fold(0., f64::max);
            let mark = |i: usize| marks.get(i).copied().unwrap_or_default();
            let mut rest = order.split_off(usize::from(self.keep).min(order.len()));
            rest.retain(|i| best > 0. && mark(*i) >= best * WEAK);
            rest.sort_by(|a, b| mark(*b).total_cmp(&mark(*a)));
            order.extend(rest);
        }
        let mut left = self.most();
        let mut kept = BTreeSet::new();
        for i in order {
            let size = texts.get(i).map_or(0, |t| {
                t.iter().fold(0_usize, |n, x| n.saturating_add(x.len()))
            });
            if let Some(rest) = left.checked_sub(size) {
                left = rest;
                kept.insert(i);
            } else if self.history == History::Newest {
                break;
            }
        }
        kept.into_iter()
            .filter_map(|i| texts.get(i))
            .flatten()
            .cloned()
            .collect()
    }
}

/// An earlier message as the request would carry it.
pub(crate) struct Past {
    pub asked: bool,
    pub text: String,
}

/// A prompt with the replies to it stay together.
fn exchanges(past: &[Past]) -> Vec<Vec<&Past>> {
    let mut groups: Vec<Vec<&Past>> = Vec::new();
    for item in past {
        match groups.last_mut() {
            Some(group) if !item.asked => group.push(item),
            _ => groups.push(vec![item]),
        }
    }
    groups
}

fn terms(text: &str) -> BTreeMap<String, u32> {
    let mut found = BTreeMap::new();
    let words = text
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| w.len() >= 3)
        .take(20_000)
        .map(str::to_lowercase)
        .filter(|w| !EMPTY.contains(&w.as_str()));
    for word in words {
        let count: &mut u32 = found.entry(word).or_default();
        *count = count.saturating_add(1);
    }
    found
}

fn count(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// Words that say nothing about what a message is about.
const EMPTY: [&str; 64] = [
    "about",
    "after",
    "all",
    "also",
    "and",
    "any",
    "are",
    "assistant",
    "because",
    "been",
    "but",
    "can",
    "could",
    "did",
    "does",
    "for",
    "from",
    "get",
    "had",
    "has",
    "have",
    "how",
    "into",
    "its",
    "just",
    "like",
    "make",
    "more",
    "need",
    "not",
    "now",
    "one",
    "only",
    "our",
    "out",
    "please",
    "same",
    "should",
    "some",
    "than",
    "that",
    "the",
    "their",
    "them",
    "then",
    "there",
    "these",
    "they",
    "this",
    "those",
    "use",
    "user",
    "want",
    "was",
    "were",
    "what",
    "when",
    "where",
    "which",
    "will",
    "with",
    "would",
    "you",
    "your",
];

/// How much each exchange is about the prompt, by the usual word weights.
fn marks(groups: &[Vec<&Past>], prompt: &str) -> Vec<f64> {
    let asked = terms(prompt);
    let texts: Vec<BTreeMap<String, u32>> = groups
        .iter()
        .map(|g| {
            terms(
                &g.iter()
                    .map(|p| p.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        })
        .collect();
    let long = |t: &BTreeMap<String, u32>| t.values().fold(0., |n, v| n + f64::from(*v));
    let all = count(texts.len()).max(1.);
    let usual = (texts.iter().map(long).sum::<f64>() / all).max(1.);
    let rare: BTreeMap<&String, f64> = asked
        .keys()
        .map(|word| {
            let with = count(texts.iter().filter(|t| t.contains_key(word)).count());
            (word, ((all - with + 0.5) / (with + 0.5)).ln_1p())
        })
        .collect();
    texts
        .iter()
        .map(|t| {
            let size = 1.2 * (0.25 + 0.75 * long(t) / usual);
            rare.iter().fold(0., |sum, (word, rare)| {
                let n = t.get(*word).copied().map_or(0., f64::from);
                sum + rare * n * 2.2 / (n + size)
            })
        })
        .collect()
}

fn without_code(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for line in text.split_inclusive('\n') {
        if line.trim_start().starts_with("```") {
            inside = !inside;
            if inside {
                out.push_str("[Code left out]\n");
            }
        } else if !inside {
            out.push_str(line);
        }
    }
    out
}

/// What the next prompt of a thread would carry of its history.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Preview {
    pub messages: usize,
    pub tokens: usize,
    /// What it carries without any experiment.
    pub plain: usize,
}

pub(crate) fn read(db: &Connection) -> Result<Lab> {
    let saved: Option<String> = db
        .query_row("SELECT settings FROM lab WHERE id=1", [], |r| r.get(0))
        .optional()?;
    // One written by a newer version falls back to off.
    Ok(saved
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

/// The settings for one prompt, which takes back what was asked for it alone.
pub(crate) fn take(db: &Connection, thread: i64) -> Result<Lab> {
    let mut lab = read(db)?;
    let once = db.execute("DELETE FROM lab_alone WHERE thread=?", [thread])? > 0;
    if once {
        lab.empty();
    }
    Ok(lab)
}

impl Store {
    /// # Errors
    /// Returns storage errors.
    pub fn lab(&self) -> Result<Lab> {
        read(&self.db()?)
    }

    /// # Errors
    /// Returns storage errors.
    pub fn set_lab(&self, lab: &Lab) -> Result<()> {
        self.change(
            "INSERT INTO lab(id,settings) VALUES(1,?) ON CONFLICT(id)
             DO UPDATE SET settings=excluded.settings",
            [serde_json::to_string(lab)?],
        )
        .map(drop)
    }

    /// Sends the thread's next prompt without any history, once.
    /// # Errors
    /// Returns storage errors.
    pub fn set_lab_alone(&self, thread: i64, on: bool) -> Result<()> {
        let sql = if on {
            "INSERT OR IGNORE INTO lab_alone(thread) VALUES(?)"
        } else {
            "DELETE FROM lab_alone WHERE thread=?"
        };
        self.change(sql, [thread]).map(drop)
    }

    /// Threads whose next prompt goes without history.
    /// # Errors
    /// Returns storage errors.
    pub fn lab_alone(&self) -> Result<BTreeSet<i64>> {
        Ok(self
            .db()?
            .prepare("SELECT thread FROM lab_alone LIMIT 4096")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// What this prompt would carry if it were sent now.
    /// # Errors
    /// Returns storage errors.
    pub fn lab_preview(&self, thread: i64, prompt: &str) -> Result<Preview> {
        let db = self.db()?;
        let parent: Option<i64> =
            db.query_row("SELECT parent FROM threads WHERE id=?", [thread], |r| {
                r.get(0)
            })?;
        let mut lab = read(&db)?;
        let alone: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM lab_alone WHERE thread=?)",
            params![thread],
            |r| r.get(0),
        )?;
        if alone {
            lab.empty();
        }
        let size = |lab: &Lab| {
            crate::run::context(&db, (thread, parent), (prompt, prompt), lab)
                .map(|(_, shared)| shared)
        };
        let (plain, sent) = (size(&Lab::default())?, size(&lab)?);
        let tokens = |bytes: u64| usize::try_from(bytes).unwrap_or(usize::MAX) / TOKEN;
        Ok(Preview {
            messages: usize::try_from(sent.messages).unwrap_or(usize::MAX),
            tokens: tokens(sent.bytes),
            plain: tokens(plain.bytes),
        })
    }
}

#[cfg(test)]
mod tests;
