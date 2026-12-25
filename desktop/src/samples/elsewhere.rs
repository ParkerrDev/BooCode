//! New threads, threads on another computer, and usage that is spent.
use super::{click, conversation, dialogue, fixture, usage};
use crate::{Studio, settings::Page};
use anyhow::{Context, Result, ensure};
use rune::Runtime;

type Capture<'a> = &'a mut dyn FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>;

/// Theme, size, and what the names of its pictures end with.
const LOOKS: [(&str, (u32, u32), &str); 3] = [
    ("black", (1420, 900), ""),
    ("light", (1420, 900), "-light"),
    ("black", (680, 640), "-narrow"),
];

fn rest(rt: &mut Runtime<Studio>) {
    rt.update(|_, tx| tx.settle());
    for _ in 0..4 {
        rt.frame(0.05);
    }
}

fn change(rt: &mut Runtime<Studio>, act: impl FnOnce(&mut Studio, &mut rune::Tx)) {
    rt.update(act);
    rest(rt);
}

pub fn elsewhere_samples(capture: Capture<'_>) -> Result<()> {
    for (theme, (wide, tall), end) in LOOKS {
        let dir = tempfile::tempdir()?;
        let (_store, _ids) = fixture(&dir, theme)?;
        let size = (
            f32::from(u16::try_from(wide)?),
            f32::from(u16::try_from(tall)?),
        );
        let mut rt = conversation(&dir, size)?;
        change(&mut rt, |s, _| {
            s.devices.computers.sample();
            super::sample_models(s);
        });
        let mut shot =
            |rt: &mut Runtime<Studio>, name: &str| capture(rt, &format!("{name}{end}"), wide, tall);
        blank(&mut rt, &mut shot)?;
        guest(&mut rt, &mut shot)?;
        spent(&mut rt, &mut shot)?;
    }
    first_message(capture)?;
    access(capture)?;
    pairing(capture)
}

/// A named thread before and after its first message, alone and in panes.
fn first_message(capture: Capture<'_>) -> Result<()> {
    for (theme, (wide, tall), end) in LOOKS {
        let dir = tempfile::tempdir()?;
        let (_store, _ids) = fixture(&dir, theme)?;
        let size = (
            f32::from(u16::try_from(wide)?),
            f32::from(u16::try_from(tall)?),
        );
        let mut rt = conversation(&dir, size)?;
        let mut shot =
            |rt: &mut Runtime<Studio>, name: &str| capture(rt, &format!("{name}{end}"), wide, tall);
        let says = |rt: &mut Runtime<Studio>, messages: Vec<omarchycode::Message>| {
            change(rt, |s, _| {
                super::sample_models(s);
                let id = s.active.target.thread.unwrap_or_default();
                if let Some(page) = s.data.histories.get_mut(&id) {
                    page.messages = messages;
                }
            });
        };
        says(&mut rt, Vec::new());
        shot(&mut rt, "thread-unsent")?;
        change(&mut rt, |s, _| {
            s.active.draft = rune::TextEdit::new("Keep the cursor position too");
        });
        shot(&mut rt, "thread-draft")?;
        change(&mut rt, |s, tx| s.act(crate::Action::Split, tx));
        shot(&mut rt, "thread-panes")?;
        let beside = rt.state.active.number;
        change(&mut rt, |s, tx| {
            s.act(crate::Action::Close(beside), tx);
            s.active.draft = rune::TextEdit::default();
        });
        says(&mut rt, dialogue());
        shot(&mut rt, "thread-sent")?;
    }
    Ok(())
}

/// Pairing a computer, parting from it, and the row that sends to T3 Code.
fn pairing(capture: Capture<'_>) -> Result<()> {
    for (theme, (wide, tall), end) in LOOKS {
        let dir = tempfile::tempdir()?;
        let (_store, _ids) = fixture(&dir, theme)?;
        let size = (
            f32::from(u16::try_from(wide)?),
            f32::from(u16::try_from(tall)?),
        );
        let mut rt = conversation(&dir, size)?;
        let mut shot =
            |rt: &mut Runtime<Studio>, name: &str| capture(rt, &format!("{name}{end}"), wide, tall);
        change(&mut rt, |s, tx| {
            s.devices.computers.sample();
            s.sample_guest(dialogue(), tx);
            s.show(crate::Panel::Settings, tx);
            s.set_section(Page::Devices);
            s.devices.computers.adding = true;
        });
        rt.find("computer-door").context("no word about access")?;
        shot(&mut rt, "computer-add")?;
        change(&mut rt, |s, _| {
            s.devices.computers.adding = false;
            s.devices.computers.open = Some("desk".into());
            s.devices.computers.name = rune::TextEdit::new("Desk");
            s.devices.computers.removing = Some("desk".into());
        });
        change(&mut rt, |_, tx| {
            tx.scroll_to_bottom("settings-Environments");
        });
        rt.find("computer-forget-copies")
            .context("no choice about copies")?;
        shot(&mut rt, "computer-remove")?;
        for (name, linked) in [("t3-link", false), ("t3-linked", true)] {
            change(&mut rt, |s, _| {
                s.set_section(Page::About);
                s.sample_t3(linked);
            });
            shot(&mut rt, name)?;
        }
    }
    Ok(())
}

/// A new thread, and the menu that says where it runs.
fn blank(
    rt: &mut Runtime<Studio>,
    shot: &mut impl FnMut(&mut Runtime<Studio>, &str) -> Result<()>,
) -> Result<()> {
    change(rt, |s, tx| s.select(crate::Target::blank(1), tx));
    ensure!(
        rt.find("pane-1/device").is_some(),
        "no computer under the prompt"
    );
    ensure!(
        rt.find("pane-1/access").is_some(),
        "no access under the prompt"
    );
    shot(rt, "new-thread")?;
    change(rt, |s, _| s.sample_places());
    ensure!(rt.find("place-project-3").is_some(), "no projects there");
    shot(rt, "new-place")?;
    change(rt, |s, _| s.devices.computers.menu = false);
    Ok(())
}

/// A thread of the desk: its models, a blank one, and the desk asleep.
fn guest(
    rt: &mut Runtime<Studio>,
    shot: &mut impl FnMut(&mut Runtime<Studio>, &str) -> Result<()>,
) -> Result<()> {
    change(rt, |s, tx| s.sample_guest(Vec::new(), tx));
    shot(rt, "away-new")?;
    change(rt, |s, tx| s.sample_guest(dialogue(), tx));
    shot(rt, "away-thread")?;
    click(rt, "pane-1/device")?;
    shot(rt, "away-device")?;
    change(rt, |s, _| {
        s.close_menus();
        s.sample_guest_models();
    });
    ensure!(rt.find("guest-model-0").is_some(), "no models there");
    shot(rt, "away-models")?;
    change(rt, |s, tx| {
        s.close_menus();
        s.sample_doubt();
        tx.scroll_to_bottom("pane-1/history");
    });
    shot(rt, "away-doubt")?;
    change(rt, |s, _| {
        s.active.queue = crate::outbox::Queue::default();
        s.sample_guest_models();
        s.sample_silence();
    });
    shot(rt, "away-offline")?;
    change(rt, |s, tx| s.bar_input(crate::top::Input::Details, tx));
    shot(rt, "away-details")?;
    change(rt, |s, tx| {
        s.act(crate::Action::Split, tx);
    });
    shot(rt, "away-panes")?;
    change(rt, |s, _| s.sample_places());
    shot(rt, "away-panes-place")?;
    let beside = rt.state.active.number;
    change(rt, |s, tx| s.act(crate::Action::Close(beside), tx));
    Ok(())
}

/// One account with nothing left, and Claude with a reset in the bank.
fn spent(
    rt: &mut Runtime<Studio>,
    shot: &mut impl FnMut(&mut Runtime<Studio>, &str) -> Result<()>,
) -> Result<()> {
    change(rt, |s, tx| {
        s.close_menus();
        s.select(crate::Target::blank(1), tx);
        usage::sample_spent(s);
        if s.finding.narrow.get() {
            s.show(crate::Panel::Navigation, tx);
        }
    });
    shot(rt, "usage-spent-sidebar")?;
    click(rt, "providers")?;
    rest(rt);
    shot(rt, "usage-spent")?;
    change(rt, |_, tx| tx.scroll_to_bottom("usage-list"));
    shot(rt, "usage-spent-claude")?;
    change(rt, |s, tx| {
        s.close_menus();
        s.open_limits(tx);
    });
    shot(rt, "usage-spent-page")
}

/// What a paired computer may do here.
fn access(capture: Capture<'_>) -> Result<()> {
    for (theme, (wide, tall), end) in LOOKS {
        let dir = tempfile::tempdir()?;
        let (_store, _ids) = fixture(&dir, theme)?;
        let size = (
            f32::from(u16::try_from(wide)?),
            f32::from(u16::try_from(tall)?),
        );
        let mut rt = conversation(&dir, size)?;
        change(&mut rt, |s, tx| {
            s.show(crate::Panel::Settings, tx);
            s.set_section(Page::Access);
            s.devices.sample();
        });
        change(&mut rt, |_, tx| {
            tx.scroll_to_bottom("settings-Sharing & access");
        });
        rt.find("access-sync-3")
            .context("no choice for a computer")?;
        capture(&mut rt, &format!("access-computer{end}"), wide, tall)?;
    }
    Ok(())
}
