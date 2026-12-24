use crate::{
    Studio,
    check::click,
    tests::{live_runtime, pump_until, workspace},
};
use anyhow::{Context, Result, ensure};
use omarchycode::Store;
use rune::{Key, KeyEvent, Mods, Runtime};
use tempfile::TempDir;

fn desk(dir: &TempDir, threads: usize) -> Result<(Store, Runtime<Studio>)> {
    drop(workspace(dir, threads)?);
    let store = Store::at(dir.path())?;
    for id in store.layout()? {
        store.rename_thread(id, &format!("Task {id}"))?;
    }
    let mut rt = live_runtime(&store);
    pump_until(&mut rt, |s| s.data.sidebar.threads.len() == threads)?;
    Ok((store, rt))
}

fn key(rt: &mut Runtime<Studio>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
}

/// A key as the window receives it when no field takes it.
fn shortcut(rt: &mut Runtime<Studio>, key: Key) {
    let event = KeyEvent {
        key,
        mods: Mods::default(),
    };
    rt.update(|s, tx| {
        s.key(&event, tx);
    });
    rt.frame(0.);
    rt.frame(0.);
}

fn right_click(rt: &mut Runtime<Studio>, id: &str) -> Result<()> {
    rt.settle_all();
    rt.frame(0.);
    let (x, y) = rt.find(id).with_context(|| format!("no {id}"))?;
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.);
    Ok(())
}

#[test]
fn the_menu_pins_settles_and_undoes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, mut rt) = desk(&dir, 2)?;
    right_click(&mut rt, "thread-1")?;
    click(&mut rt, "thread-menu-pin")?;
    pump_until(&mut rt, |s| s.facts(1).is_some_and(|f| f.pinned.is_some()))?;
    ensure!(rt.find("pinned-heading").is_some(), "no pinned section");
    right_click(&mut rt, "thread-2")?;
    click(&mut rt, "thread-menu-settle")?;
    pump_until(&mut rt, |s| s.facts(2).is_some_and(|f| f.settled.is_some()))?;
    ensure!(rt.find("shelf-settled").is_some(), "no settled shelf");
    ensure!(rt.find("thread-2").is_none(), "settled thread still listed");
    click(&mut rt, "thread-undo-action")?;
    pump_until(&mut rt, |s| s.facts(2).is_some_and(|f| f.settled.is_none()))?;
    ensure!(rt.find("thread-2").is_some());
    let saved = store.sidebar()?;
    ensure!(saved.threads.get(&1).is_some_and(|f| f.pinned.is_some()));
    Ok(())
}

#[test]
fn a_snooze_leaves_the_list_and_wakes_from_its_shelf() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (_store, mut rt) = desk(&dir, 2)?;
    right_click(&mut rt, "thread-2")?;
    click(&mut rt, "thread-menu-snooze")?;
    click(&mut rt, "thread-menu-snooze-0")?;
    pump_until(&mut rt, |s| s.facts(2).is_some_and(|f| f.wake.is_some()))?;
    ensure!(rt.find("thread-2").is_none());
    click(&mut rt, "shelf-snoozed")?;
    ensure!(rt.find("thread-2").is_some());
    right_click(&mut rt, "thread-2")?;
    click(&mut rt, "thread-menu-snooze")?;
    pump_until(&mut rt, |s| s.facts(2).is_some_and(|f| f.snoozed.is_none()))
}

#[test]
fn f2_renames_in_the_row_and_escape_keeps_the_title() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, mut rt) = desk(&dir, 1)?;
    shortcut(&mut rt, Key::Function(2));
    ensure!(
        rt.presented_focus_key() == Some("thread-edit"),
        "focus is on {:?}",
        rt.presented_focus_key()
    );
    rt.paste("Fix the login form");
    key(&mut rt, Key::Enter);
    pump_until(&mut rt, |s| {
        s.thread(1).is_some_and(|t| t.title == "Fix the login form")
    })?;
    ensure!(rt.find("thread-edit").is_none());
    shortcut(&mut rt, Key::Function(2));
    rt.paste("Something else");
    key(&mut rt, Key::Escape);
    ensure!(rt.find("thread-edit").is_none());
    ensure!(store.thread_by_id(1)?.title == "Fix the login form");
    Ok(())
}

#[test]
fn deleting_an_open_thread_keeps_the_draft_in_an_empty_pane() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, mut rt) = desk(&dir, 2)?;
    rt.update(|s, _| s.active.draft.insert("Not sent yet"));
    let shown = rt.state.active.target.thread.context("open thread")?;
    right_click(&mut rt, &format!("thread-{shown}"))?;
    click(&mut rt, "thread-menu-delete")?;
    click(&mut rt, "thread-delete-cancel")?;
    ensure!(store.thread_by_id(shown).is_ok(), "cancel deleted it");
    right_click(&mut rt, &format!("thread-{shown}"))?;
    click(&mut rt, "thread-menu-delete")?;
    click(&mut rt, "thread-delete-confirm")?;
    pump_until(&mut rt, |s| s.active.target.thread.is_none())?;
    ensure!(store.thread_by_id(shown).is_err(), "still stored");
    ensure!(rt.state.active.draft.text == "Not sent yet");
    pump_until(&mut rt, |s| s.data.sidebar.threads.len() == 1)?;
    ensure!(rt.find(&format!("thread-{shown}")).is_none());
    Ok(())
}

#[test]
fn a_thread_deleted_elsewhere_leaves_its_pane() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, mut rt) = desk(&dir, 2)?;
    let shown = rt.state.active.target.thread.context("open thread")?;
    store.delete_thread(shown)?;
    rt.update(|s, _| s.refresh());
    pump_until(&mut rt, |s| s.active.target.thread.is_none())?;
    ensure!(rt.state.note.as_deref() == Some("That thread was deleted."));
    Ok(())
}

#[test]
fn deleting_a_running_thread_stops_its_agent_first() -> Result<()> {
    let dir = tempfile::tempdir()?;
    drop(workspace(&dir, 1)?);
    std::fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Echo","command":"sleep","args":["60"]}]"#,
    )?;
    let store = Store::at(dir.path())?;
    let mut rt = live_runtime(&store);
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Wait");
    key(&mut rt, Key::Enter);
    pump_until(&mut rt, |s| {
        s.jobs.contains_key(&1) && s.thread(1).is_some_and(|t| t.status == "running")
    })?;
    ensure!(store.delete_thread(1).is_err(), "deleted while running");
    right_click(&mut rt, "thread-1")?;
    click(&mut rt, "thread-menu-delete")?;
    click(&mut rt, "thread-delete-confirm")?;
    pump_until(&mut rt, |s| s.active.target.thread.is_none())?;
    ensure!(rt.state.jobs.is_empty(), "agent still runs");
    ensure!(store.thread_by_id(1).is_err());
    Ok(())
}

#[test]
fn a_pinned_project_moves_to_the_top() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, mut rt) = desk(&dir, 1)?;
    let second = store.project("Atlas", &[dir.path().to_string_lossy().into_owned()])?;
    rt.update(|s, _| s.refresh());
    pump_until(&mut rt, |s| s.data.overview.projects.len() == 2)?;
    ensure!(
        rt.find(&format!("project-{second}")).is_none(),
        "a project without threads is not folded away"
    );
    click(&mut rt, "other-projects")?;
    right_click(&mut rt, &format!("project-{second}"))?;
    ensure!(rt.find("project-menu").is_some());
    click(&mut rt, "thread-menu-project-pin")?;
    pump_until(&mut rt, |s| s.data.sidebar.pins.contains_key(&second))?;
    rt.settle_all();
    rt.frame(0.);
    let y = |rt: &Runtime<Studio>, id: i64| rt.find(&format!("project-{id}")).map(|p| p.1);
    ensure!(y(&rt, second) < y(&rt, 1), "pinned project is not first");
    Ok(())
}

#[test]
fn projects_without_threads_can_be_removed_one_by_one_or_together() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, mut rt) = desk(&dir, 1)?;
    let root = dir.path().to_string_lossy().into_owned();
    let mut ids = Vec::new();
    for name in ["Atlas", "Birch", "Cedar"] {
        ids.push(store.project(name, std::slice::from_ref(&root))?);
    }
    rt.update(|s, _| s.refresh());
    pump_until(&mut rt, |s| s.data.overview.projects.len() == 4)?;
    let first = *ids.first().context("project")?;
    rt.update(|s, tx| {
        s.act(crate::Action::Thread(super::Input::AskProject(first)), tx);
    });
    pump_until(&mut rt, |s| s.threads.asked.is_some())?;
    click(&mut rt, "thread-delete-confirm")?;
    pump_until(&mut rt, |s| s.data.overview.projects.len() == 3)?;
    rt.update(|s, tx| s.act(crate::Action::Thread(super::Input::AskEmpty), tx));
    pump_until(&mut rt, |s| s.threads.asked.is_some())?;
    click(&mut rt, "thread-delete-confirm")?;
    pump_until(&mut rt, |s| s.data.overview.projects.len() == 1)?;
    ensure!(rt.find("thread-1").is_some(), "the thread went too");
    Ok(())
}

#[test]
fn a_thread_left_without_a_word_is_discarded_and_one_with_a_draft_stays() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, mut rt) = desk(&dir, 1)?;
    let blank = store.thread(1, "Echo", None)?;
    let drafted = store.thread(1, "Echo", None)?;
    rt.update(|s, _| s.refresh());
    pump_until(&mut rt, |s| s.data.sidebar.threads.len() == 3)?;
    ensure!(
        rt.find(&format!("thread-{blank}")).is_none(),
        "blank thread listed"
    );
    let open = |rt: &mut Runtime<Studio>, id| {
        let target = crate::Target {
            project: 1,
            thread: Some(id),
            parent: None,
        };
        rt.update(|s, tx| s.select(target, tx));
        rt.frame(0.);
    };
    open(&mut rt, drafted);
    rt.paste("Later");
    rt.frame(0.);
    open(&mut rt, blank);
    ensure!(rt.find(&format!("thread-{drafted}")).is_some());
    click(&mut rt, "thread-1")?;
    pump_until(&mut rt, |s| s.data.sidebar.threads.len() == 2)?;
    ensure!(store.thread_deleted(blank)?);
    ensure!(!store.thread_deleted(drafted)?);
    ensure!(rt.state.note.is_none(), "{:?}", rt.state.note);
    Ok(())
}

#[test]
fn a_project_is_renamed_in_its_row() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (store, mut rt) = desk(&dir, 1)?;
    right_click(&mut rt, "project-1")?;
    click(&mut rt, "thread-menu-project-rename")?;
    ensure!(rt.state.panel.is_none(), "a popup opened");
    ensure!(rt.presented_focus_key() == Some("project-edit"));
    rt.paste("Lighthouse");
    key(&mut rt, Key::Enter);
    ensure!(rt.find("project-edit").is_none());
    pump_until(&mut rt, |_| {
        store
            .snapshot()
            .is_ok_and(|now| now.projects.iter().any(|p| p.name == "Lighthouse"))
    })?;
    ensure!(rt.find("project-1").is_some());
    Ok(())
}

#[test]
fn a_thread_can_start_outside_every_project() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (_store, mut rt) = desk(&dir, 1)?;
    click(&mut rt, "scratch")?;
    let target = rt.state.active.target;
    ensure!(target.project != 1 && target.thread.is_none());
    let project = rt.state.data.overview.projects.iter();
    let own = project.clone().find(|p| p.id == target.project);
    ensure!(own.is_some_and(|p| rt.state.scratch(p)));
    ensure!(rt.presented_focus_key() == Some("pane-1/prompt"));
    click(&mut rt, "thread-1")?;
    click(&mut rt, "scratch")?;
    ensure!(rt.state.active.target.project == target.project);
    Ok(())
}
