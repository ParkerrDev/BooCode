//! Render captures of Settings' pages, the update button and the device list.
use super::{conversation, fixture};
use crate::{Panel, Studio, check::click, settings::Page, update::Stage};
use anyhow::Result;
use rune::Runtime;

type Window = Runtime<Studio>;

fn settle(rt: &mut Window) {
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    rt.frame(1.);
}

fn show(rt: &mut Window, page: Page) {
    rt.update(|s, tx| {
        s.show(Panel::Settings, tx);
        s.set_section(page);
        s.devices.sample();
        tx.settle();
    });
    settle(rt);
}

pub fn settings_samples(
    capture: &mut impl FnMut(&mut Window, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    let folder = tempfile::tempdir()?;
    fixture(&folder, "black")?;
    let mut rt = conversation(&folder, (1420., 900.))?;
    for (page, name) in [
        (Page::General, "settings-general"),
        (Page::Appearance, "settings-appearance"),
        (Page::Chat, "settings-chat"),
        (Page::Shortcuts, "settings-keybindings"),
        (Page::Workspace, "settings-projects"),
        (Page::Source, "settings-source"),
        (Page::Devices, "settings-environments"),
        (Page::Access, "settings-access"),
        (Page::Diagnostics, "settings-maintenance"),
    ] {
        show(&mut rt, page);
        capture(&mut rt, name, 1420, 900)?;
    }
    show(&mut rt, Page::Devices);
    click(&mut rt, "computer-open-0")?;
    click(&mut rt, "computer-add")?;
    settle(&mut rt);
    capture(&mut rt, "settings-environment-open", 1420, 900)?;
    show(&mut rt, Page::Appearance);
    rt.update(|_, tx| tx.scroll_key_to("interface-font", 60.));
    settle(&mut rt);
    capture(&mut rt, "settings-typography", 1420, 900)?;
    rt.update(|_, tx| tx.scroll_key_to("chat-width", 300.));
    click(&mut rt, "chat-width")?;
    settle(&mut rt);
    capture(&mut rt, "settings-select", 1420, 900)?;
    rt.update(|s, _| s.options.open = None);
    vault_samples(&mut rt, capture)?;
    update_samples(&mut rt, capture)?;
    themed(capture)
}

/// Passwords being brought in, the two-factor vault and its card.
fn vault_samples(
    rt: &mut Window,
    capture: &mut impl FnMut(&mut Window, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    show(rt, Page::Passwords);
    rt.update(|s, _| s.sample_import());
    settle(rt);
    capture(rt, "settings-import", 1420, 900)?;
    show(rt, Page::TwoFactor);
    rt.update(|s, _| s.sample_twofa(true));
    settle(rt);
    capture(rt, "settings-two-factor", 1420, 900)?;
    click(rt, "close-panel")?;
    rt.update(|s, _| s.sample_twofa(false));
    settle(rt);
    capture(rt, "two-factor-card", 1420, 900)?;
    rt.update(|s, _| s.sample_twofa(true));
    Ok(())
}

fn update_samples(
    rt: &mut Window,
    capture: &mut impl FnMut(&mut Window, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    rt.update(|s, _| s.update.sample(Stage::Downloading, 42));
    show(rt, Page::About);
    capture(rt, "settings-about", 1420, 900)?;
    click(rt, "close-panel")?;
    click(rt, "devices-status")?;
    rt.update(|s, _| s.devices.sample());
    settle(rt);
    capture(rt, "devices-menu", 1420, 900)?;
    rt.update(|s, _| s.devices.computers.menu = false);
    rt.update(|s, _| s.update.sample(Stage::Available, 0));
    settle(rt);
    capture(rt, "update-available", 1420, 900)?;
    rt.update(|s, tx| {
        s.update.sample(Stage::Downloaded, 100);
        s.show(Panel::Update, tx);
    });
    settle(rt);
    capture(rt, "update-restart", 1420, 900)?;
    click(rt, "cancel")
}

/// The lightest theme and a narrow window, where spacing shows first.
fn themed(capture: &mut impl FnMut(&mut Window, &str, u32, u32) -> Result<()>) -> Result<()> {
    let folder = tempfile::tempdir()?;
    fixture(&folder, "light")?;
    let mut rt = conversation(&folder, (680., 640.))?;
    show(&mut rt, Page::Devices);
    click(&mut rt, "computer-open-1")?;
    settle(&mut rt);
    capture(&mut rt, "compact-environments", 680, 640)?;
    show(&mut rt, Page::Appearance);
    capture(&mut rt, "compact-appearance", 680, 640)
}
