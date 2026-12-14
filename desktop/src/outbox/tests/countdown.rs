use super::{attach_quote, click, enqueue, held, open, pump_until, working};
use anyhow::{Context, Result};
use omarchycode::Store;

#[test]
fn competing_first_turn_keeps_both_drafts_private_across_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = held(&dir)?;
    let store = Store::at(dir.path())?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("next thought");
    rt.frame(0.);
    store.run(
        1,
        "elsewhere",
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )?;
    click(&mut rt, "now-1")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    assert!(
        rt.state
            .note
            .as_deref()
            .is_some_and(|s| s.contains("Another turn"))
    );
    drop(rt);
    let rt = open(&dir, (1420., 900.))?;
    let pane = &rt.state.active;
    assert_eq!(pane.draft.text, "next thought");
    assert!(!pane.queue.running);
    let paused = pane.queue.items.front().context("first draft")?;
    assert_eq!(paused.prompt, "original");
    assert!(paused.delivery.is_none());
    assert_eq!(store.messages(1)?.len(), 2);
    assert_eq!(store.prompts("original")?, Vec::<String>::new());
    Ok(())
}

#[test]
fn organizer_change_restores_a_reviewable_draft_without_sending() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = super::workspace(&dir, 2)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.state.active.organizer = true;
    let prompt = "$organize-threads Review project names";
    rt.paste(prompt);
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.contains_key(&1))?;
    assert!(rt.state.jobs.get(&1).context("first send")?.input.organizer);
    std::fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Echo","command":"wc","args":["-c"]}]"#,
    )?;
    click(&mut rt, "now-1")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    assert!(
        rt.state
            .note
            .as_deref()
            .is_some_and(|s| s.contains("Destination changed"))
    );
    assert!(rt.state.active.organizing());
    assert_eq!(rt.state.active.draft.text, prompt);
    assert_eq!(Store::at(dir.path())?.messages(1)?.len(), 0);
    Ok(())
}

#[test]
fn only_a_new_send_can_confirm_the_changed_connection() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = held(&dir)?;
    let store = Store::at(dir.path())?;
    std::fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Echo","command":"wc","args":["-c"]}]"#,
    )?;
    click(&mut rt, "now-1")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    assert!(store.messages(1)?.is_empty() && store.prompts("original")?.is_empty());
    assert_eq!(rt.state.active.draft.text, "original");
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.contains_key(&1))?;
    click(&mut rt, "now-1")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    assert_eq!(store.messages(1)?.len(), 2);
    assert_eq!(store.prompts("original")?, ["original"]);
    Ok(())
}

#[test]
fn cold_start_during_first_countdown_recovers_unsent_text() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rt = held(&dir)?;
    drop(rt);
    let rt = open(&dir, (900., 700.))?;
    assert_eq!(rt.state.active.draft.text, "original");
    assert!(rt.state.jobs.is_empty());
    let store = Store::at(dir.path())?;
    assert!(store.messages(1)?.is_empty() && store.prompts("original")?.is_empty());
    Ok(())
}

#[test]
fn cold_start_during_followup_recovers_the_entire_queue() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let mut rt = working(&dir)?;
    let path = dir.path().join("private.txt");
    std::fs::write(&path, "local")?;
    let file = store.stage_file(&path)?;
    std::fs::remove_file(path)?;
    rt.state.active.files.push(file.clone());
    attach_quote(&mut rt);
    enqueue(&mut rt, "do not send")?;
    enqueue(&mut rt, "after")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("still typing");
    rt.frame(0.);
    pump_until(&mut rt, |s| {
        s.jobs.get(&1).is_some_and(|job| job.hold.is_some())
    })?;
    drop(rt);
    let rt = open(&dir, (900., 700.))?;
    let pane = &rt.state.active;
    assert_eq!(pane.draft.text, "still typing");
    assert!(!pane.queue.running && rt.state.jobs.is_empty());
    assert_eq!(pane.queue.items.len(), 2);
    let input = pane.queue.items.front().context("lost queued prompt")?;
    assert!(input.prompt.ends_with("do not send"));
    assert_eq!(input.files, [file]);
    assert_eq!(input.quotes.len(), 1);
    assert_eq!(pane.queue.items.back().context("next")?.prompt, "after");
    assert_eq!(store.messages(1)?.len(), 2);
    assert_eq!(store.prompts("do not send")?, Vec::<String>::new());
    Ok(())
}

#[test]
fn delayed_send_now_does_not_release_the_replacement() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = held(&dir)?;
    let (x, y) = rt.find("now-1").context("send now")?;
    rt.pointer_down(x, y);
    rt.update(|s, tx| {
        s.undo_held(1, tx);
        s.submit();
        tx.settle();
    });
    pump_until(&mut rt, |s| {
        s.jobs.get(&1).is_some_and(|job| job.hold.is_some())
    })?;
    rt.frame(0.);
    rt.pointer_up(x, y);
    rt.frame(0.);
    assert!(rt.state.jobs.get(&1).is_some_and(|job| job.hold.is_some()));
    assert!(Store::at(dir.path())?.messages(1)?.is_empty());
    Ok(())
}

#[test]
fn releasing_a_second_pane_preserves_the_first_countdown() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = held(&dir)?;
    click(&mut rt, "pane-2/prompt")?;
    rt.paste("second pane");
    rt.frame(0.);
    click(&mut rt, "pane-2/send")?;
    pump_until(&mut rt, |s| s.jobs.contains_key(&2))?;
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    click(&mut rt, "now-2")?;
    assert!(rt.state.jobs.get(&2).context("second send")?.hold.is_none());
    pump_until(&mut rt, |s| !s.jobs.contains_key(&2))?;
    assert!(
        rt.state
            .jobs
            .get(&1)
            .context("first countdown")?
            .hold
            .is_some()
    );
    drop(rt);
    let rt = open(&dir, (1420., 900.))?;
    assert_eq!(rt.state.pane(1).context("first")?.draft.text, "original");
    let second = rt.state.pane(2).context("second")?;
    assert!(second.draft.text.is_empty() && second.queue.is_empty());
    let store = Store::at(dir.path())?;
    assert!(store.messages(1)?.is_empty());
    assert_eq!(store.messages(2)?.len(), 2);
    Ok(())
}

#[test]
fn a_failed_session_write_cannot_release_a_worker() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = held(&dir)?;
    let session = rt.state.session.take();
    click(&mut rt, "now-1")?;
    assert!(rt.state.jobs.is_empty());
    assert_eq!(rt.state.active.draft.text, "original");
    assert!(
        rt.state
            .note
            .as_deref()
            .is_some_and(|s| s.contains("Send canceled"))
    );
    rt.state.session = session;
    drop(rt);
    let rt = open(&dir, (900., 700.))?;
    assert_eq!(rt.state.active.draft.text, "original");
    assert!(Store::at(dir.path())?.messages(1)?.is_empty());
    Ok(())
}

#[test]
fn undo_a_direct_send_keeps_new_draft_and_attachments_separate() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = held(&dir)?;
    let store = Store::at(dir.path())?;
    let path = dir.path().join("other.txt");
    std::fs::write(&path, "unrelated")?;
    let file = store.stage_file(&path)?;
    rt.state.active.files.push(file.clone());
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("private");
    rt.frame(0.);
    click(&mut rt, "undo-send-1")?;
    let pane = &rt.state.active;
    assert_eq!(pane.draft.text, "private");
    assert_eq!(pane.files, [file]);
    let saved = pane.queue.items.front().context("private draft")?;
    assert_eq!(saved.prompt, "original");
    assert!(saved.files.is_empty() && saved.delivery.is_none());
    click(&mut rt, "queue-toggle-1")?;
    assert!(!rt.state.active.queue.running && rt.state.jobs.is_empty());
    assert!(store.messages(1)?.is_empty());
    Ok(())
}

#[test]
fn undo_files_only_restores_the_users_exact_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = super::workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    let path = dir.path().join("notes.txt");
    std::fs::write(&path, "local")?;
    let file = Store::at(dir.path())?.stage_file(&path)?;
    rt.state.active.files.push(file.clone());
    rt.paste("  ");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.contains_key(&1))?;
    assert_eq!(rt.state.active.draft.text, "");
    click(&mut rt, "undo-send-1")?;
    drop(rt);
    let rt = open(&dir, (900., 700.))?;
    assert_eq!(rt.state.active.files, [file]);
    assert_eq!(rt.state.active.draft.text, "  ");
    assert!(Store::at(dir.path())?.messages(1)?.is_empty());
    Ok(())
}

#[test]
fn delayed_withdraw_cannot_take_another_queued_item() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir)?;
    enqueue(&mut rt, "alpha")?;
    enqueue(&mut rt, "beta")?;
    let (x, y) = rt.find("queued-1-0-undo").context("withdraw")?;
    rt.pointer_down(x, y);
    rt.update(|s, tx| {
        let version = s.active.queue.version;
        s.queue_input(1, version, super::super::Input::Later(0), tx);
        tx.settle();
    });
    rt.frame(0.);
    rt.pointer_up(x, y);
    rt.frame(0.);
    assert_eq!(rt.state.active.queue.items.len(), 2);
    assert_eq!(
        rt.state.active.queue.items.front().context("head")?.prompt,
        "beta"
    );
    assert_eq!(rt.state.active.draft.text, "");
    Ok(())
}

#[test]
fn releasing_undo_after_dispatch_cannot_stop_the_running_turn() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = held(&dir)?;
    let (x, y) = rt.find("pane-1/stop").context("undo")?;
    let worker = rt.state.jobs.get(&1).context("held")?.handle.thread().id();
    rt.pointer_down(x, y);
    rt.update(|s, tx| {
        s.now_pressed(1, worker);
        tx.settle();
    });
    rt.frame(0.);
    rt.pointer_up(x, y);
    rt.frame(0.);
    assert!(!rt.state.jobs.get(&1).context("running")?.stopping());
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    assert_eq!(Store::at(dir.path())?.messages(1)?.len(), 2);
    Ok(())
}

#[test]
fn undo_has_room_beside_eight_paused_followups() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = working(&dir)?;
    for i in 0..8 {
        enqueue(&mut rt, &format!("queued {i}"))?;
    }
    click(&mut rt, "queue-toggle-1")?;
    pump_until(&mut rt, |s| s.jobs.is_empty())?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("wrong thread");
    rt.frame(0.);
    click(&mut rt, "pane-1/send")?;
    pump_until(&mut rt, |s| s.jobs.contains_key(&1))?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("new draft");
    rt.frame(0.);
    click(&mut rt, "undo-send-1")?;
    drop(rt);
    let rt = open(&dir, (1420., 900.))?;
    let pane = &rt.state.active;
    assert_eq!(pane.draft.text, "new draft");
    assert_eq!(pane.queue.items.len(), 9);
    assert_eq!(
        pane.queue.items.front().context("recovery")?.prompt,
        "wrong thread"
    );
    assert_eq!(pane.queue.items.back().context("last")?.prompt, "queued 7");
    assert!(!pane.queue.running && rt.state.jobs.is_empty());
    assert_eq!(Store::at(dir.path())?.messages(1)?.len(), 2);
    Ok(())
}
