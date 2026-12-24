//! Settings changed by hand, and what each one does afterwards.
use super::*;
use crate::{
    check::click,
    tests::{pump_until, workspace},
};
use anyhow::{Context, Result};
use omarchycode::notices::Kind;
use rune::{Key, KeyEvent, Mods, Runtime};

fn desk(dir: &tempfile::TempDir) -> Result<Runtime<Studio>> {
    let mut rt = workspace(dir, 1)?;
    rt.update(|s, _| {
        s.setup(std::sync::Arc::new(|| {}));
        s.load_options();
    });
    click(&mut rt, "settings")?;
    Ok(rt)
}

fn press(rt: &mut Runtime<Studio>, key: Key, cmd: bool, shift: bool) {
    rt.key(KeyEvent {
        key,
        mods: Mods {
            cmd,
            shift,
            ..Mods::NONE
        },
    });
    rt.frame(0.);
}

/// A key no element took, which the window hands to the app.
fn shortcut(rt: &mut Runtime<Studio>, key: Key, cmd: bool, shift: bool) -> bool {
    let event = KeyEvent {
        key,
        mods: Mods {
            cmd,
            shift,
            ..Mods::NONE
        },
    };
    let mut took = false;
    rt.update(|s, tx| took = s.key(&event, tx));
    rt.frame(0.);
    took
}

/// What `preferences.json` says now.
fn saved(dir: &tempfile::TempDir, name: &str) -> Result<serde_json::Value> {
    let raw = std::fs::read(dir.path().join("preferences.json"))?;
    let all: serde_json::Value = serde_json::from_slice(&raw)?;
    all.get(name).cloned().context("not saved")
}

#[test]
fn every_page_opens_and_search_leads_to_its_page() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = desk(&dir)?;
    for (_, pages) in Page::GROUPS {
        for page in pages {
            click(&mut rt, &format!("category-{page:?}").to_lowercase())?;
            assert_eq!(rt.state.section, *page);
        }
    }
    click(&mut rt, "settings-filter")?;
    rt.paste("whitespace");
    rt.frame(0.);
    click(&mut rt, "found-0")?;
    assert_eq!(rt.state.section, Page::Workspace);
    assert_eq!(rt.state.settings_filter.text, "");
    Ok(())
}

#[test]
fn a_switch_a_select_and_a_slider_save_apply_and_reset() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = desk(&dir)?;
    click(&mut rt, "category-appearance")?;
    let line = rt.state.data.colors.line;
    let (x, y) = rt.find("contrast").context("no slider")?;
    rt.pointer_down(x + 90., y);
    rt.pointer_up(x + 90., y);
    rt.frame(0.);
    assert!(rt.state.options.now.contrast > 150);
    assert_ne!(rt.state.data.colors.line, line);
    assert_eq!(saved(&dir, "contrast")?, rt.state.options.now.contrast);
    click(&mut rt, "reset-contrast")?;
    assert_eq!(rt.state.data.colors.line, line);

    click(&mut rt, "effort-display")?;
    assert!(rt.find("setting-menu").is_some());
    press(&mut rt, Key::Escape, false, false);
    assert!(rt.find("setting-menu").is_none());
    assert_eq!(rt.state.panel, Some(crate::Panel::Settings));

    click(&mut rt, "category-general")?;
    assert!(rt.find("notify-needed").is_none());
    click(&mut rt, "notify")?;
    assert!(rt.find("notify-needed").is_some());
    assert_eq!(saved(&dir, "notify")?, true);
    let mut again = Options::default();
    again.load(dir.path(), prefs::Prefs::default())?;
    assert!(again.now.notify);
    Ok(())
}

#[test]
fn notifications_wait_for_an_unfocused_window_and_respect_the_filter() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = desk(&dir)?;
    let thread = rt.state.active.target.thread.context("no thread")?;
    let mut said = |needed: bool, notify: bool, away: bool| {
        rt.update(|s, _| {
            s.options.now.notify = notify;
            s.options.now.notify_needed = needed;
            s.effects.away = away;
            s.effects.sent.clear();
            s.announce(Kind::Finished, thread);
            s.announce(Kind::Approval, thread);
        });
        let kinds: Vec<_> = rt.state.effects.sent.iter().map(|(n, _)| *n).collect();
        kinds
    };
    assert_eq!(said(false, false, true), []);
    assert_eq!(said(false, true, false), []);
    assert_eq!(said(false, true, true), [Kind::Finished, Kind::Approval]);
    assert_eq!(said(true, true, true), [Kind::Approval]);
    Ok(())
}

#[test]
fn a_recorded_shortcut_works_at_once_and_after_a_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = desk(&dir)?;
    click(&mut rt, "category-shortcuts")?;
    click(&mut rt, "key-new")?;
    assert!(shortcut(&mut rt, Key::Command('j'), true, true));
    assert_eq!(rt.state.keys.recording, None);
    assert_eq!(rt.state.keys.command_for("mod+shift+j"), Some("new"));
    assert_eq!(rt.state.keys.command_for("mod+n"), None);
    let mut again = crate::keys::Bindings::default();
    again.load(dir.path())?;
    assert_eq!(again.command_for("mod+shift+j"), Some("new"));
    click(&mut rt, "reset-new")?;
    assert_eq!(rt.state.keys.command_for("mod+n"), Some("new"));
    // Esc while recording cancels the recording, not the page.
    click(&mut rt, "key-new")?;
    assert!(shortcut(&mut rt, Key::Escape, false, false));
    assert_eq!(rt.state.keys.recording, None);
    assert_eq!(rt.state.panel, Some(crate::Panel::Settings));
    Ok(())
}

#[test]
fn enter_sends_or_breaks_the_line_as_chosen() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = desk(&dir)?;
    click(&mut rt, "close-panel")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.update(|s, _| s.options.now.send_multiline = true);
    rt.paste("one\ntwo");
    press(&mut rt, Key::Enter, false, false);
    assert_eq!(rt.state.active.draft.text, "one\ntwo\n");
    rt.update(|s, _| s.options.now.send_multiline = false);
    press(&mut rt, Key::Enter, false, false);
    pump_until(&mut rt, |s| s.active.draft.text.is_empty())?;
    Ok(())
}

#[test]
fn phone_addresses_are_checked_before_they_are_saved() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = desk(&dir)?;
    click(&mut rt, "category-access")?;
    pump_until(&mut rt, |s| s.devices.ready())?;
    click(&mut rt, "access-address")?;
    rt.paste("ftp://desk");
    click(&mut rt, "access-save")?;
    assert_eq!(rt.state.options.now.address, None);
    rt.update(|s, _| s.devices.address_text("https://desk.local"));
    click(&mut rt, "access-save")?;
    assert_eq!(
        rt.state.options.now.address.as_deref(),
        Some("https://desk.local")
    );
    assert_eq!(saved(&dir, "address")?, "https://desk.local");
    Ok(())
}
