use anyhow::Result;
use omarchycode::{Settings, Store};
use std::fs;

#[test]
fn legacy_window_supplies_only_presentation_settings_and_only_once() -> Result<()> {
    let root = tempfile::tempdir()?;
    let store = Store::at(root.path())?;
    let window = root.path().join("desktop-1.json");
    fs::write(
        &window,
        r#"{"open":[{"draft":"sensitive"}],"display":{"inspector":true,"chat":{"plain":true},"wide":"Full"},"models":{"imported_t3":true,"favorites":[["Work","test-model"]]}}"#,
    )?;
    let snapshot = store.interface()?;
    assert!(snapshot.value.chat.plain);
    assert!(
        snapshot
            .value
            .models
            .favorites
            .contains(&("Work".into(), "test-model".into()))
    );
    let raw = serde_json::to_string(&snapshot)?;
    for excluded in ["sensitive", "inspector", "imported_t3", "draft"] {
        assert!(!raw.contains(excluded));
    }
    fs::write(&window, "{}")?;
    assert_eq!(Store::at(root.path())?.interface()?, snapshot);
    Ok(())
}

#[test]
fn a_stale_revision_or_unsafe_model_leaves_both_settings_groups_unchanged() -> Result<()> {
    let root = tempfile::tempdir()?;
    let store = Store::at(root.path())?;
    let mut stale = store.interface()?;
    let settings = Settings {
        theme: "black".into(),
        provider: None,
    };
    let mut current = stale.value.clone();
    current.compact = true;
    store.save_interface(stale.revision, &current)?;
    stale.value.chat.large = true;
    assert!(!store.apply_preferences(&Settings::default(), &settings, Some(&stale))?);
    assert!(store.save_interface(stale.revision, &stale.value).is_err());
    for id in [
        "--command",
        "/tmp/id",
        "a/../id",
        "https://host/key",
        "bad\u{1b}",
    ] {
        let mut input = store.interface()?;
        input
            .value
            .models
            .custom
            .insert(("Codex".into(), id.into()));
        assert!(
            store
                .apply_preferences(&Settings::default(), &settings, Some(&input))
                .is_err()
        );
    }
    assert_eq!(store.interface()?.value, current);
    assert_eq!(store.settings()?, Settings::default());
    Ok(())
}

#[test]
fn model_presets_keep_their_order_and_reject_unsafe_or_surplus_stops() -> Result<()> {
    use omarchycode::interface::{MAX_PRESETS, Preset};
    let root = tempfile::tempdir()?;
    let store = Store::at(root.path())?;
    let stop = |model: &str, effort: Option<&str>| Preset {
        provider: "Codex".into(),
        model: model.into(),
        effort: effort.map(str::to_owned),
    };
    let mut saved = store.interface()?;
    saved.value.models.presets = vec![stop("fast-model", Some("low")), stop("deep-model", None)];
    store.save_interface(saved.revision, &saved.value)?;
    let kept = store.interface()?;
    assert_eq!(kept.value.models.presets, saved.value.models.presets);
    let bad = [
        vec![stop("--command", Some("low"))],
        vec![stop("fast-model", Some("--flag"))],
        vec![stop("fast-model", Some(""))],
        vec![stop("fast-model", Some("low")); MAX_PRESETS + 1],
    ];
    for presets in bad {
        let mut input = store.interface()?;
        input.value.models.presets = presets;
        assert!(store.save_interface(input.revision, &input.value).is_err());
    }
    assert_eq!(store.interface()?.value, kept.value);
    Ok(())
}
