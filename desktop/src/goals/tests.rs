use super::lasted;
use crate::{
    Studio,
    check::{click, open, wait_until},
};
use anyhow::{Context, Result};
use omarchycode::{
    Store,
    goal::{GO_ON, State},
};
use rune::Runtime;
use std::{os::unix::fs::PermissionsExt, path::Path};

/// A window on a thread whose agent answers from a file.
pub(crate) fn desk(dir: &tempfile::TempDir) -> Result<(Runtime<Studio>, i64)> {
    drop(open(dir, (1420., 900.))?);
    let program = dir.path().join("agent");
    let answer = dir.path().join("answer");
    std::fs::write(
        &program,
        format!(
            "#!/bin/sh\ncat >/dev/null\nsleep 0.2\ncat '{}'\n",
            answer.display()
        ),
    )?;
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700))?;
    let profiles = serde_json::json!([{"name": "Agent", "command": program, "args": []}]);
    std::fs::write(dir.path().join("providers.json"), profiles.to_string())?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Agent", None)?;
    let mut rt = open(dir, (1420., 900.))?;
    rt.update(|s, tx| {
        s.setup(std::sync::Arc::new(|| {}));
        let target = omarchycode::Target {
            thread: Some(id),
            ..omarchycode::Target::blank(1)
        };
        s.act(crate::Action::Select(target), tx);
        tx.settle();
    });
    rt.frame(0.);
    Ok((rt, id))
}

pub(crate) fn say(dir: &Path, answer: &str) -> Result<()> {
    Ok(std::fs::write(dir.join("answer"), answer)?)
}

fn stands(s: &Studio, id: i64) -> Option<(State, u32)> {
    s.data.goals.get(&id).map(|g| (g.state, g.turns))
}

/// Lets a wait that a goal is in be over.
fn hurry(store: &Store, id: i64) -> Result<()> {
    Ok(store.resume_goal(id)?)
}

#[test]
fn a_goal_sends_its_thread_on_until_it_is_reached() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, id) = desk(&dir)?;
    let store = Store::at(dir.path())?;
    say(
        dir.path(),
        "One part is done.\nGOAL BLOCKED: the rest is impossible",
    )?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("/goal Finish all of it");
    rt.frame(0.);
    assert!(
        rt.find("goal-pausing-0")
            .or(rt.find(&format!("goal-pausing-{id}")))
            .is_some()
    );
    click(&mut rt, "pane-1/send")?;
    wait_until(&mut rt, |s| stands(s, id).is_some_and(|(_, n)| n >= 1))?;
    assert_eq!(stands(&rt.state, id).map(|g| g.0), Some(State::Active));
    assert!(rt.find("pane-1/goal").is_some());
    say(dir.path(), "All of it.\nGOAL REACHED")?;
    hurry(&store, id)?;
    rt.state.goals_wait = None;
    rt.update(|s, _| s.refresh());
    wait_until(&mut rt, |s| {
        s.goals_wait.is_none() && stands(s, id).is_some_and(|g| g.0 == State::Reached)
    })?;
    let messages = store.messages(id)?;
    assert!(messages.iter().any(|m| m.body == GO_ON));
    assert_eq!(messages.last().context("reply")?.body, "All of it.");
    wait_until(&mut rt, |s| !s.busy() && s.jobs.is_empty())?;
    click(&mut rt, &format!("goal-end-{id}"))?;
    wait_until(&mut rt, |s| s.data.goals.is_empty())?;
    assert!(rt.find("pane-1/goal").is_none());
    Ok(())
}

#[test]
fn the_switches_change_a_goal_that_runs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, id) = desk(&dir)?;
    let store = Store::at(dir.path())?;
    say(dir.path(), "GOAL BLOCKED: no")?;
    store.set_goal(id, "Try")?;
    rt.update(|s, _| s.refresh());
    wait_until(&mut rt, |s| stands(s, id).is_some_and(|g| g.1 >= 1))?;
    let pause = format!("goal-pause-{id}");
    assert!(rt.find(&pause).is_none(), "it cannot be paused");
    click(&mut rt, &format!("goal-pausing-{id}"))?;
    wait_until(&mut rt, |s| {
        !s.busy() && s.data.goals.get(&id).is_some_and(|g| g.rules.can_pause)
    })?;
    click(&mut rt, &pause)?;
    wait_until(&mut rt, |s| {
        !s.busy() && stands(s, id).is_some_and(|g| g.0 == State::Paused)
    })?;
    click(&mut rt, &format!("goal-pausing-{id}"))?;
    wait_until(&mut rt, |s| {
        stands(s, id).is_some_and(|g| g.0 == State::Active)
    })?;
    assert!(store.goal(id)?.is_some_and(|g| !g.rules.can_pause));
    Ok(())
}

#[test]
fn times_are_short() {
    let words = [-3, 42, 720, 3_600, 11_100].map(lasted);
    assert_eq!(words, ["0s", "42s", "12m", "1h", "3h 5m"]);
}
