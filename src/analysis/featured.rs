//! The models the Intelligence Index chart starts with, as on the front page
//! of Artificial Analysis: the strongest effort of each current model.
use super::{Comparison, Variant, line};
use std::collections::BTreeMap;

/// The site's own choice on the day below.
const FIRST: [&str; 30] = [
    "claude-opus-5-6",
    "claude-fable-5-2",
    "gpt-6-3-astra",
    "claude-sonnet-5-6",
    "gemini-4-neon",
    "gemini-4-carbon",
    "gemini-helium",
    "gpt-6-2-sol",
    "gpt-6-1-terra",
    "muse-wonder-full",
    "kimi-k3-1-pro",
    "minimax-m4",
    "muse-wonder",
    "qwen4-max",
    "deepseek-v4-1-flash",
    "glm-5-4",
    "muse-ember-1-1",
    "mistral-5-0-flash",
    "amazon-ergo",
    "claude-haiku-5-5",
    "grok-4-7",
    "tencent-hy4",
    "muse-glimmer-1-5",
    "inkling-2-small",
    "gpt-6-luna",
    "qwen4-35b-a3b",
    "solar-mini-4-5",
    "reflection-beam",
    "nemotron-3-5-super-vl",
    "k2-horizon-375b-a23b",
];
const CHOSEN: &str = "2026-12-22";
/// A model released after that day joins when it is at least this capable.
const STRONG: f64 = 30.;

impl Variant {
    /// It can be used nowhere from outside its maker, so the chart draws its
    /// bar checkered.
    #[must_use]
    pub fn closed(&self) -> bool {
        self.input.is_none() && !self.open && !self.deprecated
    }

    /// The name of the model alone, without its effort.
    #[must_use]
    pub fn model(&self) -> &str {
        self.name
            .rsplit_once(" (")
            .map_or(self.name.as_str(), |(model, _)| model)
    }

    /// The effort in the name, empty when it gives none.
    #[must_use]
    pub fn effort(&self) -> &str {
        let last = self.name.rsplit_once(" (");
        last.map_or("", |(_, effort)| effort.trim_end_matches(')'))
    }
}

impl Comparison {
    /// The IDs of the models the chart starts with. A newer release takes the
    /// place of the one before it, and a strong new model is added.
    #[must_use]
    pub fn featured(&self) -> Vec<String> {
        let mut best: BTreeMap<&str, &Variant> = BTreeMap::new();
        for v in self.variants.iter().take(2000).filter(|v| !v.deprecated) {
            let Some(score) = v.all.intelligence else {
                continue;
            };
            let held = best.entry(v.model()).or_insert(v);
            if held.all.intelligence.is_none_or(|old| score > old) {
                *held = v;
            }
        }
        let mut shown: BTreeMap<String, (Vec<u32>, String)> = BTreeMap::new();
        let mut add = |v: &Variant| {
            let (family, version) = line(&super::model_slug(v.model()));
            let old = shown.get(&family);
            if old.is_none_or(|(held, _)| *held < version) {
                shown.insert(family, (version, v.id.clone()));
            }
        };
        for v in best.values() {
            let fresh = v.released.as_str() > CHOSEN;
            let strong = v.all.intelligence.is_some_and(|n| n >= STRONG);
            if FIRST.contains(&v.id.as_str()) || fresh && strong {
                add(v);
            }
        }
        shown.into_values().map(|(_, id)| id).collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::{Comparison, Task, Variant};

    fn row(name: &str, id: &str, released: &str, score: f64) -> Variant {
        Variant {
            id: id.into(),
            name: name.into(),
            released: released.into(),
            all: Task {
                intelligence: Some(score),
                ..Task::default()
            },
            ..Variant::default()
        }
    }

    #[test]
    fn a_newer_release_takes_its_place_and_only_strong_new_models_join() {
        let list = Comparison {
            variants: vec![
                row(
                    "Claude Opus 5.6 (max)",
                    "claude-opus-5-6",
                    "2026-12-21",
                    64.,
                ),
                row(
                    "Claude Opus 5.6 (low)",
                    "claude-opus-5-6-low",
                    "2026-12-21",
                    58.,
                ),
                row("GPT-6 Luna (max)", "gpt-6-luna", "2026-09-22", 24.),
                row(
                    "Claude Opus 5.7 (max)",
                    "claude-opus-5-7",
                    "2027-01-20",
                    66.,
                ),
                row("Small One", "small-one", "2027-01-20", 9.),
                row("Step 6", "step-6", "2027-01-20", 50.),
                row("Step 5", "step-5", "2026-11-30", 36.),
            ],
            ..Comparison::default()
        };
        let mut ids = list.featured();
        ids.sort();
        assert_eq!(ids, ["claude-opus-5-7", "gpt-6-luna", "step-6"]);
    }

    #[test]
    fn a_model_without_a_price_or_weights_is_closed() {
        let mut v = row("Muse Wonder Full (max)", "muse-wonder-full", "", 46.);
        assert!(v.closed());
        assert_eq!((v.model(), v.effort()), ("Muse Wonder Full", "max"));
        v.open = true;
        assert!(!v.closed());
    }
}
