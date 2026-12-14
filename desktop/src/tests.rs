use super::{
    Store, Studio,
    check::{click, open, open_models},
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
    for _ in 0..500 {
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

pub(crate) fn pump_until(
    rt: &mut Runtime<Studio>,
    condition: impl Fn(&Studio) -> bool,
) -> Result<()> {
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

fn start_four_agents(rt: &mut Runtime<Studio>) -> Result<()> {
    for n in 1..=4 {
        click(rt, &format!("pane-{n}/prompt"))?;
        if n == 2 {
            rt.state.attach_files(vec!["/tmp/review.png".into()]);
            pump_until(rt, |s| !s.pending.write)?;
            assert_eq!(rt.state.active.files.len(), 1, "{:?}", rt.state.note);
            std::fs::remove_file("/tmp/review.png")?;
        }
        rt.paste(format!("task-{n}"));
        rt.frame(0.);
        rt.try_click(&format!("pane-{n}/send"))?;
        assert!(
            rt.state.pending.write,
            "{:?} {:?}",
            rt.state.note, rt.state.active.draft.text
        );
        pump_until(rt, |s| s.jobs.contains_key(&n))?;
    }
    Ok(())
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
    start_four_agents(&mut rt)?;
    pump_until(&mut rt, |s| {
        s.jobs.len() == 4 && Path::new("/tmp/all-active").is_file()
    })?;
    running_tool(&mut rt)?;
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
    saved_tool(&mut rt, &store)?;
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
    installed_organizer(&mut rt, &store)
}

fn running_tool(rt: &mut Runtime<Studio>) -> Result<()> {
    use omarchycode::ToolState;
    pump_until(rt, |s| {
        s.jobs.get(&3).is_some_and(|j| {
            j.live
                .tools
                .front()
                .is_some_and(|t| t.state == ToolState::Running)
        })
    })?;
    assert!(rt.find("active-tool-3").is_some());
    assert!(rt.find("active-tool-2").is_none());
    click(rt, "working-tools-3")?;
    assert!(rt.find("live-tools-3-0").is_some());
    std::fs::write("/project/checked", "")?;
    pump_until(rt, |s| {
        s.jobs.get(&3).is_some_and(|j| {
            j.live
                .tools
                .front()
                .is_some_and(|t| t.state != ToolState::Running)
        })
    })?;
    let live = &rt.state.jobs.get(&3).context("third job")?.live;
    assert_eq!(live.tools.len(), 1);
    let call = live.tools.front().context("finished shell call")?;
    assert_eq!(call.state, ToolState::Completed, "{call:?}");
    assert!(call.elapsed_ms.is_some());
    assert!(rt.find("live-tools-3-0").is_some());
    assert!(rt.find("live-tools-3-1").is_none());
    Ok(())
}

fn saved_tool(rt: &mut Runtime<Studio>, store: &Store) -> Result<()> {
    let (page, _) = store.desktop_page(3, None)?;
    let reply = page.last().context("third reply")?;
    let work = reply.work.as_ref().context("third turn")?;
    assert_eq!((work.tools, work.issues), (1, 0));
    let calls = store.reply_tools(3, &work.turn)?;
    let [tool] = calls.as_slice() else {
        anyhow::bail!("Wrong persisted calls {calls:?}")
    };
    assert_eq!(tool.detail, "Exit 0");
    assert!(!reply.body.contains("synthetic-private-result"));
    pump_until(rt, |s| s.work.ready(reply.id))?;
    assert!(rt.find(&format!("calls-{}-0", reply.id)).is_some());
    click(rt, &format!("tools-{}", reply.id))?;
    assert!(rt.find(&format!("calls-{}", reply.id)).is_none());
    Ok(())
}

fn installed_organizer(rt: &mut Runtime<Studio>, store: &Store) -> Result<()> {
    click(rt, "pane-1/prompt")?;
    let start = std::time::Instant::now();
    click(rt, "organize")?;
    settle_write(rt)?;
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    let elapsed = start.elapsed().as_micros();
    assert!(rt.state.active.organizing(), "{:?}", rt.state.note);
    assert_eq!(rt.presented_focus_key(), Some("pane-1/prompt"));
    let id = rt.state.active.target.thread.context("organizer")?;
    let t = store.thread_by_id(id)?;
    assert_eq!(t.provider, "Profile1");
    assert_eq!(t.model.as_deref(), Some("fixture-1"));
    assert!(store.messages(id)?.is_empty() && rt.state.jobs.is_empty());
    std::fs::write("/tmp/organize-us", elapsed.to_string())?;
    click(rt, "pane-1/send")?;
    pump_until(rt, |s| !s.pending.write && s.jobs.is_empty())?;
    let reply = store.messages(id)?.pop().context("missing response")?;
    assert!(reply.organization, "{:?} {}", rt.state.note, reply.body);
    let plan = Store::open()?.organization_plan(id, reply.id)?;
    assert_eq!(plan.len(), 4);
    assert!(plan.iter().all(|p| p.group == "Workspace"));
    assert!(store.groups()?.is_empty());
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
#[ignore = "bin/check-brainshell --desktop supplies the isolated model and project"]
fn live_brainshell_in_rune() -> Result<()> {
    use std::path::Path;
    anyhow::ensure!(
        std::env::current_exe()? == Path::new("/desktop-test")
            && Path::new("/exercise.py").is_file(),
        "Use bin/check-brainshell with --desktop"
    );
    let store = Store::open()?;
    let analysis = std::env::var_os("OC_TEST_ANALYSIS").is_some();
    let model = (!analysis).then_some("local/check");
    let id = store.thread_with_model(1, "Brainshell", None, model)?;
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
        s.jobs.get(&id).is_some_and(|job| {
            job.live
                .tools
                .iter()
                .any(|tool| tool.name == "read" && tool.state == omarchycode::ToolState::Completed)
        })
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
    check_saved_tool(&mut rt, answer.id)?;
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
    deny_live_write(&mut rt, &store, id)?;
    local_skill_preview(&mut rt, &store, id)
}

fn check_saved_tool(rt: &mut Runtime<Studio>, id: i64) -> Result<()> {
    let key = format!("tools-{id}");
    click(rt, &key)?;
    pump_until(rt, |s| s.work.has_read(id))?;
    assert!(rt.find(&format!("calls-{id}-0")).is_some());
    click(rt, &key)?;
    assert!(rt.find(&format!("calls-{id}")).is_none());
    Ok(())
}

fn local_skill_preview(rt: &mut Runtime<Studio>, store: &Store, source: i64) -> Result<()> {
    settle_write(rt)?;
    click(rt, "organize")?;
    settle_write(rt)?;
    rt.rest();
    rt.frame(0.);
    let thread = rt.state.active.target.thread.context("missing organizer")?;
    assert_ne!(thread, source);
    assert_eq!(
        store.thread_by_id(thread)?.model,
        store.thread_by_id(source)?.model
    );
    assert_eq!(rt.state.active.draft.text, omarchycode::organize::DRAFT);
    assert!(store.messages(thread)?.is_empty());
    click(rt, "pane-1/send")?;
    pump_until(rt, |s| !s.pending.write && s.jobs.is_empty())?;
    let reply = store
        .messages(thread)?
        .pop()
        .context("no organization response")?;
    assert!(reply.organization, "{}", reply.body);
    let plan = store.organization_plan(thread, reply.id)?;
    assert!(plan.iter().any(|p| p.id == source));
    assert!(store.groups()?.is_empty());
    Ok(())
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
            rt.state.jobs.get(&id).map(|j| &j.live.reply)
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
    assert!(rt.state.pending.benchmark.is_some() || rt.state.models.is_some());
    pump_until(rt, |s| s.pending.benchmark.is_none())?;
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
    // The network result arrives on a zero-time poll. Present the new rows before hit testing.
    let first_frame = rt.find("variant-0");
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    let row = rt.find("variant-0");
    click(rt, "variant-0")?;
    assert_eq!(
        rt.state.variant,
        Some(0),
        "row {first_frame:?} to {row:?}, panel {:?}, notice {:?}",
        rt.state.panel,
        rt.state.note
    );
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
        tasks: [None; 2],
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

pub(crate) fn live_runtime(store: &Store) -> Runtime<Studio> {
    let state = Studio::open(Ok(store.clone()), String::new());
    let mut rt = Runtime::new(state, Studio::view, (1420., 900.), rune::Env::new(true, 1.));
    rt.frame(0.);
    rt.update(|studio, _| studio.setup(std::sync::Arc::new(|| {})));
    rt.frame(0.);
    rt
}

fn find_while_running(rt: &mut Runtime<Studio>, number: u16) -> Result<u128> {
    let query = format!("prior-4-{number:04}");
    let latest = rt.state.data.histories.get(&4).context("fourth page")?;
    assert!(latest.before.is_none());
    assert!(latest.messages.iter().all(|m| m.body != query));
    click(rt, "pane-4/prompt")?;
    click(rt, "find-in-thread")?;
    let pasted = query.clone();
    let start = std::time::Instant::now();
    rt.paste(pasted);
    rt.frame(0.);
    assert_eq!(rt.presented_focus_key(), Some("thread-query"));
    assert_eq!(rt.state.active.target.thread, Some(4));
    let visible = |s: &Studio| {
        s.data
            .histories
            .get(&4)
            .and_then(|page| page.messages.iter().find(|m| m.body == query))
            .is_some_and(|m| {
                s.reading
                    .get(&4)
                    .is_some_and(|r| r.map.visible.contains(&m.id))
            })
    };
    for _ in 0..480 {
        rt.update(|s, tx| {
            s.poll(0., tx);
        });
        rt.frame(0.016);
        if visible(&rt.state) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(visible(&rt.state), "The selected hit never became visible");
    let elapsed = start.elapsed().as_micros();
    assert_eq!(rt.state.jobs.len(), 4);
    assert_eq!(rt.presented_focus_key(), Some("thread-query"));
    click(rt, "find-close")?;
    click(rt, "latest-4")?;
    settle_write(rt)?;
    Ok(elapsed)
}

fn history_samples(rt: &mut Runtime<Studio>) -> Result<()> {
    let warmup = find_while_running(rt, 11)?;
    std::fs::write("/tmp/find-us", warmup.to_string())?;
    if std::env::var_os("OC_HISTORY_SAMPLES").is_some() {
        let mut samples = Vec::with_capacity(20);
        for number in [
            3607, 88, 1933, 1257, 2713, 683, 3950, 2375, 1609, 489, 3014, 148, 2044, 1363, 2549,
            808, 3421, 1792, 970, 3237,
        ] {
            samples.push((number, find_while_running(rt, number)?));
        }
        std::fs::write("/tmp/history-us", serde_json::to_vec(&samples)?)?;
    }
    Ok(())
}

fn older_while_running(rt: &mut Runtime<Studio>) -> Result<(String, f64)> {
    settle_write(rt)?;
    history_samples(rt)?;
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
    assert!(rt.find("pbrain-1").is_some());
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
    assert!(rt.find("usage").is_none(), "optional fields start folded");
    click(&mut rt, "profile-more")?;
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
    assert!(rt.find("usage").is_some(), "saved usage opens the fields");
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
    settle_write(&mut rt)?;
    assert_eq!(
        rt.state.panel, None,
        "no window between the click and the draft"
    );
    assert_eq!(rt.state.active.target.thread, None);
    let draft = &rt.state.active.draft.text;
    assert!(draft.starts_with("A process crashed on this Omarchy machine and I want to know why."));
    assert!(draft.contains("  PID:      780\n"));
    assert!(draft.contains("  signal:   SIGABRT\n"));
    assert!(draft.contains("Use the omarchy-diagnose-crash skill"));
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
        "repos/omacom/omarchy/issues\nrepos/ParkerrDev/pBrainCode/issues\n"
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
    click(&mut rt, "category-workspace")?;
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
    open_models(&mut rt, 1)?;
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
    click(&mut rt, "category-general")?;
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
    open_models(&mut rt, 2)?;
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
    click(&mut rt, "category-appearance")?;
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

#[test]
fn choosing_effort_and_favoriting_survives_a_window_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let mut rt = open(&dir, (1080., 740.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    pump_until(&mut rt, |s| s.selector.available.contains_key("Claude"))?;
    rt.paste("Unsent draft");
    rt.frame(0.);
    open_models(&mut rt, 1)?;
    click(&mut rt, "tab-Claude")?;
    click(&mut rt, "star-pick-Claude-claude-sonnet-5-5")?;
    click(&mut rt, "pick-Claude-claude-sonnet-5-5")?;
    click(&mut rt, "effort-3")?;
    click(&mut rt, "apply-pick")?;
    settle_write(&mut rt)?;
    let id = rt.state.active.target.thread.context("thread")?;
    assert_eq!(rt.state.active.provider, "Claude");
    let row = store.thread_by_id(id)?;
    assert_eq!(row.effort.as_deref(), Some("high"));
    assert_eq!(row.model.as_deref(), Some("claude-sonnet-5-5"));
    assert_eq!(rt.state.active.draft.text, "Unsent draft");
    assert!(store.messages(id)?.is_empty());
    rt.state.save_workspace()?;
    drop(rt);
    let mut rt = open(&dir, (1080., 740.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    pump_until(&mut rt, |s| s.selector.available.contains_key("Claude"))?;
    open_models(&mut rt, 1)?;
    assert!(rt.find("pick-Claude-claude-sonnet-5-5").is_some());
    assert!(rt.find("pick-Claude-claude-opus-5-5").is_none());
    assert_eq!(rt.state.active.draft.text, "Unsent draft");
    Ok(())
}

#[test]
fn search_and_enter_select_the_model_without_submitting_a_prompt() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (780., 590.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    pump_until(&mut rt, |s| s.selector.available.contains_key("Claude"))?;
    open_models(&mut rt, 1)?;
    rt.paste("Claude opus");
    rt.frame(0.);
    assert!(rt.find("pick-Claude-claude-opus-5-5").is_some());
    for key in [rune::Key::Right, rune::Key::Down, rune::Key::Enter] {
        rt.key(rune::KeyEvent {
            key,
            mods: rune::Mods::NONE,
        });
        rt.frame(0.);
    }
    settle_write(&mut rt)?;
    let id = rt
        .state
        .active
        .target
        .thread
        .context("keyboard selection")?;
    let store = Store::at(dir.path())?;
    assert_eq!(
        store.thread_by_id(id)?.model.as_deref(),
        Some("claude-opus-5-5")
    );
    assert_eq!(store.thread_by_id(id)?.effort.as_deref(), Some("low"));
    assert!(store.messages(id)?.is_empty());
    Ok(())
}

#[test]
fn first_run_local_path_returns_to_the_original_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (540., 420.))?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Draft");
    rt.frame(0.);
    assert_eq!(rt.state.active.draft.text, "Draft");
    rt.update(|s, tx| {
        s.show(super::Panel::Welcome, tx);
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "account-Codex")?;
    assert!(rt.find("device-code").is_some());
    click(&mut rt, "accounts-back")?;
    click(&mut rt, "skip-setup")?;
    assert!(rt.state.panel.is_none());
    assert_eq!(rt.state.active.draft.text, "Draft");
    // Interrupt the app before the normal quit handler gets a chance to save.
    assert!(dir.path().join("desktop-1.json").is_file());
    drop(rt);
    let reopened = open(&dir, (540., 420.))?;
    assert_eq!(reopened.state.active.draft.text, "Draft");
    assert!(reopened.state.data.overview.threads.is_empty());
    Ok(())
}

#[test]
fn account_form_can_be_cancelled_without_creating_a_profile_or_losing_the_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1050., 735.))?;
    rt.paste("Another draft");
    rt.frame(0.);
    click(&mut rt, "settings")?;
    click(&mut rt, "category-accounts")?;
    click(&mut rt, "new-Claude")?;
    rt.paste("Research");
    rt.frame(0.);
    assert_eq!(rt.state.name.text, "Research");
    click(&mut rt, "cancel-account")?;
    assert!(rt.find("account-Claude").is_some());
    click(&mut rt, "new-Codex")?;
    assert_eq!(rt.state.name.text, "");
    click(&mut rt, "cancel-account")?;
    click(&mut rt, "close-panel")?;
    assert_eq!(rt.state.active.draft.text, "Another draft");
    assert!(!dir.path().join("providers.json").exists());
    Ok(())
}

#[test]
fn action_inspection_ignores_stale_revisions_and_other_projects() -> Result<()> {
    use super::actions::Response;
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 0)?;
    rt.update(|s, _| {
        s.library.inspection = Some((7, None));
        s.action_result(Response::Evidence(1, 7, "previous project".into()));
        s.action_result(Response::Evidence(0, 6, "other revision".into()));
        assert_eq!(s.library.inspection, Some((7, None)));
        s.action_result(Response::Evidence(0, 7, "current".into()));
        assert_eq!(s.library.inspection, Some((7, Some("current".into()))));
        s.inspect_evidence(7);
        assert!(s.library.inspection.is_none());
    });
    Ok(())
}

#[test]
fn picker_shortcuts_follow_visible_rows_and_keep_focus_in_the_active_pane() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1030., 770.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    pump_until(&mut rt, |s| s.selector.available.contains_key("Claude"))?;
    rt.paste("Unsent");
    rt.frame(0.);
    let before = rt.state.active.number;
    open_models(&mut rt, 1)?;
    let cmd = rune::Mods {
        cmd: true,
        ..rune::Mods::NONE
    };
    rt.key(rune::KeyEvent {
        key: rune::Key::Down,
        mods: rune::Mods { shift: true, ..cmd },
    });
    rt.frame(0.);
    assert!(rt.find("pick-Claude-claude-opus-5-5").is_some());
    rt.paste("sonnet");
    rt.frame(0.);
    assert!(rt.find("pick-Claude-claude-opus-5-5").is_none());
    assert!(rt.find("picker-account").is_some());
    for digit in ['9', '1'] {
        rt.key(rune::KeyEvent {
            key: rune::Key::Command(digit),
            mods: cmd,
        });
        rt.frame(0.);
    }
    settle_write(&mut rt)?;
    let id = rt.state.active.target.thread.context("selected thread")?;
    let store = Store::at(dir.path())?;
    assert_eq!(
        store.thread_by_id(id)?.model.as_deref(),
        Some("claude-sonnet-5-5")
    );
    assert!(store.messages(id)?.is_empty());
    assert_eq!(rt.state.active.number, before);
    assert_eq!(rt.state.active.draft.text, "Unsent");
    Ok(())
}

#[test]
fn attachments_return_to_their_own_pane_and_can_be_reused() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 2)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "pane-2/prompt")?;
    let id = rt.state.active.target.thread.context("no thread")?;
    let path = dir.path().join("check.txt");
    std::fs::write(&path, "example")?;
    rt.state.attach_files(vec![path.clone()]);
    settle_write(&mut rt)?;
    std::fs::remove_file(path)?;
    assert!(rt.find("pane-2/remove-0").is_some());
    assert!(rt.find("pane-1/remove-0").is_none());
    drop(rt);
    let mut rt = open(&dir, (1220., 790.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    assert!(rt.find("pane-2/remove-0").is_some());
    click(&mut rt, "pane-2/send")?;
    pump_until(&mut rt, |s| {
        !s.pending.write
            && s.jobs.is_empty()
            && s.data
                .histories
                .get(&id)
                .is_some_and(|h| h.messages.len() == 2)
    })?;
    let store = Store::at(dir.path())?;
    let message = store.messages(id)?.first().context("user")?.id;
    let file = store.attachments(message)?.pop().context("attachment")?;
    assert!(rt.find(&format!("save-{}", file.id)).is_some());
    assert!(rt.find("pane-2/remove-0").is_none());
    click(&mut rt, &format!("reuse-{}", file.id))?;
    settle_write(&mut rt)?;
    assert_eq!(
        rt.state.active.files.first().context("reattached")?.name,
        "check.txt"
    );
    rt.try_click("pane-2/remove-0")?;
    settle_write(&mut rt)?;
    assert_eq!(rt.state.active.files.len(), 0);
    assert_eq!(store.attachments(message)?.len(), 1);
    Ok(())
}

#[test]
fn migrated_favorites_work_offline_and_local_edits_survive_a_restart() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()?;
    let store = Store::at(dir.path())?;
    let source = dir.path().join("old");
    std::fs::create_dir(&source)?;
    let path = source.join("statev2.sqlite");
    let prefs = serde_json::json!({
        "favorites":[{"provider":"claudeAgent","model":"unlisted-model"}],
        "providerInstances":{"opencode":{"config":{"customModels":[{"slug":"lab/new"}]}}}
    });
    std::fs::write(source.join("settings.json"), serde_json::to_vec(&prefs)?)?;
    let setup=std::process::Command::new("python3").arg("-c").arg(
        "import sqlite3,sys;sqlite3.connect(sys.argv[1]).executescript('CREATE TABLE projection_projects(project_id,title,workspace_root,deleted_at);CREATE TABLE orchestration_v2_projection_threads(thread_id,project_id,title,default_provider,created_at,deleted_at);')").arg(&path).status()?;
    assert!(setup.success());
    store.migrate_with_preferences(&path, false, true)?;
    let mut rt = open(&dir, (1000., 790.))?;
    let key = ("Claude".to_owned(), "unlisted-model".to_owned());
    let claude = store
        .configured()?
        .into_iter()
        .find(|p| p.name == "Claude")
        .context("claude")?;
    assert!(rt.state.catalog_for(&claude).iter().any(|c| c.key() == key));
    assert!(
        rt.state
            .prefs
            .custom
            .contains(&("OpenCode".to_owned(), "lab/new".to_owned()))
    );
    rt.update(|s, tx| {
        s.handle_pick(
            super::picker::Input::Favorite(key.0.clone(), key.1.clone()),
            tx,
        );
    });
    assert!(!rt.state.prefs.favorites.contains(&key));
    rt.state.save_workspace()?;
    drop(rt);
    let restored = open(&dir, (1000., 790.))?;
    assert!(!restored.state.prefs.favorites.contains(&key));
    Ok(())
}

#[test]
fn archived_agent_links_navigate_without_launching_or_losing_drafts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 2)?;
    let app = Store::at(dir.path())?;
    let db = dir.path().join("state.db");
    let setup = std::process::Command::new("python3")
        .arg("-c")
        .arg(
            r#"import sqlite3,sys
with sqlite3.connect(sys.argv[1]) as db:
    db.execute("INSERT INTO t3_work VALUES(1,1,'plan1','plan','active','Check tests',NULL,NULL)")
    db.execute("INSERT INTO t3_work VALUES(2,1,'agent1','agent','completed','Inspect tests',2,NULL)")"#,
        )
        .arg(db)
        .status()?;
    assert!(setup.success());
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.paste("Hold this draft");
    rt.frame(0.);
    click(&mut rt, "tree-1")?;
    settle_write(&mut rt)?;
    assert!(rt.find("past-1").is_some());
    click(&mut rt, "past-2")?;
    assert_eq!(rt.state.active.target.thread, Some(2));
    click(&mut rt, "tree-2")?;
    settle_write(&mut rt)?;
    assert!(rt.find("past-1").is_none());
    click(&mut rt, "past-2")?;
    assert_eq!(rt.state.active.target.thread, Some(1));
    assert_eq!(rt.state.active.draft.text, "Hold this draft");
    assert!(rt.state.jobs.is_empty());
    assert!(app.messages(1)?.is_empty() && app.messages(2)?.is_empty());
    Ok(())
}

#[test]
fn unreadable_import_preferences_do_not_block_session_recovery() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Still writing");
    rt.frame(0.);
    assert_eq!(rt.state.active.draft.text, "Still writing");
    rt.state.save_workspace()?;
    drop(rt);
    let status = std::process::Command::new("python3")
        .arg("-c")
        .arg("import sys,sqlite3;db=sqlite3.connect(sys.argv[1]);db.execute(\"INSERT INTO t3_configuration VALUES(1,'invalid','{}')\");db.commit()")
        .arg(dir.path().join("state.db")).status()?;
    assert!(status.success());
    let restored = open(&dir, (1040., 790.))?;
    assert_eq!(restored.state.active.draft.text, "Still writing");
    assert!(restored.state.session.is_some());
    Ok(())
}

#[test]
fn picking_the_current_offline_model_retains_saved_effort() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let id = store.configure_model(
        omarchycode::Target::blank(1),
        "Claude",
        Some("offline-check"),
        Some("high"),
    )?;
    store.save_layout(&[id])?;
    let mut rt = open(&dir, (1040., 790.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    open_models(&mut rt, 1)?;
    rt.paste("offline-check");
    rt.frame(0.);
    rt.key(rune::KeyEvent {
        key: rune::Key::Enter,
        mods: rune::Mods::NONE,
    });
    rt.frame(0.);
    settle_write(&mut rt)?;
    assert!(rt.state.panel.is_none());
    assert_eq!(store.thread_by_id(id)?.effort.as_deref(), Some("high"));
    Ok(())
}

#[test]
fn paired_preference_updates_preserve_drafts_and_resist_stale_refreshes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    settle_write(&mut rt)?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Private window draft");
    rt.frame(0.);
    let stale = rt.state.data.clone();
    let store = Store::at(dir.path())?;
    let mut peer = store.interface()?;
    peer.value.chat.large = true;
    peer.value
        .models
        .favorites
        .insert(("Claude".into(), "offline".into()));
    store.save_interface(peer.revision, &peer.value)?;
    pump_until(&mut rt, |s| s.display.chat.large)?;
    assert!(
        rt.state
            .prefs
            .favorites
            .contains(&("Claude".into(), "offline".into()))
    );
    rt.state.loaded(Ok(Box::new(stale)));
    assert!(rt.state.display.chat.large);
    assert_eq!(rt.state.active.draft.text, "Private window draft");
    assert_eq!(store.prompts("")?, Vec::<String>::new());
    Ok(())
}

async fn paired_gateway(
    store: &Store,
) -> Result<(
    std::path::PathBuf,
    tokio::task::JoinHandle<std::io::Result<()>>,
)> {
    use omarchycode_remote::{Command, router};
    use std::{fs, os::unix::fs::PermissionsExt};
    let root = store.directory();
    let key = root.join("key");
    fs::write(&key, "b".repeat(64))?;
    fs::set_permissions(&key, fs::Permissions::from_mode(0o600))?;
    fs::write(root.join("sync-id"), [2u8; 16])?;
    let Command::Serve(access) =
        Command::parse([key.into_os_string(), "--sync".into()].into_iter())?
    else {
        anyhow::bail!("expected serve command")
    };
    let gateway = router(store.clone(), access, std::sync::Arc::default());
    let socket = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let profile = root.join("remote.json");
    let data = serde_json::json!({
        "scope":"sync","workspace":"02".repeat(16),"secret":"b".repeat(64),
        "local":format!("http://{}",socket.local_addr()?)
    });
    fs::write(&profile, serde_json::to_vec(&data)?)?;
    fs::set_permissions(&profile, fs::Permissions::from_mode(0o600))?;
    Ok((
        profile,
        tokio::spawn(async move { axum::serve(socket, gateway).await }),
    ))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn device_review_requires_a_click_and_conflicts_require_a_second_choice() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let peer = tempfile::tempdir()?;
    let local = Store::at(dir.path())?;
    let remote = Store::at(peer.path())?;
    local.save_settings(&omarchycode::Settings {
        theme: "dark".into(),
        provider: None,
    })?;
    remote.save_settings(&omarchycode::Settings {
        theme: "light".into(),
        provider: None,
    })?;
    let mut ui = remote.interface()?;
    ui.value.models.order = vec![("Echo".into(), "peer".into())];
    ui.value.chat.large = true;
    let mut original = local.interface()?;
    original.value.models.order = vec![("Echo".into(), "local".into())];
    local.save_interface(original.revision, &original.value)?;
    remote.save_interface(ui.revision, &ui.value)?;
    remote.import_prompts(&["paired prompt".to_owned()])?;
    let (path, host) = paired_gateway(&remote).await?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("my private draft");
    click(&mut rt, "settings")?;
    click(&mut rt, "category-devices")?;
    pump_until(&mut rt, |s| s.devices.ready())?;
    rt.update(|s, _| s.review_device(path));
    pump_until(&mut rt, |s| s.devices.ready())?;
    assert!(!dir.path().join("sync-id").exists());
    click(&mut rt, "device-sync")?;
    pump_until(&mut rt, |s| s.devices.ready())?;
    assert_eq!(local.settings()?.theme, "dark");
    assert_eq!(local.prompts("")?, Vec::<String>::new());
    click(&mut rt, "device-local")?;
    pump_until(&mut rt, |s| s.devices.ready())?;
    assert_eq!(remote.interface()?.value, ui.value);
    assert_eq!(local.settings()?.theme, "dark");
    click(&mut rt, "device-peer")?;
    pump_until(&mut rt, |s| s.devices.ready() && s.display.chat.large)?;
    host.abort();
    assert_eq!(
        remote.interface()?.value.models.order,
        original.value.models.order
    );
    assert_eq!(local.settings()?.theme, "light");
    assert_eq!(local.prompts("")?, ["paired prompt"]);
    assert_eq!(local.prompts("")?, remote.prompts("")?);
    assert_eq!(rt.state.active.draft.text, "my private draft");
    Ok(())
}

#[test]
fn device_access_can_be_reviewed_cancelled_and_revoked_individually() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    omarchycode_remote::devices(&store)?;
    let db = rusqlite::Connection::open(dir.path().join("pairing.db"))?;
    db.execute("INSERT INTO devices(issuer,digest,scope,workspace) VALUES('a','1','sync','test'),('b','2','view','test')",[])?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "settings")?;
    click(&mut rt, "category-devices")?;
    pump_until(&mut rt, |s| s.devices.ready())?;
    click(&mut rt, "revoke-2")?;
    click(&mut rt, "keep-2")?;
    assert_eq!(omarchycode_remote::devices(&store)?.len(), 2);
    click(&mut rt, "revoke-1")?;
    click(&mut rt, "disconnect-1")?;
    pump_until(&mut rt, |s| s.devices.ready())?;
    let rows = omarchycode_remote::devices(&store)?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows.first().context("grant")?.0, 2);
    assert!(rt.find("revoke-1").is_none());
    assert!(rt.find("revoke-2").is_some());
    Ok(())
}

#[test]
fn bar_opens_provider_settings_or_a_fresh_draft_without_replacing_work() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let id = rt.state.active.target.thread.context("initial thread")?;
    rt.update(|s, _| {
        s.active.draft = rune::TextEdit::new("unfinished");
        s.launch_agent("Count".into());
    });
    let original = rt.state.pane(1).context("original")?;
    assert_eq!(original.target.thread, Some(id));
    assert_eq!(original.draft.text, "unfinished");
    assert_eq!(rt.state.active.provider, "Count");
    assert!(rt.state.active.target.thread.is_none());
    rt.update(|s, _| s.launch_agent("Missing".into()));
    assert_eq!(rt.state.active.provider, "Count");
    rt.update(|s, _| s.launch_agent(String::new()));
    assert!(matches!(rt.state.panel, Some(super::Panel::Settings)));
    assert!(matches!(rt.state.section, super::settings::Page::Providers));
    Ok(())
}

fn file_workspace(dir: &TempDir) -> Result<(Store, i64, i64)> {
    let store = Store::at(dir.path().join("history"))?;
    let folder = dir.path().join("app");
    std::fs::create_dir(&folder)?;
    std::fs::write(folder.join("config"), "version one\n")?;
    let project = store.project("Orchard", &[folder.display().to_string()])?;
    let config = serde_json::json!([{"name":"Editor","command":"sh","args":["-c","cat >/dev/null; echo 'version two' >config; echo saved"]}]);
    std::fs::write(
        store.directory().join("providers.json"),
        serde_json::to_vec(&config)?,
    )?;
    let thread = store.thread(project, "Editor", None)?;
    store.save_layout(&[thread])?;
    Ok((store, project, thread))
}

#[test]
fn file_history_follows_the_pane_and_rechecks_the_reviewed_file() -> Result<()> {
    use omarchycode::recovery::Side;
    use std::{fs, sync::atomic::AtomicBool};
    let dir = tempfile::tempdir()?;
    let (store, project, thread) = file_workspace(&dir)?;
    let mut rt = live_runtime(&store);
    rt.update(|s, tx| s.show(super::Panel::Changes, tx));
    rt.frame(0.);
    rt.paste("proposed-branch");
    click(&mut rt, "file-history")?;
    pump_until(&mut rt, |s| s.files_history.page.is_some())?;
    click(&mut rt, "capture")?;
    pump_until(&mut rt, |s| {
        s.files_history
            .page
            .as_ref()
            .is_some_and(|p| p.roots.len() == 1)
    })?;
    click(&mut rt, "close-panel")?;
    assert!(matches!(rt.state.panel, Some(super::Panel::Changes)));
    assert_eq!(rt.state.field.text, "proposed-branch");
    click(&mut rt, "close-panel")?;
    store.run(thread, "Update config", &AtomicBool::new(false), |_| {})?;
    let page = store.project_recovery(project, None)?;
    let file = page.entries.first().context("captured change")?;
    rt.update(|s, tx| s.show(super::Panel::Tree, tx));
    pump_until(&mut rt, |s| s.tree.thread == thread && !s.pending.write)?;
    click(&mut rt, "file-history")?;
    pump_until(&mut rt, |s| s.files_history.page.is_some())?;
    click(&mut rt, &format!("file-version-{}", file.id))?;
    let at = |s: &Studio, side| {
        s.files_history
            .review
            .as_ref()
            .is_some_and(|r| r.current == Some(side))
    };
    pump_until(&mut rt, |s| at(s, Side::After))?;
    let path = dir.path().join("app/config");
    click(&mut rt, "restore-file")?;
    pump_until(&mut rt, |s| at(s, Side::Before))?;
    assert_eq!(fs::read(&path)?, b"version one\n");
    click(&mut rt, "restore-file")?;
    pump_until(&mut rt, |s| at(s, Side::After))?;
    assert_eq!(fs::read(&path)?, b"version two\n");
    fs::write(&path, "someone else")?;
    click(&mut rt, "restore-file")?;
    pump_until(&mut rt, |s| s.files_history.error.is_some())?;
    assert!(rt.find("restore-file").is_none());
    click(&mut rt, "recheck-file")?;
    pump_until(&mut rt, |s| {
        s.files_history
            .review
            .as_ref()
            .is_some_and(|r| r.blocked.is_some())
    })?;
    assert_eq!(fs::read(path)?, b"someone else");
    assert_eq!(store.messages(thread)?.len(), 2);
    Ok(())
}

#[test]
fn quick_panels_resize_and_preserve_active_drafts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1420., 900.))?;
    let before = rt.state.splits.rail();
    drag(&mut rt, "size-navigation", 40., 0.)?;
    assert!(rt.state.splits.rail() > before);
    click(&mut rt, "pane-1/prompt")?;
    rt.key(rune::KeyEvent {
        key: rune::Key::Text("!".into()),
        mods: rune::Mods::NONE,
    });
    rt.frame(0.);
    assert_eq!(rt.state.panel, Some(super::Panel::Actions));
    assert!(rt.find("quick-panel").is_some());
    click(&mut rt, "close-panel")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Existing draft");
    rt.frame(0.);
    for trigger in ["pane-1/prompts", "pane-1/model", "pane-1/actions"] {
        click(&mut rt, trigger)?;
        assert!(rt.find("quick-panel").is_some());
        click(&mut rt, "close-panel")?;
        assert_eq!(rt.state.active.draft.text, "Existing draft");
    }
    click(&mut rt, "actions")?;
    assert!(rt.find("quick-panel").is_none());
    assert_eq!(rt.state.panel, Some(super::Panel::Actions));
    Ok(())
}

#[test]
fn settings_import_and_project_editor_are_reachable_after_first_run() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1420., 900.))?;
    click(&mut rt, "manage-1")?;
    assert!(rt.find("save-project").is_some());
    click(&mut rt, "close-panel")?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "organize")?;
    settle_write(&mut rt)?;
    assert!(rt.state.active.organizing());
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    click(&mut rt, "organize-options")?;
    assert!(rt.find("auto-sort").is_some());
    click(&mut rt, "close-panel")?;
    rt.update(|s, tx| {
        s.show(super::Panel::Welcome, tx);
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "bring-history")?;
    assert!(rt.find("import-T3").is_some() && rt.find("import-OpenCode").is_some());
    click(&mut rt, "import-done")?;
    click(&mut rt, "pair-device")?;
    assert!(rt.find("pair-view").is_some());
    Ok(())
}

#[test]
fn quote_and_fork_a_saved_response_while_the_next_turn_runs() -> Result<()> {
    use std::{
        sync::{atomic::AtomicBool, mpsc},
        time::Duration,
    };
    let dir = tempfile::tempdir()?;
    drop(workspace(&dir, 1)?);
    let store = Store::at(dir.path())?;
    store.run(1, "First\nAnswer", &AtomicBool::new(false), |_| {})?;
    let (notify, started) = mpsc::channel();
    let (release, paused) = mpsc::channel();
    let worker = store.clone();
    let job = std::thread::spawn(move || {
        worker.run_notified(
            1,
            "Follow-up",
            &AtomicBool::new(false),
            (
                move |turn| {
                    let _sent = notify.send(turn);
                    let _wait = paused.recv_timeout(Duration::from_secs(15));
                },
                |_| {},
            ),
        )
    });
    let turn = started.recv_timeout(Duration::from_secs(5))?;
    let mut rt = open(&dir, (1280., 780.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.paste("My question");
    rt.frame(0.);
    assert!(rt.find("edit-2").is_none());
    assert!(store.branch(2, Some(0), Some("edit"), false).is_err());
    assert!(store.branch(2, Some(0), None, true).is_err());
    assert!(store.branch(2, Some(1), None, false).is_err());
    click(&mut rt, "reply-2")?;
    assert_eq!(
        rt.state.active.draft.text,
        "> First\n> Answer\n\nMy question"
    );
    click(&mut rt, "fork-2")?;
    settle_write(&mut rt)?;
    assert_eq!(rt.state.active.target.thread, Some(2));
    assert_eq!(store.messages(2)?.len(), 2);
    assert_eq!(store.inspect(1)?.turn, Some(turn));
    release.send(())?;
    job.join()
        .map_err(|_| anyhow::anyhow!("Provider interrupted"))??;
    assert_eq!(store.messages(1)?.len(), 4);
    assert_eq!(store.messages(2)?.len(), 2);
    assert!(
        rt.state
            .pane(1)
            .context("original")?
            .draft
            .text
            .ends_with("My question")
    );
    Ok(())
}

#[test]
fn organizer_waits_for_send_and_keeps_the_source_draft_and_chosen_model() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let source = store.thread(1, "Codex", None)?;
    store.save_layout(&[source])?;
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    pump_until(&mut rt, |s| s.selector.available.contains_key("Claude"))?;
    rt.paste("Work in progress");
    rt.frame(0.);
    click(&mut rt, "organize")?;
    settle_write(&mut rt)?;
    let id = rt.state.active.target.thread.context("organizer thread")?;
    assert_ne!(source, id);
    assert_eq!(
        rt.state.display_title(&store.thread_by_id(id)?),
        "Organize threads"
    );
    assert!(rt.find("pane-1/attach").is_none());
    assert!(rt.state.panel.is_none());
    assert_eq!(rt.presented_focus_key(), Some("pane-1/prompt"));
    assert_eq!(rt.state.active.draft.text, omarchycode::organize::DRAFT);
    rt.paste(" Prefer topic names.");
    rt.frame(0.);
    open_models(&mut rt, 1)?;
    click(&mut rt, "tab-Claude")?;
    click(&mut rt, "pick-Claude-claude-sonnet-5-5")?;
    click(&mut rt, "effort-3")?;
    click(&mut rt, "apply-pick")?;
    settle_write(&mut rt)?;
    let row = store.thread_by_id(id)?;
    assert_eq!(row.provider, "Claude");
    assert_eq!(row.model.as_deref(), Some("claude-sonnet-5-5"));
    assert_eq!(row.effort.as_deref(), Some("high"));
    assert!(store.messages(id)?.is_empty());
    assert!(rt.state.jobs.is_empty());
    assert_eq!(store.prompts("")?, Vec::<String>::new());
    rt.state.save_workspace()?;
    drop(rt);
    let mut rt = open(&dir, (1420., 900.))?;
    assert!(rt.state.active.organizing());
    assert!(rt.state.active.draft.text.ends_with(" Prefer topic names."));
    assert_eq!(rt.state.active.provider, "Claude");
    click(&mut rt, &format!("thread-{source}"))?;
    assert_eq!(rt.state.active.draft.text, "Work in progress");
    click(&mut rt, &format!("thread-{id}"))?;
    assert!(rt.state.active.organizing());
    assert!(store.messages(id)?.is_empty());
    Ok(())
}

#[test]
fn organizer_uses_selected_profile_and_requires_review_before_changes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let receipt = root.join("received");
    let script = r"import json,sys,pathlib
data=sys.stdin.read()
assert 'name: organize-threads' in data
request=json.loads(data.splitlines()[-1])
assert 'Prefer topic names' in request['request']
assert len(request['threads'])==1
assert request['threads'][0]['opening']=='Prompt 1'
assert 'Reply 1' not in data
pathlib.Path(sys.argv[1]).write_text('ok')
print(json.dumps({'items':[{'id':1,'group':'Interface','title':'Refine navigation'}]}))";
    drop(super::minimap::tests::fixture(&dir, 1, 1)?);
    let store = Store::at(root)?;
    store.add_profile(omarchycode::Profile {
        name: "Sort".into(),
        command: "python3".into(),
        args: vec!["-c".into(), script.into(), receipt.display().to_string()],
        home: None,
        usage_file: None,
        usage_account: None,
    })?;
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "organize")?;
    settle_write(&mut rt)?;
    rt.paste(" Prefer topic names.");
    rt.frame(0.);
    open_models(&mut rt, 1)?;
    click(&mut rt, "tab-Sort")?;
    click(&mut rt, "choose-Sort")?;
    if rt.find("apply-pick").is_some() {
        click(&mut rt, "apply-pick")?;
    }
    settle_write(&mut rt)?;
    assert_eq!(rt.state.active.provider, "Sort");
    assert!(!receipt.exists());
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| {
        !s.pending.write && s.jobs.is_empty() && s.pending.read == super::RequestState::Idle
    })?;
    assert!(receipt.exists(), "{:?}", rt.state.note);
    assert!(store.groups()?.is_empty());
    click(&mut rt, "review-sort-4")?;
    pump_until(&mut rt, |s| s.library_ui.has_preview())?;
    assert!(store.groups()?.is_empty());
    click(&mut rt, "sort-apply")?;
    pump_until(&mut rt, |s| s.data.groups.contains_key(&1))?;
    assert_eq!(store.thread_by_id(1)?.title, "Refine navigation");
    click(&mut rt, "undo-sort")?;
    pump_until(&mut rt, |s| s.data.groups.is_empty())?;
    assert_eq!(store.thread_by_id(1)?.title, "New thread");
    Ok(())
}

#[test]
fn organizer_review_preserves_skipped_threads_and_undo_targets_the_selection() -> Result<()> {
    let dir = tempfile::tempdir()?;
    drop(super::minimap::tests::fixture(&dir, 3, 1)?);
    let store = Store::at(dir.path())?;
    let project = store.project("Second", &[dir.path().to_string_lossy().into_owned()])?;
    let db = rusqlite::Connection::open(dir.path().join("state.db"))?;
    db.execute("UPDATE threads SET project=? WHERE id=3", [project])?;
    store.save_layout(&[1])?;
    let mut rt = open(&dir, (1000., 760.))?;
    rt.update(|s, tx| {
        s.setup(std::sync::Arc::new(|| {}));
        s.show(super::Panel::Organize, tx);
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "sort-offline")?;
    pump_until(&mut rt, |s| s.library_ui.has_preview())?;
    click(&mut rt, "sort-all")?;
    click(&mut rt, "sort-project-1")?;
    click(&mut rt, "sort-thread-2")?;
    assert!(rt.find(&format!("sort-project-{project}")).is_some());
    assert!(store.groups()?.is_empty());
    click(&mut rt, "sort-apply")?;
    pump_until(&mut rt, |s| {
        !s.library_ui.has_preview() && s.data.groups.contains_key(&1)
    })?;
    assert_eq!(store.groups()?.len(), 1);
    assert_eq!(store.thread_by_id(1)?.title, "Prompt 1");
    for id in [2, 3] {
        assert_eq!(store.thread_by_id(id)?.title, "New thread");
    }
    db.execute("UPDATE threads SET title='Untouched' WHERE id=2", [])?;
    click(&mut rt, "undo-sort")?;
    pump_until(&mut rt, |s| s.data.groups.is_empty())?;
    assert_eq!(store.thread_by_id(1)?.title, "New thread");
    assert_eq!(store.thread_by_id(2)?.title, "Untouched");
    Ok(())
}

#[test]
fn preset_slider_picks_a_stop_then_edits_undoes_and_resets_the_list() -> Result<()> {
    use super::{Action, Panel, presets::Input};
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let profiles = serde_json::json!([
        {"name":"Codex","command":"codex","home":dir.path().join("codex")},
        {"name":"Claude","command":"claude","home":dir.path().join("claude")}
    ]);
    std::fs::write(
        dir.path().join("providers.json"),
        serde_json::to_vec(&profiles)?,
    )?;
    let mut rt = open(&dir, (1080., 740.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    pump_until(&mut rt, |s| s.selector.available.contains_key("Claude"))?;
    rt.paste("Unsent draft");
    rt.frame(0.);
    open_models(&mut rt, 1)?;
    click(&mut rt, "tab-Claude")?;
    click(&mut rt, "pick-Claude-claude-sonnet-5-5")?;
    click(&mut rt, "apply-pick")?;
    settle_write(&mut rt)?;
    click(&mut rt, "pane-1/providers")?;
    assert!(rt.find("model-presets").is_some());
    let stops = rt.state.presets();
    anyhow::ensure!(stops.len() >= 2, "expected a ladder, got {stops:?}");
    let first = stops.first().context("first stop")?.clone();
    assert_eq!(first.provider, "Claude");
    rt.update(|s, tx| s.act(Action::Preset(Input::Select(0)), tx));
    settle_write(&mut rt)?;
    assert_eq!(rt.state.panel, Some(Panel::Presets));
    let id = rt.state.active.target.thread.context("thread")?;
    let row = store.thread_by_id(id)?;
    assert_eq!(row.model.as_deref(), Some(first.model.as_str()));
    assert_eq!(row.effort, first.effort);
    assert_eq!(rt.state.preset_index(&stops), Some(0));
    click(&mut rt, "presets-edit")?;
    assert!(rt.find("preset-editor").is_some());
    click(&mut rt, "preset-0-effort")?;
    assert!(rt.find("preset-menu").is_some());
    click(&mut rt, "preset-level-default")?;
    assert!(rt.find("preset-menu").is_none());
    assert_eq!(
        rt.state.prefs.presets.first().context("saved")?.effort,
        None
    );
    click(&mut rt, "presets-add")?;
    assert_eq!(rt.state.prefs.presets.len(), stops.len().saturating_add(1));
    click(&mut rt, "presets-undo")?;
    assert_eq!(rt.state.prefs.presets.len(), stops.len());
    click(&mut rt, "presets-reset")?;
    assert_eq!(rt.state.prefs.presets, []);
    assert_eq!(rt.state.presets(), stops);
    click(&mut rt, "presets-done")?;
    assert!(rt.find("model-presets").is_some());
    assert_eq!(rt.state.active.draft.text, "Unsent draft");
    assert!(store.messages(id)?.is_empty());
    Ok(())
}

#[test]
fn fast_switch_is_saved_per_thread_and_only_offered_where_it_exists() -> Result<()> {
    use super::{Action, presets::Input};
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let codex = store.thread(1, "Codex", None)?;
    let claude = store.thread(1, "Claude", None)?;
    store.save_layout(&[codex, claude])?;
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    let number = |s: &Studio, id: i64| {
        s.panes()
            .find(|p| p.target.thread == Some(id))
            .map(|p| p.number)
    };
    let quick = number(&rt.state, codex).context("codex pane")?;
    let other = number(&rt.state, claude).context("claude pane")?;
    assert!(
        rt.state
            .fast_offered(rt.state.pane(quick).context("codex")?)
    );
    assert!(
        !rt.state
            .fast_offered(rt.state.pane(other).context("claude")?)
    );
    click(&mut rt, &format!("pane-{quick}"))?;
    assert_eq!(rt.state.active.target.thread, Some(codex));
    settle_write(&mut rt)?;
    rt.update(|s, tx| {
        s.panel = Some(super::Panel::Presets);
        s.act(Action::Preset(Input::Fast), tx);
    });
    assert!(rt.state.fast_on(&rt.state.active));
    settle_write(&mut rt)?;
    assert!(store.thread_by_id(codex)?.fast);
    assert!(!store.thread_by_id(claude)?.fast);
    pump_until(&mut rt, |s| s.thread(codex).is_some_and(|t| t.fast))?;
    rt.update(|s, tx| s.act(Action::Preset(Input::Fast), tx));
    settle_write(&mut rt)?;
    assert!(!store.thread_by_id(codex)?.fast);
    Ok(())
}

#[test]
fn undo_send_never_commits_a_turn_and_rewind_never_resends() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let store = Store::at(dir.path())?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.paste("wrong thread");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.contains_key(&1))?;
    click(&mut rt, "undo-send-1")?;
    assert_eq!(rt.state.active.draft.text, "wrong thread");
    assert!(rt.state.jobs.is_empty());
    assert!(store.messages(1)?.is_empty() && store.prompts("wrong thread")?.is_empty());
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.contains_key(&1))?;
    click(&mut rt, "now-1")?;
    pump_until(&mut rt, |s| {
        s.jobs.is_empty()
            && s.data
                .histories
                .get(&1)
                .is_some_and(|h| h.messages.len() == 2)
    })?;
    click(&mut rt, "rewind-1")?;
    settle_write(&mut rt)?;
    let destination = rt.state.active.target.thread.context("clean thread")?;
    assert_ne!(destination, 1);
    assert!(store.messages(destination)?.is_empty() && rt.state.jobs.is_empty());
    assert_eq!(store.messages(1)?.len(), 2);
    Ok(())
}

#[test]
fn switching_provider_marks_the_handoff_and_preserves_the_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let store = Store::at(dir.path())?;
    store.run(
        1,
        "last answer",
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    settle_write(&mut rt)?;
    rt.paste("follow-up");
    rt.frame(0.);
    let file = dir.path().join("unsent.txt");
    std::fs::write(&file, "saved file body")?;
    rt.state.attach_files(vec![file.clone()]);
    settle_write(&mut rt)?;
    std::fs::remove_file(file)?;
    open_models(&mut rt, 1)?;
    assert!(rt.find("handoff-notice").is_none());
    click(&mut rt, "tab-Count")?;
    assert!(rt.find("handoff-notice").is_some());
    click(&mut rt, "apply-pick")?;
    settle_write(&mut rt)?;
    assert_eq!(rt.state.active.provider, "Count");
    assert_eq!(rt.state.active.draft.text, "follow-up");
    assert!(rt.find("pane-1/remove-0").is_some());
    assert_eq!(rt.state.active.files.len(), 1);
    let next = rt
        .state
        .active
        .target
        .thread
        .context("transferred thread")?;
    assert_ne!(next, 1);
    let messages = store.messages(next)?;
    assert_eq!(messages.len(), 2);
    let last = messages.last().context("handoff boundary")?.id;
    assert!(rt.find(&format!("handoff-{last}")).is_some());
    assert!(rt.state.jobs.is_empty());
    Ok(())
}

#[test]
fn new_project_and_provider_templates_keep_the_composer_intact() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 0)?;
    rt.paste("my draft");
    rt.frame(0.);
    rt.update(|s, tx| s.show(super::Panel::Project, tx));
    rt.frame(0.);
    click(&mut rt, "project-clone")?;
    assert!(rt.find("project-url").is_some());
    click(&mut rt, "project-new")?;
    assert!(rt.find("project-url").is_none());
    click(&mut rt, "project-local")?;
    click(&mut rt, "close-panel")?;
    rt.update(|s, tx| s.show(super::Panel::AddProfile, tx));
    rt.frame(0.);
    click(&mut rt, "template-hermes")?;
    assert_eq!(
        rt.state.profile_from_form().args,
        ["--oneshot", "--query-file", "-"]
    );
    click(&mut rt, "template-pi")?;
    assert_eq!(
        rt.state.profile_from_form().args,
        ["--print", "--no-session"]
    );
    click(&mut rt, "new-Codex")?;
    assert!(rt.find("create-account").is_some());
    assert_eq!(rt.state.active.draft.text, "my draft");
    Ok(())
}

#[test]
fn focused_composer_catches_escape_before_blur_during_both_stages() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let store = Store::at(dir.path())?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("keep local");
    rt.frame(0.);
    for ready in [false, true] {
        rt.key(rune::Key::Enter.into());
        rt.frame(0.);
        if ready {
            pump_until(&mut rt, |s| s.jobs.contains_key(&1))?;
        } else {
            assert!(rt.state.pending.sending.is_some());
        }
        rt.key(rune::Key::Escape.into());
        rt.frame(0.);
        settle_write(&mut rt)?;
        assert_eq!(rt.state.active.draft.text, "keep local");
        assert!(rt.state.jobs.is_empty() && store.messages(1)?.is_empty());
    }
    Ok(())
}

#[test]
#[ignore = "bin/check-picker-login supplies the installed Codex CLI and an empty offline home"]
fn official_codex_login_from_picker() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    anyhow::ensure!(std::env::var("P3_PICKER_LOGIN_TEST").as_deref() == Ok("1"));
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let original = store.profiles()?;
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.paste("keep this draft");
    rt.frame(0.);
    open_models(&mut rt, 1)?;
    click(&mut rt, "picker-add")?;
    click(&mut rt, "new-Codex")?;
    click(&mut rt, "create-account")?;
    wait_for_login_control(&mut rt, "reopen-login")?;
    let profiles = store.profiles()?;
    assert_eq!(profiles.len(), original.len().saturating_add(1));
    assert!(original.iter().all(|p| profiles.contains(p)));
    let account = profiles
        .iter()
        .find(|p| p.name == "Codex 2")
        .context("second account")?;
    let home = account.home.as_ref().context("isolated folder")?;
    assert_eq!(home.parent(), Some(dir.path()));
    assert_eq!(home.metadata()?.permissions().mode() & 0o777, 0o700);
    for attempt in 0..2 {
        if attempt == 1 {
            click(&mut rt, "sign-in")?;
            wait_for_login_control(&mut rt, "reopen-login")?;
        }
        let links = rt.take_url_requests();
        assert!(matches!(links.as_slice(), [url] if url.starts_with("https://auth.openai.com/")));
        click(&mut rt, "reopen-login")?;
        anyhow::ensure!(
            rt.take_url_requests() == links,
            "Reopen changed sign-in request"
        );
        click(&mut rt, "cancel-login")?;
        wait_for_login_control(&mut rt, "sign-in")?;
        assert!(matches!(
            rt.state.accounts.known.get(&account.name),
            Some(Ok(omarchycode::AccountStatus::SignedOut))
        ));
        assert!(rt.find("device-code").is_some());
        assert!(rt.find("reopen-login").is_none());
    }
    assert_eq!(rt.state.active.draft.text, "keep this draft");
    assert_eq!(store.profiles()?, profiles);
    Ok(())
}

fn wait_for_login_control(rt: &mut Runtime<Studio>, control: &str) -> Result<()> {
    for _ in 0..1200 {
        rt.update(|s, tx| {
            s.poll(0., tx);
        });
        rt.frame(0.);
        if rt.find(control).is_some() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    anyhow::bail!("Missing account control {control}")
}

/// Dictation records, transcribes and puts the words in the draft, unsent.
/// Escape throws a recording away and the device setting hides the button.
#[test]
fn dictation_fills_the_draft_without_sending_and_escape_discards() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin)?;
    let record = bin.join("pw-record");
    let transcribe = bin.join("voxtype");
    // The recorder writes its file and waits for SIGINT, as pw-record does.
    std::fs::write(
        &record,
        "#!/bin/sh\nfor last; do :; done\nprintf RIFF > \"$last\"\ntrap 'exit 0' INT\nwhile :; do sleep 0.02; done\n",
    )?;
    std::fs::write(
        &transcribe,
        "#!/bin/sh\n[ -s \"$3\" ] || exit 1\nprintf 'Loading audio file\\nProcessing 1 samples\\n\\nAdd a test for split panes.\\n'\n",
    )?;
    for tool in [&record, &transcribe] {
        std::fs::set_permissions(tool, std::fs::Permissions::from_mode(0o700))?;
    }
    let store = Store::at(dir.path())?;
    rt.update(|s, tx| {
        s.speech
            .dictation
            .use_tools(record.clone(), transcribe.clone());
        tx.settle();
    });
    rt.frame(0.);
    let thread = rt.state.active.target.thread.context("thread")?;
    rt.paste("Please");
    rt.frame(0.);
    click(&mut rt, "pane-1/dictate")?;
    assert!(rt.state.speech.dictation.recording_in(1));
    std::thread::sleep(std::time::Duration::from_millis(150));
    click(&mut rt, "pane-1/dictate")?;
    pump_until(&mut rt, |s| s.speech.dictation.transcribing.is_none())?;
    assert_eq!(
        rt.state.active.draft.text,
        "Please Add a test for split panes."
    );
    assert_eq!(rt.state.panel, None);
    assert!(
        store.messages(thread)?.is_empty(),
        "dictation must not send"
    );
    click(&mut rt, "pane-1/dictate")?;
    assert!(rt.state.speech.dictation.recording());
    rt.key(rune::KeyEvent {
        key: rune::Key::Escape,
        mods: rune::Mods::NONE,
    });
    rt.frame(0.);
    assert!(!rt.state.speech.dictation.recording());
    assert_eq!(
        rt.state.active.draft.text,
        "Please Add a test for split panes."
    );
    rt.update(|s, tx| s.dictate(crate::dictation::Input::Enable(false), tx));
    rt.frame(0.);
    assert!(rt.find("pane-1/dictate").is_none());
    Ok(())
}
