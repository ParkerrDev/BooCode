use super::scores::Update;
use crate::{
    Store,
    check::{click, open},
    picker::Choice,
    tests::pump_until,
};
use anyhow::{Context, Result};
use omarchycode::{Comparison, Variant};

fn board() -> Comparison {
    let variants = [
        ("GPT-6.3 Astra (High)", "53"),
        ("Claude Fable 5.2 (High, Default Fallback)", "51"),
        ("Claude Fable 5.2 (Low, Default Fallback)", "42"),
    ]
    .into_iter()
    .enumerate()
    .map(|(id, (name, value))| Variant {
        id: Some(format!("row-{id}")),
        name: name.into(),
        tasks: [Some(0.35), None],
        url: "https://example.invalid".into(),
        measurements: [value, "n/a", "n/a", "n/a", "n/a", "n/a"].map(String::from),
        link: None,
    })
    .collect();
    Comparison {
        source: "https://example.invalid".into(),
        retrieved: "2026-12-12".into(),
        version: "1".into(),
        variants,
        warning: None,
    }
}

fn fixture(studio: &mut crate::Studio) {
    for account in &mut studio.data.overview.providers {
        account.peak = Some(50.);
        account.usage_status = "Current".into();
    }
    for (provider, id) in [("Claude", "claude-fable-5-2"), ("Codex", "gpt-6.3-astra")] {
        let choice = Choice {
            provider: provider.into(),
            id: id.into(),
            levels: vec!["low".into(), "high".into()],
            ..Choice::default()
        };
        studio
            .selector
            .available
            .insert(provider.into(), vec![choice]);
    }
    studio.accept_scores(Update::Board(Ok(board())));
}

#[test]
fn unknown_efforts_and_duplicate_variants_stay_unscored() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1120., 760.))?;
    let s = &mut rt.state;
    fixture(s);
    let scores = &s.selector.scores;
    assert_eq!(
        scores.label("gpt-6.3-astra", "high").as_deref(),
        Some("53.0")
    );
    assert!(scores.label("gpt-6.3-astra", "xhigh").is_none());
    assert!(scores.label("gpt-6.3-astra", "low").is_none());
    assert_eq!(
        scores.label("claude-fable-5-2", "low").as_deref(),
        Some("42.0")
    );
    assert!(scores.label("claude-fable-52", "low").is_none());
    let mut duplicate = board();
    duplicate.variants.extend(board().variants);
    s.accept_scores(Update::Board(Ok(duplicate)));
    assert!(s.selector.scores.get("gpt-6.3-astra", "high").is_none());
    Ok(())
}

#[test]
fn presets_use_best_available_effort_and_keep_drag_targets_stable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1120., 760.))?;
    let s = &mut rt.state;
    fixture(s);
    let stops = s.measured_presets();
    assert_eq!(stops.len(), 2);
    assert_eq!(stops.first().context("low")?.provider, "Claude");
    assert_eq!(stops.last().context("high")?.provider, "Codex");
    s.panel = Some(crate::Panel::Presets);
    s.open_presets();
    let account = s
        .data
        .overview
        .providers
        .iter_mut()
        .find(|p| p.name == "Codex")
        .context("Codex")?;
    account.peak = Some(100.);
    assert!(s.measured_presets().iter().all(|p| p.provider == "Claude"));
    assert_eq!(stops, s.presets());
    Ok(())
}

#[test]
fn comparing_never_sends_and_apply_commits_the_exact_effort() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let mut rt = open(&dir, (1120., 760.))?;
    let choices = store.model_choices("Codex", board())?;
    rt.update(|s, _| {
        s.setup(std::sync::Arc::new(|| {}));
        fixture(s);
    });
    rt.paste("Still writing");
    rt.frame(0.);
    click(&mut rt, "models")?;
    rt.update(move |s, tx| {
        s.models = Some(choices);
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "variant-1")?;
    click(&mut rt, "compare-model")?;
    click(&mut rt, "variant-0")?;
    assert_eq!(rt.state.name.text, "gpt-6.3-astra");
    assert_eq!(
        rt.state.selector.reference.as_ref().context("pin")?.name,
        "Claude Fable 5.2 (High, Default Fallback)"
    );
    assert!(store.snapshot()?.threads.is_empty());
    click(&mut rt, "set-model")?;
    pump_until(&mut rt, |s| s.active.target.thread.is_some())?;
    let id = rt.state.active.target.thread.context("thread")?;
    assert_eq!(store.thread_by_id(id)?.effort.as_deref(), Some("high"));
    assert_eq!(rt.state.active.draft.text, "Still writing");
    assert!(store.messages(id)?.is_empty());
    Ok(())
}

#[test]
fn unmeasured_defaults_skip_exhausted_and_disconnected_accounts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1120., 760.))?;
    let s = &mut rt.state;
    fixture(s);
    s.accept_scores(Update::Board(Err("Offline".into())));
    s.active.provider = "Codex".into();
    let codex = s
        .data
        .overview
        .providers
        .iter_mut()
        .find(|p| p.name == "Codex")
        .context("Codex")?;
    codex.peak = Some(100.);
    let fallback = s.presets();
    assert_eq!(
        fallback.first().context("available provider")?.provider,
        "Claude"
    );
    assert!(fallback.iter().all(|p| p.provider == "Claude"));
    s.accounts
        .known
        .insert("Claude".into(), Ok(omarchycode::AccountStatus::SignedOut));
    assert_eq!(s.presets(), []);
    s.prefs.presets = fallback.clone();
    assert_eq!(s.presets(), fallback);
    Ok(())
}

#[test]
fn open_slider_accepts_late_scores_until_the_user_grabs_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1120., 760.))?;
    let s = &mut rt.state;
    fixture(s);
    s.active.provider = "Codex".into();
    s.accept_scores(Update::Board(Err("No measurements yet".into())));
    s.panel = Some(crate::Panel::Presets);
    s.open_presets();
    let original = s.presets();
    s.accept_scores(Update::Board(Ok(board())));
    assert_ne!(original, s.measured_presets());
    assert_eq!(s.presets(), s.measured_presets());
    Ok(())
}

#[test]
fn a_frozen_stop_cannot_switch_to_a_newly_exhausted_account() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1120., 760.))?;
    rt.update(|s, tx| {
        fixture(s);
        s.active.provider = "Claude".into();
        s.show(crate::Panel::Presets, tx);
        tx.settle();
    });
    rt.frame(0.);
    let (x, y) = rt.find("preset-track").context("slider")?;
    let left = rt.state.presets();
    let high = left.last().context("high")?;
    assert_eq!(high.provider, "Codex");
    rt.pointer_down(x + 111., y);
    rt.frame(0.);
    let account = rt
        .state
        .data
        .overview
        .providers
        .iter_mut()
        .find(|a| a.name == "Codex")
        .context("account")?;
    account.peak = Some(100.);
    assert_eq!(rt.state.presets(), left);
    rt.pointer_up(x + 111., y);
    rt.frame(0.);
    assert!(rt.state.presets.thumb.is_none());
    assert!(
        rt.state
            .note
            .as_deref()
            .is_some_and(|note| note.contains("Codex"))
    );
    assert!(!rt.state.pending.write);
    assert_eq!(rt.state.active.provider, "Claude");
    Ok(())
}

#[test]
fn dragging_follows_the_pointer_and_escape_leaves_the_unsent_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1120., 760.))?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Keep this draft");
    rt.frame(0.);
    assert_eq!(rt.state.active.draft.text, "Keep this draft");
    rt.update(|s, tx| {
        fixture(s);
        s.active.provider = "Claude".into();
        s.show(crate::Panel::Presets, tx);
        tx.settle();
    });
    rt.frame(0.);
    let (x, y) = rt.find("preset-track").context("slider")?;
    rt.pointer_down(x - 110., y);
    rt.pointer_move(x + 36., y);
    rt.frame(0.);
    let (thumb, _) = rt.find("preset-thumb").context("moving thumb")?;
    assert!(
        (thumb - x - 36.).abs() < 2.,
        "{thumb} versus track center {x}"
    );
    let preview = rt.state.preview_stop(&rt.state.active).context("preview")?;
    assert_eq!(preview.provider, "Codex");
    assert_eq!(rt.state.active.provider, "Claude");
    assert!(!rt.state.pending.write);
    rt.state.accept_scores(Update::Board(Err("Offline".into())));
    assert_eq!(rt.state.presets().len(), 2);
    rt.key(rune::KeyEvent {
        key: rune::Key::Escape,
        mods: rune::Mods::NONE,
    });
    rt.pointer_up(x + 36., y);
    rt.frame(0.);
    assert!(rt.state.preview_stop(&rt.state.active).is_none());
    assert!(rt.state.presets.thumb.is_none());
    assert_eq!(rt.state.active.provider, "Claude");
    assert_eq!(rt.state.active.draft.text, "Keep this draft");
    assert!(!rt.state.pending.write);
    Ok(())
}

fn neon(connection: &str, levels: &[&str]) -> Choice {
    Choice {
        provider: "OpenCode".into(),
        id: format!("{connection}/neon"),
        name: "Neon".into(),
        variants: levels.iter().map(|s| (*s).to_owned()).collect(),
        ..Choice::default()
    }
}

#[test]
fn native_preset_options_follow_the_connection() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1120., 760.))?;
    rt.update(|s, tx| {
        s.selector.available.insert(
            "OpenCode".into(),
            vec![
                neon("test", &["low", "high"]),
                neon("lab", &["fast-mode", "Deep"]),
            ],
        );
        s.prefs.presets = ["lab/neon", "test/neon#high"]
            .map(|id| crate::presets::Preset {
                provider: "OpenCode".into(),
                model: id.into(),
                effort: None,
            })
            .to_vec();
        s.show(crate::Panel::Presets, tx);
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "presets-edit")?;
    click(&mut rt, "preset-0-effort")?;
    assert!(rt.find("preset-level-value-high").is_none());
    click(&mut rt, "preset-level-value-fast-mode")?;
    let stop = rt.state.prefs.presets.first().context("stop")?;
    assert_eq!(stop.model, "lab/neon#fast-mode");
    assert_eq!(rt.state.preset_levels(stop), ["fast-mode", "Deep"]);
    assert!(stop.effort.is_none());
    Ok(())
}

#[test]
fn native_picker_keeps_identity_across_refresh_and_rejects_lost_options() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let mut rt = open(&dir, (1120., 760.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    pump_until(&mut rt, |s| s.selector.available.contains_key("Claude"))?;
    let profile = store
        .configured()?
        .into_iter()
        .find(|p| p.name == "OpenCode")
        .context("profile")?;
    rt.update(|s, tx| {
        s.discovery_result(&profile, Ok(vec![neon("lab", &["careful", "fast"])]));
        s.active.provider = "OpenCode".into();
        s.show(crate::Panel::Picker, tx);
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "pick-OpenCode-lab/neon")?;
    click(&mut rt, "effort-2")?;
    rt.update(|s, _| s.discovery_result(&profile, Ok(vec![neon("lab", &["careful"])])));
    rt.frame(0.);
    click(&mut rt, "apply-pick")?;
    assert!(!rt.state.pending.write);
    assert!(rt.state.active.target.thread.is_none());
    assert!(
        rt.state
            .note
            .as_deref()
            .is_some_and(|n| n.contains("no longer available"))
    );
    click(&mut rt, "effort-1")?;
    rt.update(|s, _| s.discovery_result(&profile, Ok(vec![neon("lab", &["fast", "careful"])])));
    rt.frame(0.);
    click(&mut rt, "apply-pick")?;
    pump_until(&mut rt, |s| {
        !s.pending.write && s.active.target.thread.is_some()
    })?;
    let id = rt.state.active.target.thread.context("new thread")?;
    let row = store.thread_by_id(id)?;
    assert_eq!(row.model.as_deref(), Some("lab/neon#careful"));
    assert!(row.effort.is_none());
    assert!(store.messages(id)?.is_empty());
    Ok(())
}
