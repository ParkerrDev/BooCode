//! When a private session save runs after typing: `DraftSave` in
//! `src/session/drafts.rs`, included here so the driver can call its
//! clock-taking `record` and `remaining` with chosen instants.

use crate::cases::{Rng, Rule};

type Inputs = Vec<Vec<Vec<u8>>>;

#[expect(dead_code, reason = "the clock-reading wrappers are not driven")]
mod real {
    include!("../../src/session/drafts.rs");

    /// Runs a script of events against a fresh `DraftSave`, with every
    /// time in nanoseconds after one base instant: `e T` typing at T,
    /// `f T` a failed save at T (`failed` with the clock at T), `s` a
    /// save, `r T` the wait at T, written as nanoseconds or `-`.
    pub fn run(script: &str) -> Option<String> {
        let base = Instant::now();
        let save = DraftSave::default();
        let mut out = Vec::new();
        let mut words = script.split(' ');
        while let Some(op) = words.next() {
            if op == "s" {
                save.saved();
                continue;
            }
            let at = base.checked_add(Duration::from_nanos(words.next()?.parse().ok()?))?;
            match op {
                "e" => save.record(at),
                "f" => save.0.set(Some(Pending::Retry(at))),
                "r" => out.push(
                    save.remaining(at)
                        .map_or_else(|| "-".to_owned(), |d| d.as_nanos().to_string()),
                ),
                _ => return None,
            }
        }
        Some(out.join(" "))
    }
}

/// One field, the script. The waits each `r` reads, or none for a script
/// the driver rejects. The cases keep times below 2^63.
fn draft_wait(fields: &[&str]) -> Option<Vec<u8>> {
    real::run(fields.first()?).map(String::into_bytes)
}

const SCRIPTS: [&str; 25] = [
    "",
    "r 0",
    "e 0 r 0 r 399999999 r 400000000 r 400000001",
    "e 0 e 300000000 r 300000000 r 2000000000 r 1999999999",
    "e 1000 r 0",
    "e 5 e 3 r 4",
    "f 0 r 0 r 4999999999 r 5000000000 r 6000000000",
    "f 0 e 10 r 10 s r 10",
    "e 0 f 100 r 100 e 200 r 200",
    "s r 0",
    "e 0 s e 500 r 500 r 900000000",
    "r 9223372036854775807",
    "e 0 r 9223372036854775807",
    "e +5 r 005",
    "e 1 r",
    "e 1  r 1",
    "s s",
    "e 1 r 1 ",
    "e 1 r 1x",
    "e  r 1",
    "e + r 1",
    "e 1 s r 1",
    "x 1",
    "e",
    "e -1",
];

fn scripts(seed: u64, count: usize) -> Vec<String> {
    let mut rng = Rng::new(seed);
    let steps = [0_u64, 1, 399_999_999, 400_000_000, 1_000_000, 100_000_000, 2_000_000_000];
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let mut now: u64 = steps.get(rng.below(steps.len())).copied().unwrap_or(0);
        let mut words = Vec::new();
        for _ in 0..rng.below(12).saturating_add(1) {
            let step = steps.get(rng.below(steps.len())).copied().unwrap_or(0);
            now = if rng.below(5) == 0 {
                now.saturating_sub(step)
            } else {
                now.saturating_add(step)
            };
            match rng.below(6) {
                0 | 1 => words.push(format!("e {now}")),
                2 => words.push(format!("f {now}")),
                3 => words.push("s".to_owned()),
                _ => words.push(format!("r {now}")),
            }
        }
        words.push(format!("r {now}"));
        out.push(words.join(" "));
    }
    out
}

pub fn pieces() -> Vec<(Rule, Inputs)> {
    let mut inputs: Inputs = SCRIPTS.iter().map(|s| vec![s.as_bytes().to_vec()]).collect();
    inputs.extend(scripts(0x5eed_0013, 1500).into_iter().map(|s| vec![s.into_bytes()]));
    vec![(Rule::text("draft_wait", 1, draft_wait), inputs)]
}
