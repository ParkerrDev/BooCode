use crate::{
    Panel, Studio,
    check::{click, open, wait_until},
    layout::Pane,
};
use anyhow::{Context, Result};
use omarchycode::{Permission, Reach, Store, access::Wants};
use rune::Runtime;

fn studio(dir: &tempfile::TempDir) -> Result<Runtime<Studio>> {
    let mut rt = open(dir, (1420., 900.))?;
    rt.update(|s, tx| {
        s.setup(std::sync::Arc::new(|| {}));
        s.data.password = true;
        tx.settle();
    });
    rt.frame(0.);
    Ok(rt)
}

fn shown(s: &Studio) -> Reach {
    s.pane_reach(&s.active)
}

#[test]
fn a_blank_thread_takes_a_level_and_one_more_press_makes_it_the_default() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = studio(&dir)?;
    rt.update(|s, tx| {
        s.active = Pane::new(1, s.data.blank_target(), s.data.default_provider());
        tx.settle();
    });
    rt.frame(0.);
    assert_eq!(shown(&rt.state), Reach::Computer);
    click(&mut rt, "pane-1/access")?;
    assert_eq!(rt.state.panel, Some(Panel::Access));
    assert!(rt.find("access-default").is_none());
    click(&mut rt, "access-sudo")?;
    wait_until(&mut rt, |s| shown(s) == Reach::Sudo && !s.busy())?;
    assert_eq!(rt.state.panel, Some(Panel::Access), "it stays open");
    assert_eq!(rt.state.data.reach, Reach::Computer);
    click(&mut rt, "access-default")?;
    wait_until(&mut rt, |s| s.data.reach == Reach::Sudo && !s.busy())?;
    assert!(rt.find("access-default").is_none());
    let store = Store::at(dir.path())?;
    let id = rt.state.active.target.thread.context("thread")?;
    assert_eq!(store.thread_reach(id)?, Reach::Sudo);
    Ok(())
}

#[test]
fn sudo_access_asks_for_the_password_only_while_there_is_none() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = studio(&dir)?;
    click(&mut rt, "pane-1/access")?;
    for (reach, saved, asked) in [
        (Reach::Computer, false, false),
        (Reach::Sudo, false, true),
        (Reach::Sudo, true, false),
    ] {
        rt.update(|s, tx| {
            s.data.reach = reach;
            for history in s.data.histories.values_mut() {
                history.reach = reach;
            }
            s.data.password = saved;
            tx.settle();
        });
        rt.frame(0.);
        assert_eq!(rt.find("sudo-password").is_some(), asked, "{reach:?}");
    }
    Ok(())
}

/// A thread whose agent does nothing but wait.
fn running(dir: &tempfile::TempDir) -> Result<(Runtime<Studio>, i64)> {
    drop(open(dir, (1420., 900.))?);
    std::fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Echo","command":"sleep","args":["60"]}]"#,
    )?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Echo", None)?;
    let mut rt = studio(dir)?;
    let target = omarchycode::Target {
        thread: Some(id),
        ..omarchycode::Target::blank(1)
    };
    rt.update(|s, tx| s.act(crate::Action::Select(target), tx));
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Wait");
    click(&mut rt, "pane-1/send")?;
    wait_until(&mut rt, |s| {
        s.jobs.contains_key(&id) && s.thread(id).is_some_and(|t| t.status == "running")
    })?;
    Ok((rt, id))
}

#[test]
fn each_question_offers_the_answers_it_has() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, id) = running(&dir)?;
    for (wants, once, always) in [
        (Wants::Tool, true, false),
        (Wants::Password, false, false),
        (Wants::Sudo, true, true),
    ] {
        let request = Permission {
            what: "sudo pacman -Syu".into(),
            ticket: "one".into(),
            wants,
        };
        rt.update(|s, tx| {
            s.permission_changed(id, Some(request));
            tx.settle();
        });
        rt.frame(0.);
        let has = |end: &str| rt.find(&format!("decision-{id}-{end}")).is_some();
        assert_eq!(
            (has("false"), has("true"), has("always")),
            (true, once, always)
        );
        let field = rt.find("sudo-password").is_some();
        assert_eq!(field, wants == Wants::Password);
    }
    click(&mut rt, &format!("decision-{id}-always"))?;
    let store = Store::at(dir.path())?;
    wait_until(&mut rt, |_| {
        store.thread_reach(id).is_ok_and(|r| r == Reach::Sudo)
    })?;
    rt.update(|s, _| s.jobs.values().for_each(crate::worker::Job::stop));
    wait_until(&mut rt, |s| s.jobs.is_empty())
}
