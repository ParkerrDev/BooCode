use super::Input;
use crate::{
    Studio,
    check::{click, open},
    inplace,
    tests::{pump_until, workspace},
};
use anyhow::{Context, Result};
use omarchycode::Store;
use rune::{Key, KeyEvent, Mods, Runtime};
use tempfile::TempDir;

const SLOW: &str = r#"[{"name":"Echo","command":"sh","args":["-c","cat >/dev/null; sleep 20"]}]"#;

/// Two panes, with a first message on its way in the first.
fn working(dir: &TempDir, provider: Option<&str>) -> Result<Runtime<Studio>> {
    let mut rt = workspace(dir, 2)?;
    if let Some(profile) = provider {
        std::fs::write(dir.path().join("providers.json"), profile)?;
        drop(rt);
        rt = open(dir, (1420., 900.))?;
    }
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("original");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.contains_key(&1))?;
    if provider.is_some() {
        started(&mut rt)?;
    }
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    assert!(rt.state.can_queue(&rt.state.active));
    Ok(rt)
}

fn started(rt: &mut Runtime<Studio>) -> Result<()> {
    pump_until(rt, |s| {
        s.jobs.get(&1).is_some_and(|j| j.live.turn.is_some())
    })
}

fn enqueue(rt: &mut Runtime<Studio>, content: &str) -> Result<()> {
    click(rt, "pane-1/prompt")?;
    rt.paste(content);
    rt.frame(0.);
    assert_eq!(rt.state.active.draft.text, content);
    click(rt, "pane-1/queue")?;
    assert_eq!(rt.state.active.draft.text, "");
    Ok(())
}

fn press(rt: &mut Runtime<Studio>, at: usize, name: &str) -> Result<()> {
    let home = rt.state.home(1).context("thread")?;
    let tag = home.queue.items.get(at).context("queued")?.tag;
    click(rt, &format!("queued-{tag}-{name}"))
}

fn waiting(rt: &Runtime<Studio>) -> Vec<String> {
    let home = rt.state.home(1);
    home.map_or_else(Vec::new, |p| {
        p.queue.items.iter().map(|i| i.prompt.clone()).collect()
    })
}

fn sent(dir: &TempDir) -> Result<Vec<String>> {
    Ok(Store::at(dir.path())?
        .messages(1)?
        .into_iter()
        .filter(|m| m.role == "user")
        .map(|m| m.body)
        .collect())
}

fn done(rt: &mut Runtime<Studio>, dir: &TempDir, prompts: &[&str]) -> Result<()> {
    pump_until(rt, |s| {
        s.jobs.is_empty() && !s.home(1).is_some_and(|p| p.queue.running)
    })?;
    assert_eq!(sent(dir)?, prompts, "{:?}", rt.state.note);
    Ok(())
}

#[test]
fn a_message_leaves_at_once_and_waiting_ones_follow_in_order() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let begun = std::time::Instant::now();
    let mut rt = working(&dir, None)?;
    enqueue(&mut rt, "third")?;
    enqueue(&mut rt, "second")?;
    enqueue(&mut rt, "never")?;
    press(&mut rt, 1, "up")?;
    press(&mut rt, 2, "remove")?;
    assert_eq!(waiting(&rt), ["second", "third"]);
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("unfinished");
    click(&mut rt, "pane-2/prompt")?;
    rt.paste("other draft");
    done(&mut rt, &dir, &["original", "second", "third"])?;
    assert!(begun.elapsed() < std::time::Duration::from_secs(9));
    assert!(Store::at(dir.path())?.messages(2)?.is_empty());
    let text = |n| rt.state.pane(n).map(|p| p.draft.text.as_str());
    assert_eq!(text(1), Some("unfinished"));
    assert_eq!(text(2), Some("other draft"));
    Ok(())
}

#[test]
fn send_now_stops_the_agent_and_goes_first() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir, Some(SLOW))?;
    enqueue(&mut rt, "later")?;
    enqueue(&mut rt, "now")?;
    press(&mut rt, 1, "now")?;
    assert!(rt.state.jobs.get(&1).context("running")?.stopping());
    pump_until(&mut rt, |s| {
        s.jobs.get(&1).is_some_and(|j| j.input.prompt == "now")
    })?;
    assert_eq!(waiting(&rt), ["later"]);
    started(&mut rt)?;
    assert_eq!(sent(&dir)?, ["original", "now"]);
    // A plain stop leaves the rest for the person.
    click(&mut rt, "pane-1/stop")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    rt.frame(0.);
    assert_eq!(waiting(&rt), ["later"]);
    assert!(!rt.state.active.queue.running);
    press(&mut rt, 0, "now")?;
    started(&mut rt)?;
    assert_eq!(sent(&dir)?, ["original", "now", "later"]);
    Ok(())
}

#[test]
fn ctrl_shift_enter_sends_what_is_written_over_the_running_turn() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir, Some(SLOW))?;
    enqueue(&mut rt, "waits")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("urgent");
    rt.frame(0.);
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods {
            shift: true,
            ..Mods::CMD
        },
    });
    rt.frame(0.);
    pump_until(&mut rt, |s| {
        s.jobs.get(&1).is_some_and(|j| j.input.prompt == "urgent")
    })?;
    assert_eq!(waiting(&rt), ["waits"]);
    Ok(())
}

#[test]
fn escape_takes_the_last_waiting_message_back_and_the_agent_goes_on() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir, None)?;
    let path = dir.path().join("notes.txt");
    std::fs::write(&path, "private")?;
    let file = Store::at(dir.path())?.stage_file(&path)?;
    rt.state.active.files.push(file.clone());
    enqueue(&mut rt, "wrong thread")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.key(Key::Escape.into());
    rt.frame(0.);
    assert!(!rt.state.jobs.get(&1).context("predecessor")?.stopping());
    assert_eq!(rt.state.active.draft.text, "wrong thread");
    assert_eq!(rt.state.active.files, [file]);
    done(&mut rt, &dir, &["original"])
}

#[test]
fn a_restart_keeps_the_line_and_never_sends_by_itself() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir, Some(SLOW))?;
    enqueue(&mut rt, "waiting")?;
    drop(rt);
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    assert_eq!(waiting(&rt), ["waiting"]);
    assert!(!rt.state.active.queue.running && rt.state.jobs.is_empty());
    let begun = std::time::Instant::now();
    pump_until(&mut rt, |_| begun.elapsed().as_millis() > 300)?;
    assert!(rt.state.jobs.is_empty());
    assert_eq!(sent(&dir)?, ["original"]);
    Ok(())
}

#[test]
fn the_line_goes_on_after_its_thread_is_left() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir, None)?;
    enqueue(&mut rt, "while away")?;
    rt.update(|s, tx| s.act(crate::Action::New, tx));
    rt.frame(0.);
    assert_ne!(rt.state.active.target.thread, Some(1));
    done(&mut rt, &dir, &["original", "while away"])
}

#[test]
fn a_waiting_message_is_changed_where_it_stands() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir, None)?;
    enqueue(&mut rt, "next")?;
    enqueue(&mut rt, "last")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("unsent");
    rt.frame(0.);
    press(&mut rt, 0, "edit")?;
    assert_eq!(rt.state.panel, None);
    assert_eq!(rt.presented_focus_key(), Some(inplace::FIELD));
    rt.paste(" amended");
    rt.frame(0.);
    // The line stops in front of what is being changed.
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    rt.frame(0.);
    assert!(rt.state.jobs.is_empty());
    assert_eq!(sent(&dir)?, ["original"]);
    rt.key(Key::Enter.into());
    rt.frame(0.);
    assert!(rt.state.inplace.is_none(), "{:?}", rt.state.note);
    assert_eq!(rt.state.active.draft.text, "unsent");
    done(&mut rt, &dir, &["original", "next amended", "last"])
}

#[test]
fn a_bad_or_unsaved_change_leaves_the_message_as_it_was() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir, Some(SLOW))?;
    enqueue(&mut rt, "follow-up")?;
    press(&mut rt, 0, "edit")?;
    let write = |rt: &mut Runtime<Studio>, words: &str| {
        if let Some(edit) = &mut rt.state.inplace {
            edit.text = rune::TextEdit::new(words);
        }
        click(rt, "in-place-save")
    };
    for bad in ["  ", "/github issues", "$organize-threads", "bad\0text"] {
        write(&mut rt, bad)?;
        assert!(rt.state.inplace.is_some() && rt.state.note.is_some());
    }
    let session = rt.state.session.take();
    write(&mut rt, "keep this")?;
    assert!(rt.state.inplace.is_some());
    assert_eq!(waiting(&rt), ["follow-up"]);
    rt.state.session = session;
    click(&mut rt, "in-place-cancel")?;
    assert!(rt.state.inplace.is_none());
    assert_eq!(waiting(&rt), ["follow-up"]);
    Ok(())
}

#[test]
fn a_late_press_only_reaches_the_message_it_was_meant_for() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir, Some(SLOW))?;
    enqueue(&mut rt, "alpha")?;
    enqueue(&mut rt, "beta")?;
    let first = rt.state.active.queue.items.front().context("alpha")?.tag;
    rt.update(|s, tx| {
        s.queue_input(1, first, Input::Later, tx);
        s.queue_input(1, first, Input::Remove, tx);
        // Gone already, so nothing else is touched.
        s.queue_input(1, first, Input::Remove, tx);
    });
    assert_eq!(waiting(&rt), ["beta"]);
    Ok(())
}

#[test]
fn a_send_that_cannot_be_saved_stays_a_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.paste("original");
    rt.frame(0.);
    let session = rt.state.session.take();
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.note.is_some())?;
    assert!(rt.state.jobs.is_empty());
    assert_eq!(rt.state.active.draft.text, "original");
    assert_eq!(sent(&dir)?, Vec::<String>::new());
    rt.state.session = session;
    Ok(())
}

#[test]
fn only_a_new_send_can_confirm_a_changed_connection() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir, Some(SLOW))?;
    enqueue(&mut rt, "follow-up")?;
    std::fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Echo","command":"wc","args":["-c"]}]"#,
    )?;
    press(&mut rt, 0, "now")?;
    pump_until(&mut rt, |s| s.jobs.is_empty() && s.note.is_some())?;
    assert_eq!(waiting(&rt), ["follow-up"]);
    assert!(!rt.state.active.queue.running);
    assert_eq!(sent(&dir)?, ["original"]);
    Ok(())
}
