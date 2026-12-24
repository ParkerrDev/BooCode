//! What must hold still, and what must answer at once.
use crate::{
    Action, Panel, Studio,
    check::click,
    picker::Choice,
    tests::{pump_until, workspace},
};
use anyhow::{Context, Result};
use omarchycode::UsageAccount;
use rune::{Key, KeyEvent, Mods, Runtime};

/// Presses Ctrl and a letter as the window's key handler receives it.
fn press(rt: &mut Runtime<Studio>, key: char) {
    let event = KeyEvent {
        key: Key::Command(key),
        mods: Mods::CMD,
    };
    rt.update(|s, tx| {
        assert!(s.key(&event, tx));
    });
    rt.frame(0.);
}

#[test]
fn a_popup_stays_put_while_its_button_moves() -> Result<()> {
    for zoom in [100, 125] {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        rt.update(|s, tx| {
            s.options.now.zoom = zoom;
            tx.settle();
        });
        rt.frame(0.);
        click(&mut rt, "pane-1/actions")?;
        rt.update(|_, tx| tx.settle());
        rt.frame(0.);
        let button = rt.find("pane-1/actions").context("button")?;
        let popup = rt.find("quick-panel").context("popup")?;
        rt.update(|s, tx| {
            s.active.draft = rune::TextEdit::new("one\ntwo\nthree\nfour\nfive\nsix");
            s.sidebar = false;
            tx.settle();
        });
        rt.frame(0.);
        rt.frame(0.);
        assert_ne!(rt.find("pane-1/actions"), Some(button), "zoom {zoom}");
        let now = rt.find("quick-panel").context("popup")?;
        assert!(
            (now.0 - popup.0).abs() < 1. && (now.1 - popup.1).abs() < 1.,
            "zoom {zoom}: {popup:?} moved to {now:?}"
        );
    }
    Ok(())
}

#[test]
fn a_theme_shows_at_once_and_presses_made_while_it_saves_still_count() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    let mut light = rt.state.data.settings.clone();
    light.theme = "light".into();
    let dark = rt.state.data.colors.background;
    rt.update(|s, tx| {
        s.act(Action::Preferences(light.clone()), tx);
        assert!(s.pending.write);
        assert_ne!(s.data.colors.background, dark);
        s.act(Action::Show(Panel::Settings), tx);
        s.act(Action::Preset(crate::presets::Input::Undo), tx);
        assert_eq!(s.panel, None);
    });
    pump_until(&mut rt, |s| !s.pending.write)?;
    assert_eq!(rt.state.panel, Some(Panel::Settings));
    assert_eq!(rt.state.data.settings.theme, "light");
    Ok(())
}

fn account(name: &str, command: &str, enabled: bool) -> UsageAccount {
    UsageAccount {
        name: name.into(),
        command: command.into(),
        added: true,
        enabled,
        signed_in: true,
        plan: None,
        status: "Current".into(),
        windows: vec![],
        credits: None,
        credit_expires: None,
    }
}

#[test]
fn every_provider_can_add_an_account_and_a_switch_answers_at_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.update(|s, tx| {
        s.data.usage = vec![account("Work", "codex", true)];
        s.data.accounts = vec![
            account("Claude", "claude", true),
            account("Antigravity", "agy", true),
            account("OpenCode", "opencode", true),
        ];
        s.show(Panel::Settings, tx);
        s.act(Action::Section(crate::settings::Page::Usage), tx);
        tx.settle();
    });
    rt.frame(0.);
    for command in ["codex", "claude", "agy", "opencode"] {
        let key = format!("limits-add-{command}");
        assert!(rt.find(&key).is_some(), "{key}");
    }
    rt.update(|s, _| {
        s.switch_account("Work".into(), false);
        assert_eq!(s.accounts.limits.switching.get("Work"), Some(&false));
    });
    pump_until(&mut rt, |s| !s.pending.write)?;
    // The write failed for this made-up account, so the switch goes back.
    assert!(rt.state.accounts.limits.switching.is_empty());
    assert!(rt.state.note.is_some());
    Ok(())
}

#[test]
fn ctrl_k_finds_a_shortcut_and_runs_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    press(&mut rt, 'k');
    assert_eq!(rt.state.panel, Some(Panel::Help));
    rt.paste("ctrl shift f");
    rt.frame(0.);
    let found = rt.state.palette();
    assert_eq!(found.first().map(|e| e.title), Some("Search workspace"));
    press(&mut rt, 'k');
    assert_eq!(rt.state.panel, None);
    press(&mut rt, 'k');
    rt.paste("settings");
    rt.frame(0.);
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(0.);
    assert_eq!(rt.state.panel, Some(Panel::Settings));
    Ok(())
}

#[test]
fn older_models_wait_behind_a_fold_until_they_are_looked_for() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let model = |id: &str, legacy| Choice {
        provider: "Echo".into(),
        id: id.into(),
        name: id.into(),
        legacy,
        ..Choice::default()
    };
    rt.update(|s, tx| {
        s.selector.available.insert(
            "Echo".into(),
            vec![model("Opus 5.6", false), model("Opus 4.1", true)],
        );
        s.show(Panel::Picker, tx);
        s.act(
            Action::Pick(crate::picker::Input::Tab(Some("Echo".into()))),
            tx,
        );
        tx.settle();
    });
    rt.frame(0.);
    assert!(rt.find("pick-Echo-Opus 5.6").is_some());
    assert!(rt.find("pick-Echo-Opus 4.1").is_none());
    click(&mut rt, "picker-filter")?;
    rt.paste("4.1");
    rt.frame(0.);
    assert!(rt.find("pick-Echo-Opus 4.1").is_some());
    Ok(())
}
