use super::*;
use anyhow::Context as _;
use std::{os::unix::fs::PermissionsExt, path::Path, sync::atomic::AtomicBool};

/// An agent that keeps what it was asked and answers in one word.
fn agent(dir: &Path) -> anyhow::Result<(Store, i64)> {
    let program = dir.join("agent");
    let text = format!("#!/bin/sh\ncat > '{}/asked'\necho Fine\n", dir.display());
    std::fs::write(&program, text)?;
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700))?;
    let profiles = serde_json::json!([{"name": "Agent", "command": program, "args": []}]);
    let data = dir.join("data");
    std::fs::create_dir(&data)?;
    std::fs::write(data.join("providers.json"), profiles.to_string())?;
    let store = Store::at(&data)?;
    let id = store.thread(1, "Agent", None)?;
    Ok((store, id))
}

fn new(title: &str) -> New {
    New {
        title: title.into(),
        ..New::default()
    }
}

fn set(id: i64, state: State) -> Edit {
    Edit {
        id,
        state: Some(state),
        ..Edit::default()
    }
}

fn turn(store: &Store, dir: &Path, id: i64, prompt: &str) -> anyhow::Result<String> {
    store.run(id, prompt, &AtomicBool::new(false), |_| {})?;
    Ok(std::fs::read_to_string(dir.join("asked"))?)
}

#[test]
fn the_agent_hears_of_the_persons_changes_with_its_next_step() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = agent(dir.path())?;
    let made = store.add_tasks(
        Place::Thread(id),
        &[new("Read it"), new("Fix  it\n")],
        By::Agent,
    )?;
    let [first, second] = made[..] else {
        anyhow::bail!("two tasks")
    };
    assert_eq!(
        store.read_tasks(id)?,
        format!("Tasks, 0 of 2 done:\n{first} [todo] Read it\n{second} [todo] Fix it")
    );
    store.add_tasks(Place::Thread(id), &[new("Test it")], By::Person)?;
    let edit = Edit {
        id: second,
        detail: Some("Only the parser".into()),
        ..Edit::default()
    };
    store.edit_tasks(&[edit], By::Person)?;
    store.edit_tasks(&[set(first, State::Done)], By::Agent)?;
    let list = store.read_tasks(id)?;
    assert!(list.starts_with("Tasks, 1 of 3 done:"));
    assert!(list.contains("Fix it (changed by the person)\n   Only the parser"));
    assert!(list.contains("Test it (changed by the person)"));
    assert!(!store.read_tasks(id)?.contains("changed by"), "told twice");
    Ok(())
}

#[test]
fn a_working_agent_is_told_once_of_what_the_person_changed() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = agent(dir.path())?;
    let made = store.add_tasks(Place::Thread(id), &[new("One"), new("Two")], By::Agent)?;
    assert_eq!(store.hear(id)?, None, "its own steps are no news");
    let gone = Edit {
        id: made.last().copied().context("two")?,
        remove: true,
        ..Edit::default()
    };
    store.edit_tasks(&[gone], By::Person)?;
    store.add_tasks(Place::Thread(id), &[new("Three")], By::Person)?;
    let told = store.hear(id)?.context("nothing was said")?;
    assert!(told.contains("Three (changed by the person)"), "{told}");
    assert!(told.contains("Removed by the person: Two"), "{told}");
    assert_eq!(store.hear(id)?, None, "told twice");
    // A list that waits for an answer is not sent on.
    let claude = store.write(|db| super::brief(db, id, "claude"))?;
    assert!(claude.is_some_and(|text| text.contains("your own to-do list")));
    store.write(|db| super::settle(db, id, "idle", "Blue or **green?**"))?;
    assert_eq!(store.due_tasks()?, [] as [i64; 0]);
    store.write(|db| super::settle(db, id, "idle", "Done so far."))?;
    Ok(())
}

#[test]
fn a_thread_goes_on_until_its_list_is_done() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = agent(dir.path())?;
    let asked = turn(&store, dir.path(), id, "Hello")?;
    assert!(!asked.contains("add_tasks"), "it has none of our tools");
    let plan = store.write(|db| super::brief(db, id, "agy"))?;
    assert!(plan.is_some_and(|text| text.contains("add_tasks")));
    assert_eq!(store.due_tasks()?.len(), 0, "no list, nothing to go on");
    let made = store.add_tasks(Place::Thread(id), &[new("One"), new("Two")], By::Agent)?;
    let [one, two] = made[..] else {
        anyhow::bail!("two tasks")
    };
    turn(&store, dir.path(), id, "Do it")?;
    let told = store
        .write(|db| super::brief(db, id, "agy"))?
        .unwrap_or_default();
    assert!(told.contains("[todo] One") && told.contains("Work through it"));
    assert_eq!(store.due_tasks()?, [id]);
    assert!(store.claim_tasks(id)?);
    assert!(!store.claim_tasks(id)?, "claimed twice");
    // Nothing was finished the second time, so it waits for the person.
    turn(&store, dir.path(), id, GO_ON)?;
    assert_eq!(store.due_tasks()?.len(), 0);
    turn(&store, dir.path(), id, "Again")?;
    store.edit_tasks(&[set(one, State::Done)], By::Agent)?;
    turn(&store, dir.path(), id, GO_ON)?;
    assert_eq!(store.due_tasks()?, [id], "one was finished");
    store.edit_tasks(&[set(two, State::Waiting)], By::Agent)?;
    turn(&store, dir.path(), id, GO_ON)?;
    assert_eq!(store.due_tasks()?.len(), 0, "only the person can go on");
    Ok(())
}

#[test]
fn a_finished_list_leaves_the_screen_and_stays_in_the_project() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = agent(dir.path())?;
    let project = store.thread_by_id(id)?.project;
    let goal = store.add_tasks(Place::Goals(project), &[new("Be fast")], By::Person)?;
    let task = New {
        title: "Measure".into(),
        goal: goal.first().copied(),
        ..New::default()
    };
    let made = store.add_tasks(Place::Thread(id), &[task], By::Agent)?;
    let first = made.first().copied().context("no task")?;
    assert!(store.read_tasks(id)?.contains("Goals of the project:"));
    store.edit_tasks(&[set(first, State::Done)], By::Agent)?;
    assert_eq!(store.task_lists()?.get(&id).map(Vec::len), Some(1));
    turn(&store, dir.path(), id, "Something else")?;
    assert!(store.task_lists()?.is_empty());
    store.delete_thread(id)?;
    let all = store.project_tasks(project)?;
    assert_eq!(all.done.len(), 1, "history went with the thread");
    let done = all.done.first().context("nothing done")?;
    assert_eq!(done.goal, goal.first().copied());
    assert!(done.finished.is_some() && all.goals.len() == 1 && all.open.is_empty());
    Ok(())
}

#[test]
fn a_wrong_change_changes_nothing() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, id) = agent(dir.path())?;
    let made = store.add_tasks(Place::Thread(id), &[new("One")], By::Agent)?;
    let one = made.first().copied().context("no task")?;
    let wrong = [set(one, State::Done), set(9_999, State::Done)];
    assert!(store.edit_tasks(&wrong, By::Agent).is_err());
    assert!(store.read_tasks(id)?.contains("[todo] One"));
    assert!(
        store
            .add_tasks(Place::Thread(id), &[new("  ")], By::Agent)
            .is_err()
    );
    let lost = New {
        title: "Lost".into(),
        goal: Some(77),
        ..New::default()
    };
    assert!(
        store
            .add_tasks(Place::Thread(id), &[lost], By::Agent)
            .is_err()
    );
    let many: Vec<New> = (0..101).map(|n| new(&n.to_string())).collect();
    assert!(
        store
            .add_tasks(Place::Thread(id), &many, By::Agent)
            .is_err()
    );
    Ok(())
}
