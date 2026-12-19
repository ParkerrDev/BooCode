use super::{
    Store, Studio,
    check::{click, open},
};
use anyhow::{Context, Result};
use rune::Runtime;
use tempfile::TempDir;

pub(crate) fn workspace(dir: &TempDir, threads: usize) -> Result<Runtime<Studio>> {
    let profiles = r#"[{"name":"Echo","command":"cat","args":[]},{"name":"Count","command":"wc","args":["-w"]}]"#;
    std::fs::write(dir.path().join("providers.json"), profiles)?;
    let store = Store::at(dir.path())?;
    let project = store
        .snapshot()?
        .projects
        .first()
        .context("no default project")?
        .id;
    let ids = (0..threads)
        .map(|_| store.thread(project, "Echo", None))
        .collect::<omarchycode::Result<Vec<_>>>()?;
    store.save_layout(&ids)?;
    open(dir, (1420., 900.))
}

#[test]
fn delegated_draft_takes_keyboard_focus_without_overwriting_parent() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.paste("Parent follow-up");
    rt.frame(0.);
    let parent = rt.state.active.target.thread;
    click(&mut rt, "delegate")?;
    click(&mut rt, "context-true")?;
    click(&mut rt, "choose-Count")?;
    settle_write(&mut rt)?;
    rt.paste("Delegated draft");
    rt.frame(0.);
    let child = rt.state.active.target.thread.context("no child")?;
    let store = Store::at(dir.path())?;
    assert_eq!(store.thread_by_id(child)?.parent, parent);
    assert!(
        !store
            .children(parent.context("parent")?, None)?
            .first()
            .context("child")?
            .has_history
    );
    assert_eq!(rt.state.active.provider, "Count");
    assert_eq!(rt.state.active.draft.text, "Delegated draft");
    assert_eq!(
        rt.state.pane(1).context("parent")?.draft.text,
        "Parent follow-up"
    );
    rt.update(|s, _| s.submit());
    pump_until(&mut rt, |s| {
        s.jobs.is_empty()
            && !s.pending.write
            && s.data
                .histories
                .get(&child)
                .is_some_and(|h| h.messages.len() == 2)
    })?;
    click(&mut rt, &format!("collect-{child}"))?;
    settle_write(&mut rt)?;
    assert_eq!(rt.state.active.target.thread, parent);
    assert!(
        rt.state
            .active
            .draft
            .text
            .starts_with("Parent follow-up\n\nReply from Count")
    );
    assert!(rt.state.active.draft.text.trim_end().ends_with('2'));
    assert!(store.messages(parent.context("parent")?)?.is_empty());
    Ok(())
}

#[test]
fn pane_split_focus_maximize_and_restore_keep_individual_drafts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 0)?;
    for number in 1..=4 {
        if number > 1 {
            click(&mut rt, "split")?;
        }
        rt.paste(format!("agent {number}"));
        rt.frame(0.);
        rt.frame(0.);
    }
    click(&mut rt, "pane-2/maximize")?;
    assert_eq!(rt.state.active.number, 2);
    assert!(rt.state.expanded);
    assert!(rt.find("pane-4/prompt").is_none());
    click(&mut rt, "pane-2/maximize")?;
    assert!(!rt.state.expanded);
    for number in 1..=4 {
        click(&mut rt, &format!("pane-{number}/prompt"))?;
        assert_eq!(rt.state.active.draft.text, format!("agent {number}"));
    }
    click(&mut rt, "pane-1/close")?;
    assert_eq!(rt.state.others.len(), 3);
    assert!(
        rt.state
            .note
            .as_deref()
            .is_some_and(|s| s.contains("unsent"))
    );
    Ok(())
}

#[test]
fn saved_layout_reopens_in_order_and_selecting_an_open_thread_only_focuses_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 4)?;
    click(&mut rt, "thread-4")?;
    rt.paste("Fourth draft");
    rt.frame(0.);
    click(&mut rt, "pane-4/maximize")?;
    rt.update(Studio::quit);
    drop(rt);
    let mut reopened = open(&dir, (1420., 900.))?;
    reopened.paste("!");
    reopened.frame(0.);
    assert_eq!(reopened.state.active.draft.text, "Fourth draft!");
    assert!(reopened.find("pane-1/prompt").is_none());
    click(&mut reopened, "pane-4/maximize")?;
    assert_eq!(reopened.state.ids(), vec![1, 2, 3, 4]);
    assert_eq!(Store::at(dir.path())?.prompts("")?, Vec::<String>::new());
    Ok(())
}

#[test]
fn reviewing_changes_keeps_the_pending_prompt_separate() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.paste("Check diagnostics");
    rt.frame(0.);
    click(&mut rt, "changes")?;
    rt.paste("parallel");
    rt.frame(0.);
    assert_eq!(rt.state.field.text, "parallel");
    click(&mut rt, "close-panel")?;
    assert_eq!(rt.state.active.draft.text, "Check diagnostics");
    Ok(())
}

fn drag(rt: &mut Runtime<Studio>, key: &str, dx: f32, dy: f32) -> Result<()> {
    let (x, y) = rt.find(key).context("divider not visible")?;
    rt.pointer_down(x, y);
    rt.pointer_move(x + dx, y + dy);
    rt.frame(0.);
    rt.pointer_up(x + dx, y + dy);
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    Ok(())
}

#[test]
fn resizing_retains_slot_gaps_and_unsent_drafts_after_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    for _ in 0..3 {
        click(&mut rt, "split")?;
    }
    click(&mut rt, "pane-2/close")?;
    click(&mut rt, "pane-4/prompt")?;
    rt.paste("Unsent");
    rt.frame(0.);
    let (before, _) = rt.find("columns-top").context("column")?;
    let (_, above) = rt.find("rows").context("row")?;
    drag(&mut rt, "columns-top", 100., 0.)?;
    drag(&mut rt, "rows", 0., 65.)?;
    rt.update(Studio::quit);
    drop(rt);
    let mut rt = open(&dir, (1420., 900.))?;
    let (after, _) = rt.find("columns-top").context("column")?;
    let (_, below) = rt.find("rows").context("row")?;
    assert!(after > before + 90., "horizontal {before} to {after}");
    assert!(below > above + 55., "vertical {above} to {below}");
    assert!(rt.find("pane-2/prompt").is_none());
    assert!(rt.find("pane-3/prompt").is_some());
    rt.paste(" after reopen");
    rt.frame(0.);
    assert_eq!(rt.state.active.number, 4);
    assert_eq!(rt.state.active.draft.text, "Unsent after reopen");
    Ok(())
}

#[test]
fn small_windows_and_concurrent_windows_keep_distinct_active_inputs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut first = workspace(&dir, 4)?;
    click(&mut first, "pane-3/prompt")?;
    first.paste("Primary");
    first.frame(0.);
    let mut second = open(&dir, (540., 420.))?;
    second.paste("Secondary");
    second.frame(0.);
    first.update(Studio::quit);
    second.update(Studio::quit);
    drop(first);
    drop(second);
    let mut first = open(&dir, (540., 420.))?;
    let second = open(&dir, (540., 420.))?;
    assert_eq!(first.state.active.draft.text, "Primary");
    assert_eq!(second.state.active.draft.text, "Secondary");
    assert!(first.find("pane-1/prompt").is_none());
    click(&mut first, "tab-1")?;
    first.paste("First");
    first.frame(0.);
    click(&mut first, "tab-3")?;
    assert_eq!(first.state.active.draft.text, "Primary");
    Ok(())
}

#[test]
fn long_history_keeps_reader_offset_when_unmounted_and_reopened() -> Result<()> {
    let dir = tempfile::tempdir()?;
    drop(workspace(&dir, 1)?);
    let store = Store::at(dir.path())?;
    store.run(
        1,
        &"Line of conversation\n".repeat(125),
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )?;
    let mut rt = open(&dir, (1420., 900.))?;
    let key = "thread-1/conversation";
    let (x, y) = rt.find(key).context("transcript")?;
    let (_, bottom) = rt.scroll_offset_f64(key).context("initial offset")?;
    rt.wheel(x, y, 450.);
    for _ in 0..12 {
        rt.frame(0.05);
    }
    let (_, reading) = rt.scroll_offset_f64(key).context("reader offset")?;
    assert!(
        reading < bottom - 10. && reading > 0.,
        "{reading} from {bottom}"
    );
    click(&mut rt, "prompts")?;
    click(&mut rt, "close-panel")?;
    let (_, returned) = rt.scroll_offset_f64(key).context("after closing catalog")?;
    assert!((reading - returned).abs() < 2., "{reading} to {returned}");
    rt.update(Studio::quit);
    drop(rt);
    let rt = open(&dir, (1420., 900.))?;
    let (_, restarted) = rt.scroll_offset_f64(key).context("after launch")?;
    assert!((restarted - reading).abs() < 2., "{reading} to {restarted}");
    Ok(())
}

#[test]
fn older_windows_preserve_the_draft_and_resume_after_a_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    drop(workspace(&dir, 1)?);
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Count", None)?;
    store.save_layout(&[id])?;
    let cancel = std::sync::atomic::AtomicBool::new(false);
    for n in 1..=129 {
        store.run(id, &format!("Entry {n}"), &cancel, |_| {})?;
    }
    let start = || -> Result<Runtime<Studio>> {
        let mut rt = open(&dir, (1024., 780.))?;
        rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
        Ok(rt)
    };
    let page = |rt: &mut Runtime<Studio>, name: &str, first: i64| -> Result<()> {
        let key = format!("{name}-{id}");
        rt.update(|_, tx| tx.settle());
        rt.frame(0.05);
        click(rt, &key)?;
        settle_write(rt)?;
        let batch = rt.state.data.histories.get(&id).context("history")?;
        assert_eq!(batch.messages.first().context("first")?.id, first, "{name}");
        Ok(())
    };
    let mut rt = start()?;
    rt.paste("Unsent");
    rt.frame(0.);
    assert!(rt.state.message_by_id(130).is_none());
    page(&mut rt, "more", 3)?;
    page(&mut rt, "more", 1)?;
    assert!(rt.find(&format!("more-{id}")).is_none());
    click(&mut rt, "edit-2")?;
    rt.paste("Revised");
    rt.frame(0.);
    click(&mut rt, "save")?;
    settle_write(&mut rt)?;
    assert!(rt.state.message_by_id(2).context("second")?.edited);
    rt.update(Studio::quit);
    drop(rt);
    let mut rt = start()?;
    click(&mut rt, "undo-2")?;
    settle_write(&mut rt)?;
    assert_eq!(rt.state.message_by_id(2).context("undone")?.version, 2);
    page(&mut rt, "newer", 3)?;
    page(&mut rt, "latest", 131)?;
    assert_eq!(rt.state.active.draft.text, "Unsent");
    assert_eq!(store.messages(id)?.len(), 258);
    Ok(())
}

#[test]
fn keyboard_button_activation_targets_its_own_pane() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 2)?;
    rt.update(|_, tx| tx.focus("pane-2/maximize", true));
    rt.frame(0.);
    rt.key(rune::KeyEvent {
        key: rune::Key::Text(" ".into()),
        mods: rune::Mods::NONE,
    });
    rt.frame(0.);
    assert!(rt.find("pane-1/prompt").is_none());
    rt.paste("Focused by keyboard");
    rt.frame(0.);
    assert_eq!(
        rt.state.pane(2).context("second pane")?.draft.text,
        "Focused by keyboard"
    );
    Ok(())
}

#[test]
fn unreadable_session_is_not_overwritten_when_closing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("desktop-1.json");
    std::fs::write(&path, b"{invalid")?;
    let mut rt = workspace(&dir, 1)?;
    rt.paste("Do not discard");
    rt.frame(0.);
    rt.update(Studio::quit);
    rt.frame(0.);
    click(&mut rt, "cancel")?;
    assert_eq!(rt.state.active.draft.text, "Do not discard");
    assert_eq!(std::fs::read(path)?, b"{invalid");
    Ok(())
}

#[test]
fn switching_threads_and_reopening_keeps_both_parked_and_new_drafts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.paste("Unsent follow-up");
    rt.frame(0.);
    click(&mut rt, "new")?;
    rt.paste("Unsent task");
    rt.frame(0.);
    rt.update(Studio::quit);
    drop(rt);
    let mut restored = open(&dir, (1100., 800.))?;
    assert_eq!(restored.state.active.draft.text, "Unsent task");
    click(&mut restored, "thread-1")?;
    assert_eq!(restored.state.active.draft.text, "Unsent follow-up");
    click(&mut restored, "new")?;
    assert_eq!(restored.state.active.draft.text, "Unsent task");
    Ok(())
}

#[test]
fn pane_background_click_routes_typing_to_that_pane() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 0)?;
    click(&mut rt, "split")?;
    click(&mut rt, "pane-1")?;
    rt.paste("Left");
    rt.frame(0.);
    click(&mut rt, "pane-2")?;
    rt.paste("Right");
    rt.frame(0.);
    assert_eq!(rt.state.pane(1).context("left")?.draft.text, "Left");
    assert_eq!(rt.state.pane(2).context("right")?.draft.text, "Right");
    Ok(())
}

#[test]
fn model_selection_in_an_unsent_pane_preserves_the_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1200., 780.))?;
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    rt.paste("Unsent question");
    rt.frame(0.);
    click(&mut rt, "models")?;
    click(&mut rt, "name")?;
    rt.paste("model-id-here");
    rt.frame(0.);
    click(&mut rt, "set-model")?;
    for _ in 0..100 {
        rt.update(|studio, tx| {
            studio.poll(0., tx);
        });
        if !rt.state.pending.write {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let id = rt.state.active.target.thread.context("thread")?;
    let store = Store::at(dir.path())?;
    assert_eq!(
        store.thread_by_id(id)?.model.as_deref(),
        Some("model-id-here")
    );
    assert!(store.messages(id)?.is_empty());
    assert_eq!(rt.state.active.draft.text, "Unsent question");
    Ok(())
}

#[test]
fn choosing_a_second_folder_keeps_the_unsent_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let folder = dir.path().canonicalize()?.to_string_lossy().into_owned();
    store.add_root(1, &folder)?;
    let mut rt = open(&dir, (1160., 780.))?;
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    rt.paste("Check both files");
    rt.frame(0.);
    click(&mut rt, "folder")?;
    click(&mut rt, "scope-1")?;
    for _ in 0..120 {
        rt.update(|studio, tx| {
            studio.poll(0., tx);
        });
        if rt.state.folder() == Some(folder.as_str()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(rt.state.working_folder(), Some(folder.as_str()));
    let thread = rt
        .state
        .active
        .target
        .thread
        .context("no active conversation")?;
    assert!(store.messages(thread)?.is_empty());
    assert_eq!(rt.state.active.draft.text, "Check both files");
    Ok(())
}

fn settle_write(rt: &mut Runtime<Studio>) -> Result<()> {
    for _ in 0..200 {
        rt.update(|studio, tx| {
            studio.poll(0., tx);
        });
        rt.frame(0.);
        if !rt.state.pending.write
            && !rt.state.pending.search
            && rt.state.pending.history == super::RequestState::Idle
            && rt.state.pending.read == super::RequestState::Idle
        {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    anyhow::bail!("Workspace change timed out")
}

#[test]
fn profile_form_tests_without_saving_then_edits_and_disables_the_same_profile() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let store = Store::at(dir.path())?;
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "settings")?;
    click(&mut rt, "add")?;
    click(&mut rt, "name")?;
    rt.paste("Local");
    rt.frame(0.);
    click(&mut rt, "field")?;
    rt.paste("cat");
    rt.frame(0.);
    click(&mut rt, "test-profile")?;
    settle_write(&mut rt)?;
    assert!(
        rt.state
            .note
            .as_deref()
            .is_some_and(|s| s.contains("returned a reply"))
    );
    assert_eq!(store.configured()?.len(), 2);
    click(&mut rt, "save")?;
    settle_write(&mut rt)?;
    click(&mut rt, "edit-Local")?;
    assert_eq!(rt.state.field.text, "cat");
    rt.update(|studio, tx| {
        studio.field = rune::TextEdit::new("wc");
        studio.editing = rune::TextEdit::new("-w");
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "save")?;
    settle_write(&mut rt)?;
    let edited = store.profiles()?.pop().context("Local")?;
    assert_eq!(edited.command, "wc");
    assert_eq!(edited.args, ["-w"]);
    click(&mut rt, "toggle-Local")?;
    settle_write(&mut rt)?;
    assert!(!store.profiles()?.contains(&edited));
    click(&mut rt, "toggle-Local")?;
    settle_write(&mut rt)?;
    assert!(store.profiles()?.contains(&edited));
    Ok(())
}

fn pump_until(rt: &mut Runtime<Studio>, condition: impl Fn(&Studio) -> bool) -> Result<()> {
    for _ in 0..900 {
        rt.update(|studio, tx| {
            studio.poll(0., tx);
        });
        rt.frame(0.);
        if condition(&rt.state) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    anyhow::bail!(
        "Timed out waiting for the desk. Last notice {:?}",
        rt.state.note
    )
}

#[test]
#[ignore = "bin/check-agents --desktop supplies a private network and four isolated Codex profiles"]
fn four_installed_agents_in_rune() -> Result<()> {
    use std::path::Path;
    anyhow::ensure!(
        std::env::current_exe()? == Path::new("/desktop-test") && Path::new("/check.py").is_file(),
        "Use bin/check-agents with --desktop"
    );
    let store = Store::open()?;
    store.save_layout(&[1, 2, 3, 4])?;
    let make = || live_runtime(&store);
    let mut rt = make();
    for n in 1..=4 {
        click(&mut rt, &format!("pane-{n}/prompt"))?;
        rt.paste(format!("task-{n}"));
        rt.frame(0.);
        click(&mut rt, &format!("pane-{n}/send"))?;
        pump_until(&mut rt, |s| s.jobs.contains_key(&n))?;
    }
    pump_until(&mut rt, |s| {
        s.jobs.len() == 4 && Path::new("/tmp/all-active").is_file()
    })?;
    let position = if std::env::var_os("OC_TEST_HISTORY").is_some() {
        Some(older_while_running(&mut rt)?)
    } else {
        None
    };
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("keep");
    rt.frame(0.);
    let (before, _) = rt.find("columns-top").context("columns")?;
    drag(&mut rt, "columns-top", 74., 0.)?;
    click(&mut rt, "pane-2/maximize")?;
    assert!(rt.find("pane-4/prompt").is_none());
    click(&mut rt, "pane-2/stop")?;
    pump_until(&mut rt, |s| s.jobs.len() == 3 && !s.jobs.contains_key(&2))?;
    assert_eq!(store.inspect(2)?.status, "stopped");
    click(&mut rt, "pane-2/maximize")?;
    click(&mut rt, "pane-2/close")?;
    assert_eq!(rt.state.jobs.len(), 3);
    std::fs::write("/tmp/closed", "")?;
    pump_until(&mut rt, |s| {
        s.jobs.is_empty() && s.pending.layout == super::RequestState::Idle
    })?;
    rt.update(Studio::quit);
    drop(rt);
    let mut rt = make();
    settle_write(&mut rt)?;
    assert_eq!(rt.state.ids(), [1, 3, 4]);
    assert_eq!(rt.state.pane(1).context("first")?.draft.text, "keep");
    let (after, _) = rt.find("columns-top").context("restored columns")?;
    assert!(after > before + 40.);
    if let Some((key, position)) = position {
        let (_, actual) = rt.scroll_offset_f64(&key).context("restored history")?;
        assert!((actual - position).abs() < 2., "{actual} from {position}");
    }
    Ok(())
}

#[test]
fn browsing_revisions_preserves_the_edit_and_never_runs_another_turn() -> Result<()> {
    let dir = tempfile::tempdir()?;
    drop(workspace(&dir, 1)?);
    let store = Store::at(dir.path())?;
    store.run(
        1,
        "Original",
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )?;
    store.edit(2, "Second")?;
    store.edit(2, "Third")?;
    let mut rt = open(&dir, (1024., 780.))?;
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "edit-2")?;
    rt.paste("Draft");
    rt.frame(0.);
    let draft = rt.state.editing.text.clone();
    assert!(draft.contains("Draft"));
    for (control, expected) in [
        ("history", "Second"),
        ("older", "Original"),
        ("newer", "Second"),
    ] {
        click(&mut rt, control)?;
        settle_write(&mut rt)?;
        assert_eq!(
            rt.state.history.as_ref().context("No revision")?.body,
            expected
        );
        assert!(rt.find("save").is_none());
    }
    click(&mut rt, "return-edit")?;
    assert_eq!(rt.state.editing.text, draft);
    click(&mut rt, "save")?;
    settle_write(&mut rt)?;
    assert_eq!(store.revision(2, 3, 1)?.body, "Third");
    assert_eq!(store.messages(1)?.len(), 2);
    Ok(())
}

#[test]
fn user_revisions_are_searchable_after_restart_and_insert_without_sending() -> Result<()> {
    let dir = tempfile::tempdir()?;
    drop(workspace(&dir, 1)?);
    let store = Store::at(dir.path())?;
    store.run(
        1,
        "First prompt",
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )?;
    let mut rt = open(&dir, (1220., 780.))?;
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "edit-1")?;
    rt.paste("Northstar");
    rt.frame(0.);
    let saved = rt.state.editing.text.clone();
    assert!(saved.contains("Northstar"));
    click(&mut rt, "save")?;
    settle_write(&mut rt)?;
    drop(rt);
    store.import_prompts(
        &(0..150)
            .map(|i| format!("Subsequent {i}"))
            .collect::<Vec<_>>(),
    )?;
    let mut rt = open(&dir, (1220., 780.))?;
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    assert!(!rt.state.data.overview.prompts.contains(&saved));
    click(&mut rt, "prompts")?;
    rt.paste("northstar");
    rt.frame(0.);
    click(&mut rt, "search")?;
    settle_write(&mut rt)?;
    click(&mut rt, "reuse-0")?;
    assert_eq!(rt.state.active.draft.text, saved);
    assert_eq!(store.messages(1)?.len(), 2);
    assert_eq!(
        store.prompts("First prompt")?.last().context("original")?,
        "First prompt"
    );
    Ok(())
}

#[test]
#[ignore = "bin/check-actionshell --desktop supplies the isolated model and project"]
fn live_actionshell_in_rune() -> Result<()> {
    use std::path::Path;
    anyhow::ensure!(
        std::env::current_exe()? == Path::new("/desktop-test")
            && Path::new("/exercise.py").is_file(),
        "Use bin/check-actionshell with --desktop"
    );
    let store = Store::open()?;
    let analysis = std::env::var_os("OC_TEST_ANALYSIS").is_some();
    let model = (!analysis).then_some("local/check");
    let id = store.thread_with_model(1, "ActionShell", None, model)?;
    store.save_layout(&[id])?;
    let state = Studio::open(Ok(store.clone()), String::new());
    let mut rt = Runtime::new(state, Studio::view, (1120., 780.), rune::Env::new(true, 1.));
    rt.frame(0.);
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    settle_write(&mut rt)?;
    if analysis {
        select_live_variant(&mut rt, &store, id)?;
    }
    click(&mut rt, "pane-1/prompt")?;
    rt.paste(
        "Use your read tool on rune.txt in this directory. Reply only with the line in the file.",
    );
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| {
        s.jobs
            .get(&id)
            .is_some_and(|job| job.output.contains("Tool read finished"))
    })?;
    pump_until(&mut rt, |s| {
        s.jobs.is_empty()
            && s.data
                .histories
                .get(&id)
                .is_some_and(|page| page.messages.len() == 2)
    })?;
    let messages = store.messages(id)?;
    let answer = messages.last().context("No reply")?;
    assert!(
        answer
            .body
            .contains(std::fs::read_to_string("rune.txt")?.trim())
    );
    assert!(!answer.body.contains('\x1b') && !answer.body.contains("Tool read"));
    assert_eq!(
        store
            .activity(id, None)?
            .first()
            .and_then(|a| a.title.as_deref()),
        Some("read")
    );
    deny_live_write(&mut rt, &store, id)
}

fn deny_live_write(rt: &mut Runtime<Studio>, store: &Store, id: i64) -> Result<()> {
    settle_write(rt)?;
    rt.rest();
    rt.frame(0.);
    anyhow::ensure!(!rt.state.busy(), "The old turn is still marked running");
    click(rt, "pane-1/prompt")?;
    rt.paste("Call the edit tool now to create rune-denied.txt containing hello. Make the tool call before replying. If declined, reply denied and stop.");
    rt.frame(0.);
    anyhow::ensure!(
        rt.state.active.draft.text.contains("rune-denied"),
        "Missing edit task"
    );
    click(rt, "pane-1/send")?;
    anyhow::ensure!(rt.state.pending.write, "The second send did not dispatch");
    pump_until(rt, |s| {
        !s.pending.write && s.jobs.get(&id).is_none_or(|j| j.permission.is_some())
    })
    .with_context(|| {
        format!(
            "waiting for a write request. Last tool output {:?}",
            rt.state.jobs.get(&id).map(|j| &j.output)
        )
    })?;
    settle_write(rt)?;
    rt.rest();
    rt.frame(0.);
    let request = store.permission(id)?.with_context(|| {
        format!(
            "no live permission. Last reply {:?}",
            store.messages(id).ok().and_then(|mut rows| rows.pop())
        )
    })?;
    assert!(request.what.contains("rune-denied.txt"));
    click(rt, &format!("decision-{id}-false"))?;
    anyhow::ensure!(
        rt.state.pending.write,
        "The permission button did not dispatch"
    );
    pump_until(rt, |s| {
        s.jobs.is_empty()
            || s.jobs
                .get(&id)
                .and_then(|j| j.permission.as_ref())
                .is_some_and(|next| next.ticket != request.ticket)
    })
    .context("waiting for the declined turn")?;
    anyhow::ensure!(
        store.permission(id)?.is_none(),
        "Received another permission request after the denial"
    );
    assert!(!std::path::Path::new("rune-denied.txt").exists());
    assert!(store.decide(id, &request.ticket, true).is_err());
    Ok(())
}

fn select_live_variant(rt: &mut Runtime<Studio>, store: &Store, id: i64) -> Result<()> {
    click(rt, "models")?;
    click(rt, "field")?;
    rt.paste("Qwen4 35B A3B (Low)");
    rt.frame(0.);
    click(rt, "search")?;
    pump_until(rt, |s| !s.pending.search)?;
    let list = rt
        .state
        .models
        .as_ref()
        .with_context(|| format!("Missing live results. {:?}", rt.state.note))?;
    assert!(list.warning.is_none());
    let entry = list
        .variants
        .first()
        .context("Missing low-effort variant")?;
    assert_eq!(
        entry.id.as_deref(),
        Some("4151e667-9456-4c94-907f-2526f9dc88af")
    );
    assert_eq!(entry.name, "Qwen4 35B A3B (Low)");
    assert!(entry.link.as_ref().context("mapping")?.saved().is_none());
    click(rt, "variant-0")?;
    assert_eq!(rt.state.variant, Some(0));
    rt.paste("local/measured");
    rt.frame(0.);
    click(rt, "set-model")?;
    settle_write(rt)?;
    assert_eq!(
        store.thread_by_id(id)?.model.as_deref(),
        Some("local/measured")
    );
    assert!(store.messages(id)?.is_empty());
    Ok(())
}

#[test]
fn a_saved_variant_fills_the_model_field_and_never_runs_a_turn() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let variant = omarchycode::Variant {
        id: Some("one".into()),
        name: "Measured".into(),
        url: "source".into(),
        measurements: std::array::from_fn(|_| "n/a".into()),
        link: None,
    };
    let list = omarchycode::Comparison {
        variants: vec![variant],
        retrieved: "yesterday".into(),
        source: "source".into(),
        version: "2".into(),
        warning: Some("Offline".into()),
    };
    let mut rt = open(&dir, (1120., 740.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    settle_write(&mut rt)?;
    rt.paste("preserved");
    rt.frame(0.);
    for saved in [false, true] {
        click(&mut rt, "models")?;
        let choices = store.model_choices(&rt.state.active.provider, list.clone())?;
        rt.update(move |s, tx| {
            s.models = Some(choices);
            tx.settle();
        });
        rt.frame(0.);
        click(&mut rt, "variant-0")?;
        if saved {
            assert_eq!(rt.state.name.text, "my-model");
            click(&mut rt, "variant-0")?;
            assert!(rt.state.variant.is_none());
        } else {
            assert_eq!(rt.state.name.text, "");
            rt.paste("my-model");
            rt.frame(0.);
            click(&mut rt, "set-model")?;
            settle_write(&mut rt)?;
            let id = rt.state.active.target.thread.context("pane")?;
            assert_eq!(store.thread_by_id(id)?.model.as_deref(), Some("my-model"));
            assert!(store.messages(id)?.is_empty());
            assert_eq!(rt.state.active.draft.text, "preserved");
            store.set_model(id, None)?;
            rt.update(|s, _| s.refresh());
            settle_write(&mut rt)?;
        }
    }
    assert_eq!(rt.state.name.text, "");
    Ok(())
}

fn live_runtime(store: &Store) -> Runtime<Studio> {
    let state = Studio::open(Ok(store.clone()), String::new());
    let mut rt = Runtime::new(state, Studio::view, (1420., 900.), rune::Env::new(true, 1.));
    rt.frame(0.);
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    rt.frame(0.);
    rt
}

fn older_while_running(rt: &mut Runtime<Studio>) -> Result<(String, f64)> {
    settle_write(rt)?;
    click(rt, "more-1")?;
    settle_write(rt)?;
    let first = rt.state.data.histories.get(&1).context("pane history")?;
    let cursor = first.before.context("older page")?;
    assert_eq!(first.messages.len(), 128);
    assert!(
        first
            .messages
            .iter()
            .all(|m| m.body.starts_with("prior-1-") && m.id < cursor)
    );
    let key = format!("thread-1/before-{cursor}");
    let (x, y) = rt.find(&key).context("scroller")?;
    let (_, bottom) = rt.scroll_offset_f64(&key).context("initial position")?;
    rt.wheel(x, y, 450.);
    for _ in 0..12 {
        rt.frame(0.05);
    }
    let (_, reading) = rt.scroll_offset_f64(&key).context("reader")?;
    assert!(reading < bottom - 10. && reading > 0.);
    rt.set_viewport((760., 580.), 1.);
    rt.frame(0.);
    assert_eq!(rt.state.jobs.len(), 4);
    assert_eq!(rt.state.ids(), [1, 2, 3, 4]);
    rt.set_viewport((1420., 900.), 1.);
    rt.frame(0.);
    assert!(rt.find("pane-4/prompt").is_some());
    Ok((key, reading))
}

#[test]
fn project_knowledge_stays_in_its_pane_and_out_of_provider_context() -> Result<()> {
    let dir = tempfile::tempdir()?;
    workspace(&dir, 2)?;
    let store = Store::at(dir.path())?;
    let mut rt = live_runtime(&store);
    settle_write(&mut rt)?;
    click(&mut rt, "pane-2/prompt")?;
    rt.paste("another draft");
    rt.frame(0.);
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("/brain run private");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| {
        s.reports
            .get(&1)
            .is_some_and(|r| r.contains("Nothing was sent"))
    })?;
    assert!(rt.find("actionshellengine-1").is_some());
    assert!(store.messages(1)?.is_empty());
    assert_eq!(store.prompts("private")?, Vec::<String>::new());
    assert_eq!(
        rt.state.pane(2).context("second pane")?.draft.text,
        "another draft"
    );
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("new task");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.is_empty() && s.reports.is_empty())?;
    let answer = store.messages(1)?.pop().context("no response")?;
    assert_eq!(answer.body, "new task");
    Ok(())
}

#[test]
fn rune_binds_the_account_id_and_tracks_the_selected_record() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let file = dir.path().join("shared.json");
    let set = |fraction: &str| {
        std::fs::write(
            &file,
            format!(
                r#"{{"accounts":[{{"id":"a","active":true,"limits":[{{"percent":1}}]}},{{"id":"b","limits":[{{"percent":{fraction}}}]}}]}}"#
            ),
        )
    };
    set("0.52")?;
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "settings")?;
    click(&mut rt, "edit-Count")?;
    click(&mut rt, "usage")?;
    rt.paste(file.to_str().context("usage file")?);
    rt.frame(0.);
    click(&mut rt, "usage-account")?;
    rt.paste("b");
    rt.frame(0.);
    click(&mut rt, "save")?;
    settle_write(&mut rt)?;
    let current = |s: &Studio| {
        s.data
            .overview
            .providers
            .iter()
            .find(|p| p.name == "Count")
            .and_then(|p| p.usage.clone())
    };
    pump_until(&mut rt, |s| {
        current(s).is_some_and(|line| line.contains("52% used"))
    })?;
    set("0.24")?;
    pump_until(&mut rt, |s| {
        current(s).is_some_and(|line| line.contains("24% used"))
    })?;
    click(&mut rt, "edit-Count")?;
    assert_eq!(
        rt.state.profile_from_form().usage_account.as_deref(),
        Some("b")
    );
    Ok(())
}

#[test]
fn crash_report_opens_unsent_repair_without_disturbing_active_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let store = Store::at(dir.path())?;
    let id = store.capture_crash(780, "/opt/private/example", "SIGABRT")?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.paste("Parent follow-up");
    rt.frame(0.);
    let thread = rt.state.active.target.thread.context("Missing thread")?;
    click(&mut rt, "inbox")?;
    settle_write(&mut rt)?;
    click(&mut rt, &format!("report-{id}"))?;
    click(&mut rt, "report-omarchy")?;
    assert!(rt.find("issue-approve").is_none());
    click(&mut rt, "issue-search")?;
    settle_write(&mut rt)?;
    assert!(
        rt.state
            .note
            .as_deref()
            .is_some_and(|n| n.contains("reproduction"))
    );
    click(&mut rt, "report-back")?;
    click(&mut rt, "report-repair")?;
    assert_eq!(rt.state.active.target.thread, None);
    assert!(rt.state.active.draft.text.contains("SIGABRT"));
    assert!(rt.state.active.draft.text.contains("PID 780"));
    assert!(!rt.state.active.draft.text.contains("/opt/private"));
    assert_eq!(
        rt.state.others.get(&1).context("Draft lost")?.draft.text,
        "Parent follow-up"
    );
    assert!(store.messages(thread)?.is_empty());
    assert!(rt.state.jobs.is_empty());
    Ok(())
}

#[test]
fn report_publication_requires_exact_fresh_review() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(root) = std::env::var_os("REPORT_FIXTURE") {
        let path = std::path::PathBuf::from(root);
        assert_eq!(
            std::env::var_os("PATH").as_ref(),
            Some(&path.clone().into_os_string())
        );
        assert_eq!(std::fs::read_to_string(path.join("gh"))?, REPORT_GH);
        return approve_fixture(&path);
    }
    let dir = tempfile::tempdir()?;
    let stub = dir.path().join("gh");
    std::fs::write(&stub, REPORT_GH)?;
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o700))?;
    let output = std::process::Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "tests::report_publication_requires_exact_fresh_review",
            "--nocapture",
        ])
        .env_clear()
        .env("HOME", dir.path())
        .env("PATH", dir.path())
        .env("REPORT_FIXTURE", dir.path())
        .output()?;
    anyhow::ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(dir.path().join("posts").exists());
    Ok(())
}

const REPORT_GH: &str = r#"#!/bin/sh
set -eu
if test "$1" = auth; then test "$2" = status && exit 0; fi
test "$1" = api && test "$2" = --hostname && test "$3" = github.com && test "$4" = --method || exit 1
case "$5:$6" in
 GET:user) if test -e "$HOME/switch"; then echo '{"login":"other"}'; else echo '{"login":"owner"}'; fi ;;
 GET:search/issues*)
    test "$7" = --jq
    if test -e "$HOME/duplicate"; then
      echo '{"incomplete_results":false,"total_count":1,"items":[{"repository_url":"https://api.github.com/repos/omacom/omarchy","number":7,"state":"closed","title":"menu: Suspected bug"}]}'
    else
      echo '{"incomplete_results":false,"total_count":0,"items":[]}'
    fi ;;
 POST:repos/*/issues)
    echo "$6" >>"$HOME/posts"
    /bin/cat >"$HOME/payload"
    test ! -e "$HOME/lost" || exit 1
    echo '{"id":500,"number":45}' ;;
 *) exit 1 ;;
esac
"#;

fn approve_fixture(root: &std::path::Path) -> Result<()> {
    use omarchycode::incidents::Destination;
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let store = Store::at(dir.path())?;
    let id = store.suggest(Destination::Omarchy, "menu")?;
    let report = store.incident(id)?;
    let prepare = || report.preview(Destination::Omarchy, &report.title(), "test");
    std::fs::write(root.join("duplicate"), "")?;
    assert!(prepare().is_err());
    std::fs::remove_file(root.join("duplicate"))?;
    let pending = prepare()?;
    std::fs::write(root.join("switch"), "")?;
    assert!(pending.approve(&store).is_err());
    std::fs::remove_file(root.join("switch"))?;
    let pending = prepare()?;
    store.suggest(Destination::Omarchy, "menu")?;
    assert!(pending.approve(&store).is_err());
    let stale = store
        .incident(id)?
        .preview(Destination::Omarchy, "menu", "test")?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "inbox")?;
    settle_write(&mut rt)?;
    click(&mut rt, &format!("report-{id}"))?;
    click(&mut rt, "report-omarchy")?;
    click(&mut rt, "edit")?;
    rt.paste("Reproduce on a clean install");
    rt.frame(0.);
    click(&mut rt, "issue-search")?;
    settle_write(&mut rt)?;
    assert!(rt.find("issue-approve").is_some(), "{:?}", rt.state.note);
    rt.update(|s, _| s.submit());
    assert!(!root.join("posts").exists());
    click(&mut rt, "issue-approve")?;
    settle_write(&mut rt)?;
    assert_eq!(store.incident(id)?.issue, Some(45));
    assert!(stale.approve(&store).is_err());
    let sent: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("payload"))?)?;
    assert_eq!(
        sent.get("title").and_then(|v| v.as_str()),
        Some("menu: Suspected bug")
    );
    assert!(
        sent.get("body")
            .and_then(|v| v.as_str())
            .is_some_and(|b| b.ends_with("Reproduce on a clean install"))
    );
    lost_delivery(root, &store)
}

fn lost_delivery(root: &std::path::Path, store: &Store) -> Result<()> {
    use omarchycode::incidents::Destination;
    std::fs::write(root.join("lost"), "")?;
    let own = store.capture_fault("Desktop", "failure", None)?;
    let prepare = || {
        store
            .incident(own)?
            .preview(Destination::Code, "failure", "test")
    };
    let retry = prepare()?;
    assert!(prepare()?.approve(store).is_err());
    assert_eq!(store.incident(own)?.status, "unconfirmed");
    assert!(retry.approve(store).is_err());
    assert_eq!(
        std::fs::read_to_string(root.join("posts"))?,
        "repos/omacom/omarchy/issues\nrepos/ParkerrDev/BooCode/issues\n"
    );
    Ok(())
}

#[test]
fn upstream_approval_is_explicit_and_covers_writing_and_pushing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let store = Store::at(dir.path())?;
    let seed = r#"import sqlite3,sys,json
with sqlite3.connect(sys.argv[1]) as db:
    assessment = dict(recommendation='adapt', change='fix', rationale='yes', risks='risk', plan='work', tests='verify')
    db.execute("INSERT INTO upstream_reviews(repo,sha,title,state,analysis,sample) VALUES(?,?,?,'ready',?,'{}')",
               ('herdrdev/herdr','a'*40,'Check edits',json.dumps(assessment)))"#;
    let status = std::process::Command::new("python3")
        .arg("-c")
        .arg(seed)
        .arg(dir.path().join("state.db"))
        .status()?;
    anyhow::ensure!(status.success(), "Cannot create review");
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "upstream")?;
    settle_write(&mut rt)?;
    click(&mut rt, "upstream-1")?;
    rt.update(|s, _| s.submit());
    assert!(
        store
            .run_port(|_| Err("Unexpected launch".into()))?
            .is_none()
    );
    click(&mut rt, "review-port")?;
    settle_write(&mut rt)?;
    assert_eq!(store.run_port(|_| Ok("c".repeat(40)))?, Some(1));
    assert!(
        store
            .run_port(|_| Err("Unexpected retry".into()))?
            .is_none()
    );
    click(&mut rt, "reviews-refresh")?;
    settle_write(&mut rt)?;
    click(&mut rt, "upstream-1")?;
    assert!(rt.find("review-port").is_none());
    Ok(())
}

#[test]
fn edit_branch_retry_and_return_keep_the_original_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    drop(workspace(&dir, 1)?);
    let store = Store::at(dir.path())?;
    let cancel = std::sync::atomic::AtomicBool::new(false);
    store.run(1, "Hello", &cancel, |_| {})?;
    let mut rt = open(&dir, (1280., 780.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.paste("Draft");
    rt.frame(0.);
    click(&mut rt, "edit-2")?;
    rt.paste(" alternate");
    rt.frame(0.);
    click(&mut rt, "fork")?;
    settle_write(&mut rt)?;
    assert_eq!(rt.state.active.target.thread, Some(2));
    assert!(
        store
            .messages(2)?
            .pop()
            .context("reply")?
            .body
            .contains("alternate")
    );
    assert_eq!(store.messages(1)?.pop().context("original")?.body, "Hello");
    click(&mut rt, "undo-4")?;
    settle_write(&mut rt)?;
    click(&mut rt, "redo-4")?;
    settle_write(&mut rt)?;
    assert!(
        store
            .messages(2)?
            .pop()
            .context("redo")?
            .body
            .contains("alternate")
    );
    click(&mut rt, "edit-4")?;
    click(&mut rt, "resend")?;
    pump_until(&mut rt, |s| {
        s.active.target.thread == Some(3)
            && s.jobs.is_empty()
            && !s.pending.write
            && s.data
                .histories
                .get(&3)
                .is_some_and(|h| h.messages.len() == 2)
    })?;
    assert_eq!(
        store.messages(3)?.pop().context("regenerated")?.body,
        "Hello"
    );
    click(&mut rt, "tree-3")?;
    settle_write(&mut rt)?;
    click(&mut rt, "branch-1")?;
    assert_eq!(rt.state.active.target.thread, Some(1));
    assert_eq!(rt.state.active.draft.text, "Draft");
    Ok(())
}

#[test]
fn settings_search_restores_appearance_and_leaves_both_drafts_intact() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 2)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    for (key, draft) in [("pane-1/prompt", "First"), ("pane-2/prompt", "Second")] {
        click(&mut rt, key)?;
        rt.paste(draft);
        rt.frame(0.);
    }
    click(&mut rt, "settings")?;
    click(&mut rt, "settings-filter")?;
    rt.paste("black");
    rt.frame(0.);
    assert!(rt.find("add").is_none());
    click(&mut rt, "theme-black")?;
    settle_write(&mut rt)?;
    click(&mut rt, "large-body")?;
    click(&mut rt, "wide-body")?;
    click(&mut rt, "clear-filter-field")?;
    click(&mut rt, "category-4")?;
    click(&mut rt, "compact-rows")?;
    click(&mut rt, "close-panel")?;
    rt.state.save_workspace()?;
    drop(rt);
    let rt = open(&dir, (1420., 900.))?;
    assert_eq!(rt.state.data.settings.theme, "black");
    assert!(rt.state.display.chat.large && rt.state.display.compact);
    assert!(rt.state.column_width() > 1420.);
    assert_eq!(rt.state.active.number, 2);
    assert_eq!(rt.state.active.draft.text, "Second");
    assert_eq!(rt.state.pane(1).context("other pane")?.draft.text, "First");
    Ok(())
}

#[test]
fn recent_order_bypasses_saved_project_folds() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let target = rt.state.active.target;
    let thread = format!("thread-{}", target.thread.context("active")?);
    click(&mut rt, &format!("fold-{}", target.project))?;
    assert!(rt.find(&thread).is_none());
    click(&mut rt, "recent-order")?;
    assert!(rt.find(&thread).is_some());
    rt.state.save_workspace()?;
    drop(rt);
    let mut rt = open(&dir, (1420., 900.))?;
    assert!(rt.find(&thread).is_some());
    click(&mut rt, "project-order")?;
    assert!(rt.find(&thread).is_none());
    assert_eq!(rt.state.active.target, target);
    Ok(())
}

#[test]
fn narrow_settings_can_cancel_an_edit_and_select_a_default_for_new_threads() -> Result<()> {
    let dir = tempfile::tempdir()?;
    drop(workspace(&dir, 0)?);
    let mut rt = open(&dir, (680., 640.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "settings-bar")?;
    click(&mut rt, "edit-Count")?;
    click(&mut rt, "field")?;
    rt.paste(" changed");
    rt.frame(0.);
    click(&mut rt, "close-panel")?;
    click(&mut rt, "default-Count")?;
    settle_write(&mut rt)?;
    click(&mut rt, "close-panel")?;
    assert_eq!(rt.state.active.provider, "Count");
    assert!(
        rt.state
            .data
            .profiles
            .iter()
            .any(|p| p.name == "Count" && p.command == "wc")
    );
    click(&mut rt, "pane-1/providers")?;
    click(&mut rt, "choose-Echo")?;
    assert_eq!(rt.state.active.provider, "Echo");
    assert_eq!(rt.state.data.settings.provider.as_deref(), Some("Count"));
    Ok(())
}

#[test]
fn command_send_keeps_plain_enter_in_the_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "settings")?;
    click(&mut rt, "category-0")?;
    click(&mut rt, "command-send")?;
    click(&mut rt, "close-panel")?;
    rt.paste("one");
    rt.frame(0.);
    rt.key(rune::KeyEvent {
        key: rune::Key::Enter,
        mods: rune::Mods::NONE,
    });
    rt.paste("two");
    rt.frame(0.);
    assert_eq!(rt.state.active.draft.text, "one\ntwo");
    let id = rt.state.active.target.thread.context("active")?;
    assert!(Store::at(dir.path())?.messages(id)?.is_empty());
    rt.key(rune::KeyEvent {
        key: rune::Key::Enter,
        mods: rune::Mods::CMD,
    });
    rt.frame(0.);
    pump_until(&mut rt, |s| {
        s.data
            .histories
            .get(&id)
            .is_some_and(|h| h.messages.len() == 2)
    })?;
    let store = Store::at(dir.path())?;
    assert_eq!(
        store.messages(id)?.first().context("prompt")?.body,
        "one\ntwo"
    );
    Ok(())
}

#[test]
fn recent_models_stay_with_their_account_and_apply_to_the_correct_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let codex = store.thread(1, "Codex", None)?;
    let claude = store.thread(1, "Claude", None)?;
    store.set_model(codex, Some("model-for-codex"))?;
    store.set_model(claude, Some("model-for-claude"))?;
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.paste("First");
    rt.frame(0.);
    click(&mut rt, "split")?;
    rt.paste("Second");
    rt.frame(0.);
    click(&mut rt, "pane-2/providers")?;
    assert!(rt.find(&format!("model-{claude}")).is_none());
    click(&mut rt, "picker-filter")?;
    rt.paste("model-for");
    rt.frame(0.);
    assert!(rt.find("choose-Codex").is_none());
    click(&mut rt, &format!("model-{codex}"))?;
    settle_write(&mut rt)?;
    let id = rt
        .state
        .active
        .target
        .thread
        .context("second draft thread")?;
    assert_ne!(id, codex);
    assert_eq!(
        store.thread_by_id(id)?.model.as_deref(),
        Some("model-for-codex")
    );
    assert!(store.messages(id)?.is_empty());
    assert_eq!(rt.state.active.draft.text, "Second");
    assert_eq!(rt.state.pane(1).context("first")?.draft.text, "First");
    Ok(())
}

#[test]
fn disabling_the_default_keeps_theme_changes_available() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 0)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "settings")?;
    click(&mut rt, "default-Count")?;
    settle_write(&mut rt)?;
    click(&mut rt, "toggle-Count")?;
    settle_write(&mut rt)?;
    assert_eq!(rt.state.active.provider, "Echo");
    click(&mut rt, "category-1")?;
    click(&mut rt, "theme-light")?;
    settle_write(&mut rt)?;
    let saved = Store::at(dir.path())?.settings()?;
    assert_eq!(saved.theme, "light");
    assert_eq!(saved.provider, None);
    Ok(())
}

#[test]
fn workspace_details_ignore_a_late_result_from_another_folder() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.paste("Keep this draft");
    rt.frame(0.);
    click(&mut rt, "inspector")?;
    let id = rt.state.active.target.project;
    rt.update(|s, tx| {
        s.update_review(id, Some("/other".into()), "other branch".into());
        tx.settle();
    });
    assert!(rt.state.review.is_none());
    rt.update(|s, tx| {
        s.update_review(id, None, "current".into());
        tx.settle();
    });
    rt.frame(0.);
    assert!(rt.state.review_matches());
    click(&mut rt, "inspector-diff")?;
    assert_eq!(rt.state.panel, Some(super::Panel::Changes));
    click(&mut rt, "close-panel")?;
    assert!(rt.find("inspector-term").is_some());
    assert_eq!(rt.state.active.draft.text, "Keep this draft");
    Ok(())
}
