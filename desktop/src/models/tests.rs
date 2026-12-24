use super::scores::Update;
use crate::{
    Store,
    check::{click, open},
    picker::Choice,
    tests::pump_until,
};
use anyhow::{Context, Result};
use omarchycode::{Comparison, Task, Variant};

fn board() -> Comparison {
    let variants = [
        ("GPT-6.3 Astra (High)", 53., 2.4),
        ("Claude Fable 5.2 (High, Default Fallback)", 51., 1.1),
        ("Claude Fable 5.2 (Low, Default Fallback)", 42., 0.2),
    ]
    .into_iter()
    .enumerate()
    .map(|(id, (name, score, cost))| Variant {
        id: format!("row-{id}"),
        name: name.into(),
        maker: "Anthropic".into(),
        all: Task {
            intelligence: Some(score),
            cost: Some(cost),
            ..Task::default()
        },
        ..Variant::default()
    })
    .collect();
    Comparison {
        source: "https://example.invalid".into(),
        retrieved: "2026-12-12".into(),
        variants,
        ..Comparison::default()
    }
}

fn fixture(studio: &mut crate::Studio) {
    // Limits of their own say nothing here: every account has half left.
    studio.data.usage.clear();
    for account in &mut studio.data.overview.providers {
        account.limits.clear();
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

/// Uses up everything the account has.
fn spend(account: &mut omarchycode::Provider) {
    account.limits = vec![omarchycode::ProviderLimit {
        label: "Weekly".into(),
        used: Some(100.),
        credit: false,
        resets_at: None,
    }];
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
    let stops = s.suggested_presets();
    assert_eq!(stops.len(), 3);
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
    spend(account);
    assert!(s.suggested_presets().iter().all(|p| p.provider == "Claude"));
    assert_eq!(stops, s.presets());
    Ok(())
}

#[test]
fn a_bar_opens_its_card_and_runs_that_exact_effort_in_the_thread() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, _| {
        s.setup(std::sync::Arc::new(|| {}));
        fixture(s);
    });
    rt.paste("Still writing");
    rt.frame(0.);
    click(&mut rt, "pane-1/model")?;
    rt.update(|s, _| s.prefs.chart = (0..3).map(|n| format!("row-{n}")).collect());
    click(&mut rt, "index-models")?;
    click(&mut rt, "index-load")?;
    rt.update(|s, tx| {
        s.selector.index.close();
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "bar-row-0")?;
    assert!(rt.find("index-card").is_some());
    assert!(
        store.snapshot()?.threads.is_empty(),
        "looking changes nothing"
    );
    click(&mut rt, "index-use")?;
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
    spend(codex);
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
    let mut saved = fallback.clone();
    saved.extend(fallback.iter().cloned().map(|mut p| {
        p.effort = Some("low".into());
        p
    }));
    s.prefs.presets = saved.clone();
    assert_eq!(s.presets(), saved);
    Ok(())
}

#[test]
fn one_saved_stop_still_opens_the_slider_with_the_automatic_order() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1120., 760.))?;
    let mut automatic = Vec::new();
    rt.update(|s, tx| {
        fixture(s);
        s.active.provider = "Claude".into();
        automatic = s.presets();
        s.prefs.presets = automatic.iter().take(1).cloned().collect();
        s.show(crate::Panel::Presets, tx);
        tx.settle();
    });
    rt.frame(0.);
    assert!(automatic.len() > 1);
    assert_eq!(rt.state.panel, Some(crate::Panel::Presets));
    assert!(rt.find("preset-track").is_some());
    assert_eq!(rt.state.presets(), automatic);
    Ok(())
}

#[test]
fn open_slider_accepts_late_scores_until_the_user_grabs_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1120., 760.))?;
    let s = &mut rt.state;
    fixture(s);
    s.active.provider = "Codex".into();
    s.selector.scores = crate::models::scores::Scores::default();
    s.accept_scores(Update::Board(Err("No measurements yet".into())));
    s.panel = Some(crate::Panel::Presets);
    s.open_presets();
    let original = s.presets();
    s.accept_scores(Update::Board(Ok(board())));
    assert_ne!(original, s.suggested_presets());
    assert_eq!(s.presets(), s.suggested_presets());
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
    spend(account);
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
    rt.pointer_move(x + 110., y);
    rt.frame(0.);
    let (thumb, _) = rt.find("preset-thumb").context("moving thumb")?;
    assert!(
        (thumb - x - 110.).abs() < 2.,
        "{thumb} versus track center {x}"
    );
    let stops = rt.state.presets();
    let preview = rt
        .state
        .presets
        .thumb
        .and_then(|i| stops.get(i))
        .context("preview")?;
    assert_eq!(preview.provider, "Codex");
    assert_eq!(rt.state.active.provider, "Claude");
    assert!(!rt.state.pending.write);
    rt.state.accept_scores(Update::Board(Err("Offline".into())));
    assert_eq!(rt.state.presets().len(), 3);
    rt.key(rune::KeyEvent {
        key: rune::Key::Escape,
        mods: rune::Mods::NONE,
    });
    rt.pointer_up(x + 110., y);
    rt.frame(0.);
    assert!(!rt.state.presets.dragging());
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

/// The preset editor with two stops of one model name on two connections.
fn neon_presets(dir: &tempfile::TempDir) -> Result<rune::Runtime<crate::Studio>> {
    let mut rt = open(dir, (1120., 760.))?;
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
    Ok(rt)
}

#[test]
fn native_preset_options_follow_the_connection() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = neon_presets(&dir)?;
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
fn models_are_searched_added_carried_and_undone_in_the_preset_editor() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = neon_presets(&dir)?;
    // Type, Enter, and again for the next effort of the same model.
    click(&mut rt, "preset-filter")?;
    rt.paste("test neon");
    rt.frame(0.);
    assert!(rt.find("preset-add-OpenCode-lab/neon").is_none());
    let enter = rune::KeyEvent {
        key: rune::Key::Enter,
        mods: rune::Mods::NONE,
    };
    rt.key(enter.clone());
    rt.key(enter);
    rt.frame(0.);
    let models: Vec<&str> = rt
        .state
        .prefs
        .presets
        .iter()
        .map(|p| p.model.as_str())
        .collect();
    assert_eq!(
        models,
        ["lab/neon", "test/neon#high", "test/neon", "test/neon#low"]
    );
    click(&mut rt, "presets-undo")?;
    assert_eq!(rt.state.prefs.presets.len(), 3);
    // A row is carried by its handle and lands where it is let go.
    let (x, y) = rt.find("preset-0-grip").context("grip")?;
    rt.pointer_down(x, y);
    rt.pointer_move(x, y + 74.);
    rt.frame(0.);
    rt.pointer_up(x, y + 74.);
    rt.frame(0.);
    let last = rt.state.prefs.presets.last().context("last")?;
    assert_eq!(last.model, "lab/neon");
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

#[test]
fn a_list_read_in_the_background_fails_without_a_message() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let profile = store
        .configured()?
        .into_iter()
        .find(|p| p.name == "OpenCode")
        .context("profile")?;
    let mut rt = open(&dir, (1120., 760.))?;
    rt.update(|s, _| s.discovery_result(&profile, Ok(Vec::new())));
    assert!(rt.state.note.is_none());
    assert!(rt.state.selector.failed.contains("OpenCode"));
    rt.update(|s, _| {
        s.selector.asked = true;
        s.discovery_result(&profile, Err("offline".into()));
    });
    let note = rt.state.note.clone().context("message")?;
    assert!(note.contains("OpenCode could not refresh models"));
    Ok(())
}
