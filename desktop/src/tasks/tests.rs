use super::{GO_ON, Stage};
use crate::{
    check::{click, page, wait_until},
    goals::tests::{desk, say},
};
use anyhow::{Context, Result};
use omarchycode::{
    Store,
    tasks::{By, New, Place},
};

fn titles(tasks: &[omarchycode::tasks::Task]) -> Vec<(&str, Stage)> {
    tasks.iter().map(|t| (t.title.as_str(), t.state)).collect()
}

fn plan(store: &Store, thread: i64, names: &[&str]) -> Result<Vec<i64>> {
    let new: Vec<New> = names
        .iter()
        .map(|title| New {
            title: (*title).into(),
            ..New::default()
        })
        .collect();
    Ok(store.add_tasks(Place::Thread(thread), &new, By::Agent)?)
}

fn rect(rt: &rune::Runtime<crate::Studio>, key: &str) -> Option<[f32; 4]> {
    let all = rt.elements();
    let found = all.into_iter().find(|e| e.key.as_deref() == Some(key))?;
    Some(found.rect)
}

#[test]
fn a_person_writes_changes_and_finishes_tasks_over_the_prompt() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, id) = desk(&dir)?;
    let store = Store::at(dir.path())?;
    let made = plan(&store, id, &["Read the code", "Write the test"])?;
    let (first, second) = (made.first().context("one")?, made.get(1).context("two")?);
    rt.update(|s, _| s.reload());
    wait_until(&mut rt, |s| s.data.tasks.contains_key(&id))?;
    rt.frame(0.);
    click(&mut rt, super::ADD)?;
    rt.paste("Tell the person");
    rt.key(rune::KeyEvent::from(rune::Key::Enter));
    wait_until(&mut rt, |s| {
        s.data.tasks.get(&id).is_some_and(|t| t.len() == 3)
    })?;
    click(&mut rt, &format!("task-mark-{first}"))?;
    wait_until(&mut rt, |s| {
        s.data
            .tasks
            .get(&id)
            .and_then(|t| t.first())
            .is_some_and(|t| t.state == Stage::Done)
    })?;
    click(&mut rt, &format!("task-open-{second}"))?;
    click(&mut rt, "task-detail")?;
    rt.paste("Only the failing part");
    click(&mut rt, &format!("task-close-{second}"))?;
    wait_until(&mut rt, |s| {
        s.task(*second)
            .is_some_and(|t| t.detail == "Only the failing part")
    })?;
    let list = store.task_lists()?;
    assert_eq!(
        titles(list.get(&id).context("list")?),
        [
            ("Read the code", Stage::Done),
            ("Write the test", Stage::Todo),
            ("Tell the person", Stage::Todo)
        ]
    );
    Ok(())
}

#[test]
fn a_thread_goes_on_with_its_list_and_the_page_keeps_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, id) = desk(&dir)?;
    let store = Store::at(dir.path())?;
    say(dir.path(), "Working on it.")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Do both");
    click(&mut rt, "pane-1/send")?;
    wait_until(&mut rt, |s| s.jobs.contains_key(&id))?;
    let made = plan(&store, id, &["First part", "Second part"])?;
    let went_on = |s: &crate::Studio| {
        s.data
            .histories
            .get(&id)
            .is_some_and(|h| h.messages.iter().any(|m| m.body == GO_ON))
    };
    wait_until(&mut rt, went_on)?;
    for task in &made {
        store.edit_tasks(
            &[omarchycode::tasks::Edit {
                id: *task,
                state: Some(Stage::Done),
                ..omarchycode::tasks::Edit::default()
            }],
            By::Agent,
        )?;
    }
    wait_until(&mut rt, |s| {
        let done = |t: &omarchycode::tasks::Task| t.state == Stage::Done;
        s.jobs.is_empty() && s.data.tasks.get(&id).is_some_and(|t| t.iter().all(done))
    })?;
    rt.frame(0.);
    click(&mut rt, &format!("tasks-away-{id}"))?;
    wait_until(&mut rt, |s| !s.data.tasks.contains_key(&id))?;
    page(&mut rt, crate::Panel::Tasks);
    wait_until(&mut rt, |s| {
        s.tasks
            .page
            .as_ref()
            .is_some_and(|(_, p)| p.done.len() == 2)
    })?;
    rt.frame(0.);
    let first = made.first().context("one")?;
    assert!(rt.find(&format!("task-{first}")).is_some());
    Ok(())
}

#[test]
fn the_list_stands_beside_the_conversation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, id) = desk(&dir)?;
    let button = "pane-1/tasks-open";
    assert!(
        rt.find("pane-1/tasks").is_none() && rt.find(button).is_none(),
        "an empty list stays away"
    );
    click(&mut rt, "details")?;
    click(&mut rt, "details-tasks")?;
    assert!(!rt.state.top.details, "the details stay open");
    let (left, _) = rt.find(button).context("The button is missing")?;
    assert!(left > 700., "it sits at the right");
    click(&mut rt, super::ADD)?;
    rt.paste("Fix the phone");
    rt.frame(0.);
    rt.key(rune::KeyEvent::from(rune::Key::Enter));
    wait_until(&mut rt, |s| s.data.tasks.contains_key(&id))?;
    rt.frame(0.);
    let task = rt.state.data.tasks.get(&id).and_then(|t| t.first());
    let task = task.context("No task")?.id;
    rt.frame(1.);
    rt.frame(1.);
    let [x, y, ..] = rect(&rt, "pane-1/tasks").context("no list")?;
    let [px, _, pw, _] = rect(&rt, "pane-1/card").context("no prompt")?;
    assert!(x >= px + pw, "it covers the prompt");
    assert!(y < 200., "it starts at the top");
    click(&mut rt, &format!("task-mark-{task}"))?;
    wait_until(&mut rt, |s| {
        s.task(task).is_some_and(|t| t.state == Stage::Done)
    })?;
    click(&mut rt, button)?;
    assert!(rt.find("pane-1/tasks").is_none(), "the button hides it");
    click(&mut rt, button)?;
    click(&mut rt, &format!("tasks-page-{id}"))?;
    wait_until(&mut rt, |s| s.panel == Some(crate::Panel::Tasks))?;
    Ok(())
}

#[test]
fn a_split_window_keeps_the_list_over_the_prompt() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, id) = desk(&dir)?;
    plan(&Store::at(dir.path())?, id, &["Read the code"])?;
    rt.update(|s, _| s.reload());
    wait_until(&mut rt, |s| s.data.tasks.contains_key(&id))?;
    crate::check::act(&mut rt, crate::Action::Split);
    assert!(rt.find(&format!("tasks-fold-{id}")).is_some());
    assert!(rt.find(super::ADD).is_none(), "it starts folded");
    click(&mut rt, "pane-1/tasks-open")?;
    assert!(rt.find(super::ADD).is_some());
    Ok(())
}
