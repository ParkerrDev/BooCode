use crate::{
    Studio,
    check::{click, open},
    tests::{pump_until, workspace},
};
use anyhow::{Context, Result};
use omarchycode::Store;
use rune::{Key, Runtime};
use tempfile::TempDir;

mod countdown;

fn held(dir: &TempDir) -> Result<Runtime<Studio>> {
    let mut rt = workspace(dir, 2)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("original");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.contains_key(&1))?;
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    Ok(rt)
}

fn working(dir: &TempDir) -> Result<Runtime<Studio>> {
    let mut rt = held(dir)?;
    click(&mut rt, "now-1")?;
    assert!(rt.state.can_queue(&rt.state.active));
    Ok(rt)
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

#[test]
fn escape_withdraws_a_followup_without_stopping_the_original() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let mut rt = working(&dir)?;
    let path = dir.path().join("notes.txt");
    std::fs::write(&path, "private")?;
    let file = store.stage_file(&path)?;
    rt.state.active.files.push(file.clone());
    enqueue(&mut rt, "wrong thread")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.key(Key::Escape.into());
    rt.frame(0.);
    assert!(!rt.state.jobs.get(&1).context("predecessor")?.stopping());
    assert_eq!(rt.state.active.draft.text, "wrong thread");
    assert_eq!(rt.state.active.files, [file]);
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    assert_eq!(store.messages(1)?.len(), 2);
    assert_eq!(store.prompts("wrong thread")?, Vec::<String>::new());
    Ok(())
}

#[test]
fn reorder_dispatches_in_the_right_thread_and_preserves_new_typing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir)?;
    enqueue(&mut rt, "third")?;
    enqueue(&mut rt, "second")?;
    click(&mut rt, "queued-1-1-up")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("unfinished");
    click(&mut rt, "pane-2/prompt")?;
    rt.paste("other draft");
    pump_until(&mut rt, |s| {
        s.jobs.get(&1).is_some_and(|j| j.hold.is_some())
    })?;
    assert_eq!(
        rt.state.jobs.get(&1).context("first hold")?.input.prompt,
        "second"
    );
    assert_eq!(rt.state.active.number, 2);
    click(&mut rt, "now-1")?;
    pump_until(&mut rt, |s| {
        s.jobs.get(&1).is_some_and(|j| j.hold.is_some())
    })?;
    click(&mut rt, "now-1")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    let store = Store::at(dir.path())?;
    let prompts: Vec<_> = store
        .messages(1)?
        .into_iter()
        .filter(|m| m.role == "user")
        .map(|m| m.body)
        .collect();
    assert_eq!(prompts, ["original", "second", "third"]);
    assert!(store.messages(2)?.is_empty());
    assert_eq!(
        rt.state.pane(1).context("original")?.draft.text,
        "unfinished"
    );
    assert_eq!(rt.state.pane(2).context("other")?.draft.text, "other draft");
    Ok(())
}

#[test]
fn queued_prompt_stays_local_when_the_profile_changes_during_undo() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir)?;
    enqueue(&mut rt, "must stay local")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("new typing");
    rt.frame(0.);
    pump_until(&mut rt, |s| {
        s.jobs.get(&1).is_some_and(|j| j.hold.is_some())
    })?;
    let changed = r#"[{"name":"Echo","command":"wc","args":["-c"]},{"name":"Count","command":"wc","args":["-w"]}]"#;
    std::fs::write(dir.path().join("providers.json"), changed)?;
    click(&mut rt, "now-1")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    let pane = &rt.state.active;
    assert_eq!(pane.draft.text, "new typing");
    assert!(!pane.queue.running);
    assert_eq!(
        pane.queue.items.front().context("queued")?.prompt,
        "must stay local"
    );
    let store = Store::at(dir.path())?;
    assert_eq!(store.messages(1)?.len(), 2);
    assert_eq!(store.prompts("must stay local")?, Vec::<String>::new());
    Ok(())
}

#[test]
fn competing_message_during_countdown_keeps_the_followup_out_of_history() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir)?;
    let store = Store::at(dir.path())?;
    enqueue(&mut rt, "local follow-up")?;
    pump_until(&mut rt, |s| {
        s.jobs.get(&1).is_some_and(|j| j.hold.is_some())
    })?;
    store.run(
        1,
        "elsewhere",
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )?;
    click(&mut rt, "now-1")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    assert!(!rt.state.active.queue.running);
    assert_eq!(rt.state.active.queue.items.len(), 1);
    assert_eq!(store.messages(1)?.len(), 4);
    assert_eq!(store.prompts("local follow-up")?, Vec::<String>::new());
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    click(&mut rt, "queued-1-0-undo")?;
    assert_eq!(rt.state.active.draft.text, "local follow-up");
    Ok(())
}

#[test]
fn undo_during_countdown_keeps_the_new_draft_and_queued_files_separate() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir)?;
    let store = Store::at(dir.path())?;
    let path = dir.path().join("note.txt");
    std::fs::write(&path, "queued only")?;
    let file = store.stage_file(&path)?;
    rt.state.active.files.push(file.clone());
    enqueue(&mut rt, "queued")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("still writing");
    rt.frame(0.);
    pump_until(&mut rt, |s| {
        s.jobs.get(&1).is_some_and(|j| j.hold.is_some())
    })?;
    click(&mut rt, "undo-send-1")?;
    let pane = &rt.state.active;
    assert_eq!(pane.draft.text, "still writing");
    assert_eq!(pane.files, vec![]);
    assert!(!pane.queue.running);
    let pending = pane.queue.items.front().context("withdrawn")?;
    assert_eq!(pending.prompt, "queued");
    assert_eq!(pending.files, [file]);
    assert_eq!(store.messages(1)?.len(), 2);
    Ok(())
}

#[test]
fn paused_queue_survives_restart_and_never_replays_itself() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir)?;
    enqueue(&mut rt, "waiting")?;
    click(&mut rt, "queue-toggle-1")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    rt.state.save_workspace()?;
    drop(rt);
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    assert!(!rt.state.active.queue.running);
    assert!(rt.state.jobs.is_empty());
    click(&mut rt, "queue-toggle-1")?;
    click(&mut rt, "undo-send-1")?;
    assert_eq!(rt.state.active.draft.text, "waiting");
    assert_eq!(Store::at(dir.path())?.messages(1)?.len(), 2);
    Ok(())
}

#[test]
fn escape_returns_a_paused_followup_after_the_original_turn_ends() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir)?;
    enqueue(&mut rt, "waiting")?;
    click(&mut rt, "queue-toggle-1")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    click(&mut rt, "pane-1/prompt")?;
    rt.key(Key::Escape.into());
    rt.frame(0.);
    assert_eq!(rt.state.active.draft.text, "waiting");
    assert!(rt.state.active.queue.is_empty());
    assert_eq!(Store::at(dir.path())?.messages(1)?.len(), 2);
    Ok(())
}

#[test]
fn stopping_pauses_the_queue_and_protects_an_existing_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir)?;
    enqueue(&mut rt, "do not send")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("in progress");
    rt.frame(0.);
    click(&mut rt, "queued-1-0-undo")?;
    assert_eq!(rt.state.active.draft.text, "in progress");
    assert!(!rt.state.active.queue.running);
    click(&mut rt, "queue-toggle-1")?;
    click(&mut rt, "pane-1/stop")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    assert!(!rt.state.active.queue.running);
    assert_eq!(rt.state.active.queue.items.len(), 1);
    assert_eq!(
        Store::at(dir.path())?.prompts("do not send")?,
        Vec::<String>::new()
    );
    Ok(())
}

#[test]
fn quit_during_a_hold_reopens_an_editable_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.paste("never sent");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.contains_key(&1))?;
    rt.update(Studio::quit);
    rt.frame(0.);
    click(&mut rt, "quit")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    drop(rt);
    let rt = open(&dir, (1420., 900.))?;
    assert_eq!(rt.state.active.draft.text, "never sent");
    assert!(Store::at(dir.path())?.messages(1)?.is_empty());
    Ok(())
}

#[test]
fn edit_while_working_keeps_the_other_panes_draft_and_sends_only_on_resume() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir)?;
    enqueue(&mut rt, "later")?;
    enqueue(&mut rt, "next")?;
    click(&mut rt, "queued-1-1-up")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("unsent");
    click(&mut rt, "pane-2/prompt")?;
    rt.paste("draft in second pane");
    rt.frame(0.);
    assert_eq!(rt.state.active.number, 2);
    click(&mut rt, "queued-1-0-edit")?;
    assert_eq!(rt.state.active.number, 1);
    assert_eq!(rt.state.editing.text, "next");
    assert_eq!(rt.presented_focus_key(), Some("edit"));
    assert!(!rt.state.jobs.get(&1).context("predecessor")?.stopping());
    rt.paste(" amended");
    rt.frame(0.);
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    let store = Store::at(dir.path())?;
    assert_eq!(store.messages(1)?.len(), 2);
    assert_eq!(rt.state.editing.text, "next amended");
    rt.key(rune::KeyEvent {
        key: Key::Enter,
        mods: rune::Mods::CMD,
    });
    rt.frame(0.);
    assert_eq!(rt.state.panel, None, "{:?}", rt.state.note);
    assert_eq!(rt.state.active.number, 1);
    let second = rt.state.pane(2).context("second pane")?;
    assert_eq!(second.draft.text, "draft in second pane");
    let original = &rt.state.active;
    assert!(!original.queue.running);
    assert_eq!(original.draft.text, "unsent");
    assert_eq!(
        original.queue.items.front().context("edited")?.prompt,
        "next amended"
    );
    assert_eq!(
        original.queue.items.back().context("other")?.prompt,
        "later"
    );
    assert_eq!(store.prompts("next")?, Vec::<String>::new());
    resume_amended(&mut rt, &store)
}

fn resume_amended(rt: &mut Runtime<Studio>, store: &Store) -> Result<()> {
    click(rt, "queue-toggle-1")?;
    click(rt, "now-1")?;
    pump_until(rt, |s| s.jobs.get(&1).is_some_and(|j| j.hold.is_some()))?;
    click(rt, "undo-send-1")?;
    assert_eq!(
        store
            .messages(1)?
            .iter()
            .filter(|m| m.role == "user")
            .map(|m| m.body.as_str())
            .collect::<Vec<_>>(),
        ["original", "next amended"]
    );
    assert!(store.messages(2)?.is_empty());
    Ok(())
}

fn attach_quote(rt: &mut Runtime<Studio>) {
    rt.state.active.quotes.push(
        omarchycode::Citation {
            thread: 1,
            source: omarchycode::QuoteSource::Message {
                message: 1,
                version: 0,
            },
            span: 0..8,
            text: "original".into(),
            prefix_hash: None,
            comment: "check".into(),
        }
        .into(),
    );
}

#[test]
fn edit_during_a_countdown_restores_the_head_and_preserves_quotes_files_and_order() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir)?;
    let store = Store::at(dir.path())?;
    enqueue(&mut rt, "hold me")?;
    let file = dir.path().join("notes.txt");
    std::fs::write(&file, "local secret")?;
    let staged = store.stage_file(&file)?;
    rt.state.active.files.push(staged.clone());
    attach_quote(&mut rt);
    enqueue(&mut rt, "ask")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("unrelated");
    rt.frame(0.);
    pump_until(&mut rt, |s| {
        s.jobs.get(&1).is_some_and(|j| j.hold.is_some())
    })?;
    let saved = rt
        .state
        .active
        .queue
        .items
        .front()
        .context("waiting")?
        .clone();
    click(&mut rt, "queued-1-0-edit")?;
    assert!(rt.state.jobs.is_empty());
    assert_eq!(rt.state.editing.text, "ask");
    rt.paste(" twice");
    rt.frame(0.);
    click(&mut rt, "queue-save")?;
    assert_eq!(rt.state.panel, None, "{:?}", rt.state.note);
    drop(rt);
    let rt = open(&dir, (940., 700.))?;
    let pane = &rt.state.active;
    assert_eq!(pane.draft.text, "unrelated");
    assert!(!pane.queue.running);
    assert_eq!(pane.queue.items.len(), 2);
    assert_eq!(pane.queue.items.front().context("first")?.prompt, "hold me");
    let item = pane.queue.items.back().context("second")?;
    assert_eq!(item.prompt, "> original\ncheck\n\nask twice");
    assert_eq!(item.files, [staged]);
    assert_eq!(item.quotes, saved.quotes);
    assert_eq!(
        serde_json::to_vec(&item.delivery)?,
        serde_json::to_vec(&saved.delivery)?
    );
    assert_eq!(store.prompts("ask twice")?, Vec::<String>::new());
    assert_eq!(store.messages(1)?.len(), 2);
    Ok(())
}

#[test]
fn invalid_edits_and_failed_save_do_not_replace_the_original() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir)?;
    enqueue(&mut rt, "original follow-up")?;
    click(&mut rt, "queued-1-0-edit")?;
    let panel = rt.state.panel;
    for bad in [
        "  ",
        "/github issues",
        "/brain run 1",
        "$organize-threads",
        "bad\0text",
    ] {
        rt.state.editing = rune::TextEdit::new(bad);
        click(&mut rt, "queue-save")?;
        assert_eq!(rt.state.panel, panel);
        assert!(rt.state.note.is_some());
    }
    rt.state.editing = rune::TextEdit::new("keep this");
    let session = rt.state.session.take();
    click(&mut rt, "queue-save")?;
    assert_eq!(rt.state.panel, panel);
    assert_eq!(rt.state.editing.text, "keep this");
    rt.state.session = session;
    rt.key(Key::Escape.into());
    rt.frame(0.);
    assert_eq!(rt.state.panel, None);
    assert!(!rt.state.active.queue.running);
    assert_eq!(
        rt.state.active.queue.items.front().context("queue")?.prompt,
        "original follow-up"
    );
    assert!(!rt.state.jobs.get(&1).context("working")?.stopping());
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    assert_eq!(Store::at(dir.path())?.messages(1)?.len(), 2);
    Ok(())
}

#[test]
fn a_delayed_save_cannot_commit_a_reopened_editor() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir)?;
    enqueue(&mut rt, "keep me")?;
    click(&mut rt, "queued-1-0-edit")?;
    let Some(crate::Panel::Queued(stale)) = rt.state.panel else {
        anyhow::bail!("missing editor")
    };
    rt.key(Key::Escape.into());
    rt.frame(0.);
    click(&mut rt, "queued-1-0-edit")?;
    rt.paste(" here");
    rt.frame(0.);
    let reopened = rt.state.panel;
    assert_ne!(reopened, Some(crate::Panel::Queued(stale)));
    rt.update(|s, tx| s.save_queued_edit(stale, tx));
    assert_eq!(rt.state.panel, reopened);
    assert_eq!(rt.state.editing.text, "keep me here");
    assert_eq!(
        rt.state.active.queue.items.front().context("queue")?.prompt,
        "keep me"
    );
    rt.key(Key::Escape.into());
    rt.frame(0.);
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    assert_eq!(Store::at(dir.path())?.messages(1)?.len(), 2);
    Ok(())
}

#[test]
fn early_edit_follows_its_worker_but_a_restored_item_does_not() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let mut rt = held(&dir)?;
    // Keep the worker waiting until the edit is open, with no scheduler race.
    let gate = rt
        .state
        .jobs
        .get_mut(&1)
        .context("held")?
        .hold
        .take()
        .context("gate")?;
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    enqueue(&mut rt, "new")?;
    let queue = &mut rt.state.active.queue;
    let before = serde_json::to_vec(&queue)?;
    let mut restored: super::Queue = serde_json::from_slice(&before)?;
    let mut old = restored.items.pop_front().context("restored item")?;
    assert!(old.awaiting.is_none());
    old.prompt = "earlier session".into();
    let original = old.delivery.clone();
    queue.items.push_back(old);
    rt.frame(0.);
    click(&mut rt, "queued-1-0-edit")?;
    rt.paste(" edit");
    rt.frame(0.);
    let job = rt.state.jobs.get_mut(&1).context("working")?;
    job.hold = Some(gate);
    assert!(job.dispatch());
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    click(&mut rt, "queue-save")?;
    assert_eq!(rt.state.panel, None);
    let queue = &rt.state.active.queue;
    assert!(!queue.running);
    assert_eq!(queue.items.back().context("old")?.delivery, original);
    let item = queue.items.front().context("edited")?;
    assert_eq!(item.prompt, "new edit");
    assert_ne!(item.delivery, original);
    assert_eq!(item.delivery, Some(store.delivery_target(1, "Echo")?));
    assert_eq!(store.messages(1)?.len(), 2);
    Ok(())
}
