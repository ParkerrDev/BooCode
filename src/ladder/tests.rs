use super::*;

const NOW: i64 = 1_800_000_000;

fn limit(label: &str, left: f64) -> Window {
    Window {
        label: label.into(),
        left,
        resets_at: NOW.checked_add(302_400),
        minutes: Some(10_080),
    }
}

/// An account, a model at an effort, its index, dollars and seconds a task.
fn rung(names: (&str, &str, &str), numbers: (f64, f64, f64), billing: Billing) -> Rung {
    let (account, model, effort) = names;
    let (intelligence, cost, time) = numbers;
    Rung {
        preset: Preset {
            provider: account.into(),
            model: model.into(),
            effort: (!effort.is_empty()).then(|| effort.into()),
        },
        pool: account.trim_end_matches(char::is_numeric).into(),
        standing: Some(Standing {
            intelligence,
            cost: Some(cost),
            time: Some(time),
            from: None,
        }),
        billing,
        windows: vec![],
    }
}

type Row = ((&'static str, &'static str, &'static str), (f64, f64, f64));

/// The measured numbers of 22 December 2026, rounded.
const TABLE: [Row; 13] = [
    (("Local", "local/qwen4-35b-a3b", ""), (23.9, 0.1, 90.)),
    (("Claude", "claude-opus-5-6", "low"), (58.7, 1.44, 249.)),
    (("Claude", "claude-opus-5-6", "medium"), (58.9, 1.62, 276.)),
    (("Claude", "claude-opus-5-6", "high"), (61.2, 2.2, 344.)),
    (("Claude", "claude-opus-5-6", "xhigh"), (62., 3.48, 525.)),
    (("Claude", "claude-opus-5-6", "max"), (64.8, 11.6, 1564.)),
    (("Claude", "claude-fable-5-2", "max"), (61.6, 32.6, 3077.)),
    (("Codex", "gpt-6-3-astra", "low"), (38.6, 0.41, 74.)),
    (("Codex", "gpt-6-3-astra", "medium"), (53.7, 1.2, 179.)),
    (("Codex", "gpt-6-2-sol", "low"), (35.9, 0.22, 126.)),
    (("Codex", "gpt-6-2-sol", "medium"), (47.9, 0.47, 245.)),
    (("Codex", "gpt-6-2-sol", "high"), (51.1, 0.65, 349.)),
    (("Codex", "gpt-6-2-sol", "max"), (53.8, 1.14, 678.)),
];

fn table() -> Vec<Rung> {
    let billed = |name| {
        if name == "Local" {
            Billing::Local
        } else {
            Billing::Included
        }
    };
    TABLE
        .into_iter()
        .map(|(names, numbers)| rung(names, numbers, billed(names.0)))
        .collect()
}

fn stops(rungs: Vec<Rung>, strategy: Strategy) -> Vec<String> {
    let name = |p: Pick| {
        let effort = p.preset.effort.unwrap_or_default();
        format!("{} {effort}", p.preset.model)
    };
    ladder(rungs, strategy, NOW).into_iter().map(name).collect()
}

#[test]
fn every_stop_is_smarter_than_the_last_and_the_strongest_ends_the_slider() {
    for strategy in Strategy::ALL {
        let picks = ladder(table(), strategy, NOW);
        assert!((2..=STOPS).contains(&picks.len()), "{strategy:?}");
        let scores: Vec<f64> = picks.iter().map(|p| p.standing.intelligence).collect();
        assert!(scores.is_sorted(), "{strategy:?}: {scores:?}");
        // The dear Fable effort is beaten by a cheaper one, and a model on
        // the user's machine is never used next to hosted ones.
        for p in &picks {
            assert!(!p.preset.model.contains("fable"), "{strategy:?}");
            assert!(!p.preset.model.starts_with("local/"), "{strategy:?}");
        }
    }
    let balanced = stops(table(), Strategy::Balanced);
    assert_eq!(
        balanced.last().map(String::as_str),
        Some("claude-opus-5-6 max")
    );
    assert_eq!(
        balanced.first().map(String::as_str),
        Some("gpt-6-2-sol low")
    );
}

#[test]
fn each_mode_favors_what_it_says() {
    let smart = stops(table(), Strategy::Smartest);
    assert!(
        smart.iter().all(|s| s.starts_with("claude-opus")),
        "{smart:?}"
    );
    let saver = stops(table(), Strategy::Saver);
    assert_eq!(
        saver.last().map(String::as_str),
        Some("claude-opus-5-6 high")
    );
    let fast = stops(table(), Strategy::Fastest);
    assert_eq!(fast.first().map(String::as_str), Some("gpt-6-3-astra low"));
}

#[test]
fn a_limit_named_after_a_model_holds_back_that_model_only() {
    let fable = limit("Weekly Fable", 0.);
    assert!(fable.covers("claude-fable-5-2"));
    assert!(!fable.covers("claude-opus-5-6"));
    for label in ["Weekly", "5h", "Session", "Weekly (all models)", "monthly"] {
        assert!(limit(label, 50.).covers("claude-opus-5-6"), "{label}");
    }
}

#[test]
fn a_spent_account_gives_way_and_the_roomiest_of_a_pool_runs_the_stop() {
    let mut rungs = table();
    for r in rungs.iter_mut().filter(|r| r.preset.provider == "Claude") {
        r.windows = vec![limit("Weekly", 0.), limit("5h", 90.)];
    }
    let left = stops(rungs.clone(), Strategy::Balanced);
    assert!(left.iter().all(|s| s.starts_with("gpt")), "{left:?}");
    let more: Vec<Rung> = rungs
        .iter()
        .filter(|r| r.preset.provider == "Claude")
        .cloned()
        .map(|mut r| {
            r.preset.provider = "Claude2".into();
            r.windows = vec![limit("Weekly", 80.)];
            r
        })
        .collect();
    rungs.extend(more);
    let picks = ladder(rungs, Strategy::Balanced, NOW);
    let top = picks
        .last()
        .map(|p| (p.preset.provider.as_str(), p.left.clone()));
    assert_eq!(top, Some(("Claude2", Some(("Weekly".into(), 80.)))));
}

#[test]
fn local_and_unmeasured_models_only_fill_an_empty_slider() {
    let mut rungs = table();
    rungs.retain(|r| r.billing == Billing::Local || r.preset.effort.as_deref() == Some("max"));
    rungs.retain(|r| r.billing == Billing::Local || r.preset.model.contains("sol"));
    assert_eq!(
        stops(rungs.clone(), Strategy::Balanced),
        ["local/qwen4-35b-a3b ", "gpt-6-2-sol max"]
    );
    for r in &mut rungs {
        r.standing = None;
    }
    assert_eq!(ladder(rungs, Strategy::Balanced, NOW), []);
    assert_eq!(billing("opencode", "local/qwen4-35b-a3b"), Billing::Local);
    assert_eq!(
        billing("opencode", "opencode/hy4-flash-free"),
        Billing::Free
    );
    assert_eq!(billing("claude", "claude-opus-5-6"), Billing::Included);
    assert_eq!(billing("opencode", "openrouter/x"), Billing::Metered);
}
