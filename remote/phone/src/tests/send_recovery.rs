use super::*;

#[test]
fn a_changed_chat_allows_one_draft_without_retargeting_its_followups() -> Result<()> {
    let mut rt = active_chat()?;
    tap(&mut rt, "queue")?;
    rt.state.draft = TextEdit::new("wait here");
    tap(&mut rt, "queue")?;
    rt.state.draft = TextEdit::new("independent");
    finish(&mut rt, 2, true);
    rt.frame(0.);
    assert!(rt.find("toggle-queue").is_none() && rt.find("queue").is_none());
    tap(&mut rt, "follow-ups")?;
    tap(&mut rt, "back")?;
    tap(&mut rt, "send-draft")?;
    assert!(rt.state.busy);
    rt.update(|s, tx| {
        s.busy = false;
        s.gateway = None;
        s.sent(4, &"independent".to_owned().into(), tx);
    });
    rt.state.gateway = Some(Gateway::new("http://127.0.0.1:0", &"a".repeat(64))?);
    finish(&mut rt, 3, true);
    tap(&mut rt, "follow-ups")?;
    tap(&mut rt, "withdraw-0")?;
    assert_eq!(rt.state.draft.text, "  café 👋\n  ");
    assert!(
        rt.state
            .matches_front(&"wait here".to_owned().into(), target(1))
    );
    assert!(!rt.state.queue().context("paused")?.running && !rt.state.busy);
    Ok(())
}

#[test]
fn a_changed_destination_never_resumes_by_itself() -> Result<()> {
    let mut rt = active_chat()?;
    tap(&mut rt, "queue")?;
    rt.state.draft = TextEdit::new("check provider");
    let mut changed = target(1);
    changed.route = [99; 32];
    rt.update(|s, _| {
        s.transcript.delivery = Some(changed);
        s.advance_queue();
    });
    rt.frame(0.);
    assert!(rt.find("send-draft").is_none());
    rt.update(|s, _| {
        s.transcript.running = false;
        s.toggle_queue();
    });
    assert!(!rt.state.busy && !rt.state.queue().context("queue")?.running);
    assert!(rt.state.page == Page::Outbox);
    tap(&mut rt, "back")?;
    tap(&mut rt, "send-draft")?;
    assert!(rt.state.busy && !rt.state.queue().context("queue")?.running);
    assert_eq!(rt.state.draft.text, "check provider");
    assert!(
        rt.state
            .matches_front(&"  café 👋\n  ".to_owned().into(), target(1))
    );
    Ok(())
}

#[test]
fn an_upload_receipt_cannot_remove_files_from_a_revised_draft() -> Result<()> {
    let mut rt = phone_with_draft()?;
    rt.state.ws.file_uploads = true;
    tap(&mut rt, "attach")?;
    let item = rune::FileHandle::from_bytes("draft.txt", b"notes".to_vec());
    pick_fixture(&mut rt, "pick-files", Some(vec![item]))?;
    tap(&mut rt, "back")?;
    let prior = rt.state.pending();
    rt.state.draft = TextEdit::new("new question");
    let next = rt.state.pending();
    rt.update(|s, tx| {
        s.gateway = None;
        s.sent(4, &prior, tx);
    });
    assert_eq!(rt.state.pending(), next);
    Ok(())
}

#[test]
fn a_failed_private_write_sends_nothing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = phone_with_draft()?;
    let dest = dir.path().join("drafts");
    rt.state.restore_private(dest.clone());
    std::fs::create_dir(&dest)?;
    tap(&mut rt, "send")?;
    assert!(!rt.state.busy);
    assert_eq!(rt.state.draft.text, "  café 👋\n  ");
    assert!(rt.state.error.contains("save"));
    std::fs::remove_dir(&dest)?;
    tap(&mut rt, "send")?;
    assert!(rt.state.busy && dest.is_file());
    Ok(())
}

#[test]
fn withdrawing_a_followup_cannot_lose_it_on_a_failed_draft_save() -> Result<()> {
    let mut rt = active_chat()?;
    let dir = tempfile::tempdir()?;
    let dest = dir.path().join("private");
    rt.state.restore_private(dest.clone());
    rt.state.enqueue();
    let saved = dir.path().join("previous");
    std::fs::rename(&dest, &saved)?;
    std::fs::create_dir(&dest)?;
    rt.update(|s, tx| s.withdraw(0, tx));
    let queue = rt.state.queue().context("lost follow-up")?;
    assert!(!queue.running);
    assert_eq!(queue.items.front().context("head")?.text(), "  café 👋\n  ");
    assert!(rt.state.transcript.running && !rt.state.busy);
    std::fs::remove_dir(&dest)?;
    std::fs::rename(saved, &dest)?;
    let mut reopened = phone_with_draft()?;
    reopened.state.draft.clear();
    reopened.state.restore_private(dest.clone());
    assert!(!reopened.state.queue().context("paused")?.running);
    reopened.update(|s, tx| s.withdraw(0, tx));
    let restored = super::local_drafts(&dest, 5);
    assert_eq!(
        restored.saved.get(&4).context("new draft")?,
        "  café 👋
  "
    );
    assert!(restored.queues.is_empty());
    Ok(())
}

#[test]
fn closing_the_app_while_sending_leaves_a_private_draft() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = phone_with_draft()?;
    let file = dir.path().join("state");
    rt.state.restore_private(file.clone());
    tap(&mut rt, "send")?;
    assert!(rt.state.busy);
    drop(rt);
    let mut state = super::local_drafts(&file, 5);
    state.chat(4);
    assert!(state.queues.is_empty());
    assert_eq!(state.draft.text, "  café 👋\n  ");
    Ok(())
}

#[test]
fn direct_send_requires_the_latest_page_and_a_delivery_target() -> Result<()> {
    let mut rt = phone_with_draft()?;
    rt.state.transcript.delivery = None;
    tap(&mut rt, "send")?;
    assert!(!rt.state.busy && rt.state.error.contains("refresh"));
    rt.state.transcript.delivery = Some(target(1));
    rt.state.before = 9;
    tap(&mut rt, "send")?;
    assert!(!rt.state.busy);
    rt.state.before = 0;
    tap(&mut rt, "send")?;
    assert!(rt.state.busy);
    Ok(())
}
