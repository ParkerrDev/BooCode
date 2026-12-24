//! Counts what was said. Each prompt counts a phrase once, so one pasted
//! page never makes a habit.
use super::{App, Habits, Often, Said};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const DAY: i64 = 86_400;
const HOUR: i64 = 3_600;
/// Rows kept of each list.
const ROWS: usize = 12;
/// A longer prompt is mostly pasted. It counts, but its words do not.
const PASTED: usize = 1_500;
/// The longest phrase, in words.
const PHRASE: usize = 5;

/// Words that say nothing about a person on their own.
const PLAIN: &str = " a about after again all also am an and any are as at back be because been before being but by can cant come could did didnt do does doesnt doing done dont down each else even every few for from get gets getting go going gonna got had has have having he her here hers him his how i id if ill im in into is isnt it its ive just know let lets like ll lot made make makes making many maybe me more most much must my need needs no not now of off ok okay on once one ones only onto or other our out over own please put re really right s same say see she should so some something still stuff such sure t take than that thats the their them then there theres these they theyre thing things think this those though through to too try up us use used using ve very want was wasnt way we well were what whats when where which while who why will with wont would yeah yes yet you your youre ";
/// Words a phrase does not open or close with.
const LOOSE: &str =
    " a an and as at but by for from if in into is it its of on or so than that the then to with ";

fn listed(list: &str, word: &str) -> bool {
    list.contains(&format!(" {} ", word.replace(['\'', '’'], "")))
}

/// About four characters make a token.
fn tokens(body: &str) -> u64 {
    u64::try_from(body.chars().count().div_ceil(4)).unwrap_or(u64::MAX)
}

/// The words of a line, lowercase, without links, paths, code and numbers.
fn words(line: &str) -> Vec<String> {
    line.split_whitespace()
        .filter(|w| !w.contains(['/', '\\', '_', '=', '@', '{', '}', '<', '>', '`', '$', '#']))
        .flat_map(|w| w.split(|c: char| !(c.is_alphabetic() || matches!(c, '\'' | '’' | '-'))))
        .map(|w| w.trim_matches(['\'', '’', '-']).to_lowercase())
        .filter(|w| !w.is_empty() && w.chars().count() <= 24)
        .collect()
}

/// A body without its fenced code.
fn prose(body: &str) -> String {
    let mut fenced = false;
    let mut kept = String::new();
    for line in body.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if !fenced {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    kept
}

fn sentences(body: &str) -> Vec<String> {
    let mut all = Vec::new();
    for line in body.lines() {
        let mut now = String::new();
        let mut chars = line.trim().chars().peekable();
        while let Some(c) = chars.next() {
            now.push(c);
            let ends = matches!(c, '.' | '!' | '?')
                && chars.peek().is_none_or(|next| next.is_whitespace());
            if ends {
                all.push(std::mem::take(&mut now));
            }
        }
        all.push(now);
    }
    all.into_iter()
        .map(|s| {
            s.trim()
                .trim_start_matches(['-', '*', '•', '>', ' '])
                .to_owned()
        })
        .filter(|s| !s.is_empty())
        .collect()
}

/// Counts under a folded key and shows the latest way it was written.
#[derive(Default)]
struct Tally(HashMap<String, (usize, String)>);

impl Tally {
    fn add(&mut self, key: String, shown: &str) {
        let entry = self.0.entry(key).or_default();
        entry.0 = entry.0.saturating_add(1);
        shown.clone_into(&mut entry.1);
    }

    fn top(self, least: usize) -> Vec<(String, Often)> {
        let mut rows: Vec<(String, Often)> = self
            .0
            .into_iter()
            .filter(|(_, (times, _))| *times >= least)
            .map(|(key, (times, words))| (key, Often { words, times }))
            .collect();
        rows.sort_by(|a, b| (b.1.times, &a.0).cmp(&(a.1.times, &b.0)));
        rows
    }
}

/// Runs of words that come back, longest first inside each other.
fn phrases(prompts: &[Vec<Vec<String>>]) -> Vec<Often> {
    let mut found: Vec<(Vec<&str>, usize)> = Vec::new();
    let mut frequent: HashSet<Vec<&str>> = HashSet::new();
    for size in 2..=PHRASE {
        let mut counts: HashMap<Vec<&str>, usize> = HashMap::new();
        for prompt in prompts {
            let mut seen: HashSet<Vec<&str>> = HashSet::new();
            for sentence in prompt {
                for run in sentence.windows(size) {
                    let run: Vec<&str> = run.iter().map(String::as_str).collect();
                    let head = run.get(..size.saturating_sub(1)).unwrap_or_default();
                    // A long run can only come back when its start does.
                    if size == 2 || frequent.contains(head) {
                        seen.insert(run);
                    }
                }
            }
            for run in seen {
                let times = counts.entry(run).or_default();
                *times = times.saturating_add(1);
            }
        }
        counts.retain(|_, times| *times >= 3);
        frequent = counts.keys().cloned().collect();
        found.extend(counts);
    }
    found.retain(|(run, _)| {
        let edge = |w: Option<&&str>| w.is_none_or(|w| listed(LOOSE, w));
        !edge(run.first()) && !edge(run.last()) && run.iter().any(|w| !listed(PLAIN, w))
    });
    // The longest and most said first, so a part of a phrase shows only when
    // it is said much more than the whole.
    found.sort_by_key(|(run, times)| {
        let weight = times.saturating_mul(run.len().saturating_sub(1));
        (std::cmp::Reverse(weight), run.join(" "))
    });
    let mut kept: Vec<(String, usize)> = Vec::new();
    for (run, times) in found.into_iter().take(4_000) {
        let words = run.join(" ");
        let padded = format!(" {words} ");
        let covered = kept.iter().any(|(other, _)| {
            let other = format!(" {other} ");
            other.contains(&padded) || padded.contains(&other)
        });
        if !covered {
            kept.push((words, times));
        }
        if kept.len() >= ROWS {
            break;
        }
    }
    kept.into_iter()
        .map(|(words, times)| Often { words, times })
        .collect()
}

fn lengths(said: &[&Said], habits: &mut Habits) {
    let mut sizes: Vec<u64> = said.iter().map(|s| tokens(&s.body)).collect();
    sizes.sort_unstable();
    let total = sizes.iter().fold(0_u64, |a, b| a.saturating_add(*b));
    let count = u64::try_from(sizes.len()).unwrap_or(u64::MAX);
    habits.average = total.checked_div(count).unwrap_or_default();
    habits.middle = sizes.get(sizes.len() / 2).copied().unwrap_or_default();
    habits.longest = sizes.last().copied().unwrap_or_default();
}

fn times(said: &[&Said], offset: i64, habits: &mut Habits) {
    let mut days = BTreeSet::new();
    let mut hours: BTreeMap<i64, usize> = BTreeMap::new();
    for at in said.iter().filter_map(|s| s.at) {
        let local = at.saturating_add(offset);
        days.insert(local.div_euclid(DAY));
        let hour = hours.entry(local.rem_euclid(DAY) / HOUR).or_default();
        *hour = hour.saturating_add(1);
    }
    habits.days = days.len();
    habits.hour = hours
        .into_iter()
        .max_by_key(|(hour, n)| (*n, std::cmp::Reverse(*hour)))
        .and_then(|(hour, _)| u8::try_from(hour).ok());
}

/// Counts `said`, only what is newer than `since` when it is given. `offset`
/// is this computer's clock in seconds from UTC.
#[must_use]
pub fn count(said: &[Said], since: Option<i64>, offset: i64) -> Habits {
    let said: Vec<&Said> = said
        .iter()
        .filter(|s| since.is_none_or(|t| s.at.is_some_and(|at| at >= t)))
        .collect();
    let mut habits = Habits {
        prompts: said.len(),
        ..Habits::default()
    };
    let mut apps: BTreeMap<App, usize> = BTreeMap::new();
    let (mut whole, mut parts, mut single) = (Tally::default(), Tally::default(), Tally::default());
    let mut spoken = Vec::new();
    for one in &said {
        let app = apps.entry(one.app).or_default();
        *app = app.saturating_add(1);
        let prose = prose(&one.body);
        let all = words(&prose);
        let n = u64::try_from(all.len()).unwrap_or(u64::MAX);
        habits.words = habits.words.saturating_add(n);
        if all.is_empty() || all.len() > PASTED {
            continue;
        }
        whole.add(all.join(" "), one.body.trim());
        for word in all.iter().filter(|w| w.len() > 2 && !listed(PLAIN, w)) {
            single.add(word.clone(), word);
        }
        let sentences: Vec<(String, Vec<String>)> = sentences(&prose)
            .into_iter()
            .map(|s| {
                let words = words(&s);
                (s, words)
            })
            .collect();
        for (shown, words) in &sentences {
            if (2..=40).contains(&words.len()) {
                parts.add(words.join(" "), shown);
            }
        }
        spoken.push(sentences.into_iter().map(|(_, w)| w).collect::<Vec<_>>());
    }
    lengths(&said, &mut habits);
    times(&said, offset, &mut habits);
    let whole = whole.top(2);
    let same: BTreeMap<&str, usize> = whole.iter().map(|(k, o)| (k.as_str(), o.times)).collect();
    // A sentence only ever sent by itself is already listed as a prompt.
    habits.sentences = parts
        .top(2)
        .into_iter()
        .filter(|(key, o)| same.get(key.as_str()).is_none_or(|n| *n < o.times))
        .map(|(_, o)| o)
        .take(ROWS)
        .collect();
    habits.repeated = whole.into_iter().map(|(_, o)| o).take(ROWS).collect();
    habits.common = single
        .top(2)
        .into_iter()
        .map(|(_, o)| o)
        .take(ROWS.saturating_mul(2))
        .collect();
    habits.phrases = phrases(&spoken);
    habits.apps = apps.into_iter().collect();
    habits
}
