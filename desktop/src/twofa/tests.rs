use super::{sample::vault, *};
use crate::{
    Action,
    check::{click as press, open},
};
use anyhow::{Context, Result};
use rune::Runtime;

fn click(rt: &mut Runtime<Studio>, key: &str) -> Result<()> {
    press(rt, key)?;
    rt.frame(0.);
    Ok(())
}

fn page(dir: &tempfile::TempDir, present: Present) -> Result<Runtime<Studio>> {
    omarchycode::Store::at(dir.path())?;
    let mut rt = open(dir, (1420., 1400.))?;
    rt.update(|s, tx| {
        s.show(Panel::Settings, tx);
        s.set_section(Page::TwoFactor);
        s.twofa.present = present;
        s.twofa.uses = vec![Use {
            at: 1,
            account: "GitHub (mira)".into(),
            what: "code".into(),
            by: "codex".into(),
        }];
        tx.settle();
    });
    rt.frame(0.);
    Ok(rt)
}

#[test]
fn every_state_of_the_vault_has_its_way_forward() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = page(&dir, Present::Absent)?;
    assert!(rt.find("twofa-new").is_none());
    for (state, key) in [
        (Lock::Stopped, "twofa-start"),
        (Lock::Missing, "twofa-again"),
        (Lock::Locked, "twofa-open"),
        (Lock::Unlocked, "twofa-new"),
    ] {
        rt.update(|s, tx| {
            s.twofa.present = vault(state);
            tx.settle();
        });
        rt.frame(0.);
        assert!(rt.find(key).is_some(), "{key}");
    }
    assert!(rt.find("twofa-agent-a1").is_some());
    Ok(())
}

#[test]
fn a_new_vault_wants_the_password_twice() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = page(&dir, vault(Lock::Missing))?;
    let why = |rt: &Runtime<Studio>| rt.state.twofa.problem.clone().unwrap_or_default();
    click(&mut rt, "twofa-open")?;
    assert!(why(&rt).contains("master password"));
    click(&mut rt, "twofa-password")?;
    rt.paste("one and two");
    rt.frame(0.);
    click(&mut rt, "twofa-open")?;
    assert!(why(&rt).contains("not the same"));
    Ok(())
}

#[test]
fn accounts_are_added_edited_and_deleted_after_a_second_press() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = page(&dir, vault(Lock::Unlocked))?;
    click(&mut rt, "twofa-new")?;
    click(&mut rt, "twofa-save")?;
    let why = rt.state.twofa.problem.clone();
    assert!(why.is_some_and(|w| w.contains("setup key")));
    click(&mut rt, "twofa-cancel")?;
    click(&mut rt, "twofa-edit-b2")?;
    let form = &rt.state.twofa.form;
    assert_eq!(form.editing, Editing::Saved("b2".into()));
    assert_eq!((&*form.issuer.text, form.agent), ("Proton", true));
    click(&mut rt, "twofa-cancel")?;
    click(&mut rt, "twofa-remove-a1")?;
    assert_eq!(rt.state.twofa.leaving.as_deref(), Some("a1"));
    click(&mut rt, "twofa-gone-a1")?;
    assert_eq!(rt.state.twofa.leaving, None);
    Ok(())
}

#[test]
fn a_locked_vault_asks_for_its_password_when_an_agent_needs_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = page(&dir, vault(Lock::Locked))?;
    rt.update(|s, tx| {
        s.twofa.wanted = true;
        s.act(Action::Dismiss, tx);
        tx.settle();
    });
    rt.frame(0.);
    rt.find("twofa-ask").context("the card")?;
    click(&mut rt, "twofa-later")?;
    assert!(!rt.state.twofa.wanted);
    Ok(())
}
