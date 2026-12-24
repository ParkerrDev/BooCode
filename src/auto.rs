//! Reads how hard a prompt is, without asking a model, so that the model can
//! follow the work. The stops it chooses from are the ladder's, which already
//! know every account, its price and what is left of its limits.

/// How much a prompt asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    Light,
    Normal,
    Hard,
    Hardest,
}

impl Weight {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light work",
            Self::Normal => "Everyday work",
            Self::Hard => "Hard work",
            Self::Hardest => "The hardest work",
        }
    }

    /// Which of the stops, light first and strongest last, takes this.
    #[must_use]
    pub fn stop(self, stops: usize) -> Option<usize> {
        let last = stops.checked_sub(1)?;
        let part = |of: usize, more: usize| last.saturating_mul(of).saturating_add(more) / 3;
        Some(match self {
            Self::Light => 0,
            Self::Normal => part(1, 1).min(last),
            Self::Hard => part(2, 2).min(last),
            Self::Hardest => last,
        })
    }
}

/// Words that say a task takes thought.
const HARD: [&str; 42] = [
    "algorithm",
    "architecture",
    "async",
    "audit",
    "benchmark",
    "concurrency",
    "crash",
    "deadlock",
    "debug",
    "design",
    "diagnose",
    "encryption",
    "entire",
    "every",
    "from scratch",
    "integrate",
    "investigate",
    "migrate",
    "optimize",
    "overflow",
    "performance",
    "plan",
    "port",
    "prove",
    "race condition",
    "redesign",
    "refactor",
    "regression",
    "research",
    "reverse engineer",
    "rewrite",
    "root cause",
    "security",
    "segfault",
    "thorough",
    "throughout",
    "implement",
    "leak",
    "protocol",
    "schema",
    "whole",
    "why does",
];
/// Words that say it does not.
const LIGHT: [&str; 22] = [
    "typo",
    "rename",
    "reword",
    "what is",
    "what's",
    "where is",
    "which file",
    "commit",
    "push",
    "format",
    "lint",
    "list",
    "show me",
    "comment",
    "bump",
    "summarize",
    "tl;dr",
    "translate",
    "spelling",
    "run the tests",
    "open",
    "print",
];
/// Answers that go on with what is under way.
const GO_ON: [&str; 20] = [
    "yes",
    "yeah",
    "yep",
    "ok",
    "okay",
    "sure",
    "continue",
    "go on",
    "go ahead",
    "do it",
    "both",
    "proceed",
    "keep going",
    "next",
    "thanks",
    "thank you",
    "no",
    "please do",
    "try again",
    "retry",
];
/// What a pasted failure looks like.
const TRACES: [&str; 6] = [
    "traceback (most recent",
    "panicked at",
    "error[e",
    "stack trace",
    "segmentation fault",
    "exception in",
];

/// Prompts longer than this say no more about their difficulty.
const READ: usize = 32 * 1024;

fn holds(text: &str, word: &str) -> bool {
    text.match_indices(word).take(64).any(|(at, _)| {
        text.get(..at)
            .and_then(|before| before.chars().next_back())
            .is_none_or(|c| !c.is_alphanumeric())
    })
}

/// Whether a prompt only goes on with what is under way, so the model stays.
#[must_use]
pub fn goes_on(prompt: &str) -> bool {
    let text = prompt
        .trim()
        .trim_end_matches(['.', '!', ','])
        .to_lowercase();
    text.len() <= 40
        && GO_ON.iter().any(|word| {
            text.strip_prefix(word).is_some_and(|rest| {
                rest.split_whitespace().count() <= 3
                    && rest.chars().next().is_none_or(|c| !c.is_alphanumeric())
            })
        })
}

/// How hard a prompt with this many files is.
#[must_use]
pub fn weigh(prompt: &str, files: usize) -> Weight {
    let end = prompt.floor_char_boundary(READ);
    let text = prompt.get(..end).unwrap_or_default().to_lowercase();
    let words = text.split_whitespace().count();
    let steps = text
        .lines()
        .filter(|line| {
            let line = line.trim_start();
            line.starts_with(['-', '*', '•'])
                || line.split_once(['.', ')']).is_some_and(|(n, _)| {
                    !n.is_empty() && n.len() <= 2 && n.chars().all(|c| c.is_ascii_digit())
                })
        })
        .count();
    let over = |n: usize, limits: &[usize]| limits.iter().filter(|limit| n > **limit).count();
    let hard = HARD.iter().filter(|word| holds(&text, word)).count().min(4);
    let light = LIGHT.iter().any(|word| holds(&text, word));
    let trace = TRACES.iter().any(|word| text.contains(word));
    let points = over(words, &[60, 200, 500])
        .saturating_add(over(steps, &[2, 7]))
        .saturating_add(over(files, &[3]))
        .saturating_add(hard)
        .saturating_add(usize::from(trace));
    match points {
        0 if light || words <= 3 => Weight::Light,
        1 if light && words <= 12 => Weight::Light,
        0 | 1 => Weight::Normal,
        2 | 3 => Weight::Hard,
        _ => Weight::Hardest,
    }
}

#[cfg(test)]
mod tests {
    use super::{Weight, goes_on, weigh};

    #[test]
    fn the_work_decides_the_weight() {
        for (prompt, weight) in [
            ("hi", Weight::Light),
            ("Fix the typo in the readme", Weight::Light),
            ("What is a semaphore?", Weight::Light),
            (
                "Add a dark mode toggle to the settings page",
                Weight::Normal,
            ),
            ("The login button does nothing on my phone", Weight::Normal),
            ("Find the root cause of this deadlock", Weight::Hard),
            (
                "Refactor the parser and optimize the hot loop",
                Weight::Hard,
            ),
            (
                "Investigate the memory leak, redesign the cache and migrate every caller",
                Weight::Hardest,
            ),
        ] {
            assert_eq!(weigh(prompt, 0), weight, "{prompt}");
        }
        let long = "Make this better. ".repeat(200);
        assert!(weigh(&long, 0) >= Weight::Hard);
    }

    #[test]
    fn an_answer_goes_on_with_the_model_it_has() {
        for prompt in ["yes", "Yes, do it", "ok.", "Continue", "go ahead please"] {
            assert!(goes_on(prompt), "{prompt}");
        }
        for prompt in [
            "Yesterday it broke",
            "no, rewrite the whole thing from scratch",
            "nothing",
        ] {
            assert!(!goes_on(prompt), "{prompt}");
        }
    }

    #[test]
    fn every_ladder_has_a_stop_for_every_weight() {
        let all = [Weight::Light, Weight::Normal, Weight::Hard, Weight::Hardest];
        assert_eq!(all.map(|w| w.stop(0)), [None; 4]);
        assert_eq!(all.map(|w| w.stop(1)), [Some(0); 4]);
        assert_eq!(all.map(|w| w.stop(2)), [Some(0), Some(0), Some(1), Some(1)]);
        assert_eq!(all.map(|w| w.stop(6)), [Some(0), Some(2), Some(4), Some(5)]);
    }
}
