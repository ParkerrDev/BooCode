use super::{Input, Listing};
use crate::{
    Action, Panel, Studio,
    check::{click, open},
};
use anyhow::{Context, Result};
use omarchycode::{Store, UsageAccount, UsageWindow};
use rune::Runtime;

/// Two accounts of one provider and a script of its own.
fn shared(dir: &tempfile::TempDir) -> Result<Runtime<Studio>> {
    std::fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Work","command":"codex","args":["exec","-"]},
            {"name":"Home","command":"codex","args":["exec","-"]},
            {"name":"Echo","command":"cat"}]"#,
    )?;
    Store::at(dir.path())?;
    let mut rt = open(dir, (1420., 900.))?;
    rt.update(|s, tx| {
        for name in ["Work", "Home"] {
            let model = |id: &str| super::Choice {
                provider: name.into(),
                id: id.into(),
                name: id.into(),
                ..super::Choice::default()
            };
            let models = vec![model("gpt-9"), model("gpt-9-mini")];
            s.selector.available.insert(name.into(), models);
        }
        s.active.provider = "Work".into();
        s.show(Panel::Picker, tx);
        tx.settle();
    });
    rt.frame(0.);
    Ok(rt)
}

fn used(name: &str, used: f64) -> UsageAccount {
    UsageAccount {
        name: name.into(),
        signed_in: true,
        enabled: true,
        windows: vec![UsageWindow {
            label: "Weekly".into(),
            used,
            ..UsageWindow::default()
        }],
        ..UsageAccount::default()
    }
}

#[test]
fn accounts_of_one_provider_share_a_button_and_can_be_changed() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = shared(&dir)?;
    assert!(rt.find("tab-Work").is_some());
    assert!(rt.find("tab-Home").is_none());
    assert_eq!(rt.state.selector.tab.as_deref(), Some("Work"));
    click(&mut rt, "picker-accounts")?;
    assert!(rt.find("pick-Work-gpt-9").is_none());
    click(&mut rt, "account-Home")?;
    assert_eq!(rt.state.selector.listing, Listing::Models);
    assert_eq!(rt.state.selector.tab.as_deref(), Some("Home"));
    assert_eq!(rt.state.active.provider, "Home");
    assert!(rt.find("pick-Home-gpt-9").is_some());
    let saved = Store::at(dir.path())?.interface()?.value.models.accounts;
    assert_eq!(saved.get("codex").map(String::as_str), Some("Home"));
    click(&mut rt, "picker-accounts")?;
    click(&mut rt, "account-auto")?;
    assert!(rt.state.prefs.accounts.is_empty());
    Ok(())
}

#[test]
fn a_new_draft_leaves_an_account_that_ran_out() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = shared(&dir)?;
    rt.state.data.usage = vec![used("Work", 100.), used("Home", 20.)];
    assert_eq!(rt.state.pool_face("codex").as_deref(), Some("Home"));
    rt.state.data.usage = vec![used("Work", 90.), used("Home", 20.)];
    assert_eq!(rt.state.pool_face("codex").as_deref(), Some("Work"));
    rt.state.active.provider = "Echo".into();
    assert_eq!(rt.state.pool_face("codex").as_deref(), Some("Home"));
    Ok(())
}

#[test]
fn a_provider_lists_what_any_of_its_accounts_can_run() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = shared(&dir)?;
    let extra = super::Choice {
        provider: "Home".into(),
        id: "gpt-10".into(),
        name: "GPT-10".into(),
        ..super::Choice::default()
    };
    let available = &mut rt.state.selector.available;
    available.entry("Home".into()).or_default().push(extra);
    let keys: Vec<_> = rt.state.choices().iter().map(super::Choice::key).collect();
    let count = |id: &str| keys.iter().filter(|k| k.1 == id).count();
    assert_eq!((count("gpt-9"), count("gpt-10")), (1, 1), "{keys:?}");
    assert!(keys.contains(&("Work".into(), "gpt-9".into())));
    assert!(keys.contains(&("Home".into(), "gpt-10".into())));
    Ok(())
}

#[test]
fn a_search_and_a_star_count_once_for_every_account() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = shared(&dir)?;
    click(&mut rt, "picker-filter")?;
    rt.paste("gpt-9");
    rt.frame(0.);
    let ids: Vec<_> = rt.state.choices().iter().map(super::Choice::key).collect();
    assert_eq!(ids.len(), 2, "{ids:?}");
    rt.paste(" home");
    rt.frame(0.);
    let found = rt.state.choices();
    let only = found.iter().all(|m| m.provider == "Home") && found.len() == 2;
    assert!(only, "{} {found:?}", rt.state.field.text);
    let star = |s: &mut Studio, name: &str, tx: &mut rune::Tx| {
        s.act(
            Action::Pick(Input::Favorite(name.into(), "gpt-9".into())),
            tx,
        );
    };
    rt.update(move |s, tx| star(s, "Home", tx));
    let model = rt.state.account_models("Work");
    let model = model.first().context("model")?;
    assert!(rt.state.starred(model));
    rt.update(move |s, tx| star(s, "Work", tx));
    assert!(rt.state.prefs.favorites.is_empty());
    Ok(())
}
