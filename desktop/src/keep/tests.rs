use super::{Editing, page::ends};
use crate::{
    Action, Panel, Studio,
    check::{click, open},
    settings::Page,
};
use anyhow::{Context, Result};
use omarchycode::{
    Store,
    keep::{Asks, Exposure, Item, Saved, Waiting},
};
use rune::Runtime;

const VALUE: &str = "correct-horse-battery";

fn item(name: &str, label: &str) -> Item {
    Item {
        name: name.into(),
        label: label.into(),
        username: "mira".into(),
        asks_each_use: true,
        ..Item::default()
    }
}

pub(super) fn studio(dir: &tempfile::TempDir) -> Result<Runtime<Studio>> {
    Store::at(dir.path())?;
    let mut rt = open(dir, (1420., 900.))?;
    rt.update(|s, tx| {
        s.keep.ready = true;
        s.keep.checked = true;
        s.keep.saved = Some(Saved {
            items: vec![item("wifi", "Home Wi-Fi"), item("site", "")],
            exposures: ["a message", "Bash output"]
                .into_iter()
                .map(|place| Exposure {
                    at: "2026-12-23T10:00:00Z".into(),
                    name: "wifi".into(),
                    label: "Home Wi-Fi".into(),
                    place: place.into(),
                    reached: place != "a message",
                })
                .collect(),
        });
        tx.settle();
    });
    rt.frame(0.);
    Ok(rt)
}

fn asked(kind: Asks) -> Waiting {
    Waiting {
        id: "1f".into(),
        item: item("wifi", "Home Wi-Fi"),
        reason: "To join the network".into(),
        kind,
    }
}

#[test]
fn an_agent_is_answered_from_the_card() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = studio(&dir)?;
    assert!(rt.find("password-ask").is_none());
    rt.update(|s, _| s.keep.waiting = vec![asked(Asks::Value), asked(Asks::Use)]);
    rt.frame(0.);
    assert!(rt.find("password-ask").is_some());
    click(&mut rt, "password-give")?;
    assert_eq!(rt.state.keep.waiting.len(), 2);
    assert!(rt.state.note.take().is_some_and(|n| n.contains("Type")));
    click(&mut rt, "answer-life-24")?;
    click(&mut rt, "answer-trust")?;
    assert_eq!(rt.state.keep.answer.hours, 24);
    assert!(rt.state.keep.answer.trusted);
    click(&mut rt, "password-answer")?;
    rt.paste(VALUE);
    rt.frame(0.);
    assert!(!rt.state.keep.answer.value.is_empty());
    click(&mut rt, "password-give")?;
    assert!(rt.state.keep.answer.value.is_empty());
    let next = rt.state.keep.waiting.first().context("second")?;
    assert_eq!(next.kind, Asks::Use);
    rt.frame(0.);
    assert!(rt.find("password-answer").is_none());
    click(&mut rt, "password-refuse")?;
    assert_eq!(rt.state.keep.waiting.len(), 0);
    assert_eq!(rt.state.keep.handled.len(), 2);
    Ok(())
}

#[test]
fn passwords_are_listed_changed_and_deleted() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = studio(&dir)?;
    rt.update(|s, tx| {
        s.show(Panel::Settings, tx);
        s.set_section(Page::Passwords);
        tx.settle();
    });
    rt.frame(0.);
    for key in ["password-wifi", "password-site", "exposed-new-wifi"] {
        assert!(rt.find(key).is_some(), "{key}");
    }
    click(&mut rt, "password-edit-wifi")?;
    let form = &rt.state.keep.form;
    assert_eq!(form.editing, Editing::Saved("wifi".into()));
    assert_eq!((&*form.label.text, form.hours), ("Home Wi-Fi", Some(0)));
    click(&mut rt, "password-cancel")?;
    click(&mut rt, "password-new")?;
    click(&mut rt, "password-save")?;
    assert!(rt.state.note.take().is_some_and(|n| n.contains("name")));
    click(&mut rt, "password-label")?;
    rt.paste("Garage");
    rt.frame(0.);
    click(&mut rt, "password-save")?;
    assert!(rt.state.note.take().is_some_and(|n| n.contains("random")));
    assert_eq!(rt.state.keep.form.editing, Editing::New);
    click(&mut rt, "password-cancel")?;
    click(&mut rt, "password-remove-site")?;
    assert_eq!(rt.state.keep.leaving.as_deref(), Some("site"));
    rt.frame(0.);
    click(&mut rt, "password-gone-site")?;
    assert_eq!(rt.state.keep.leaving, None);
    Ok(())
}

#[test]
fn a_new_password_starts_from_the_composer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = studio(&dir)?;
    rt.update(|s, tx| {
        assert!(s.keep.ready());
        s.act(Action::Keep(super::Input::New), tx);
        tx.settle();
    });
    rt.frame(0.);
    assert!(rt.find("password-form").is_some());
    assert_eq!(rt.state.section, Page::Passwords);
    Ok(())
}

#[test]
fn the_end_of_a_temporary_password_reads_short() {
    assert_eq!(ends(1_000, 1_000), "Ends in a minute");
    assert_eq!(ends(1_600, 1_000), "Ends in 10m");
    assert_eq!(ends(8_200, 1_000), "Ends in 2h");
    assert_eq!(ends(1_000 + 86_400 * 30, 1_000), "Ends in 30d");
}
