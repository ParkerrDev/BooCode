use super::*;
use anyhow::{Context, Result};
use rune::{Env, Runtime};

fn tap(rt: &mut Runtime<State>, key: &str) -> Result<()> {
    // The message field takes a moment to fit its text.
    for _ in 0..3 {
        rt.frame(0.4);
    }
    let (x, y) = rt.find(key).with_context(|| format!("Missing {key}"))?;
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
    Ok(())
}

#[test]
fn a_draft_survives_navigation_until_explicitly_discarded() -> Result<()> {
    let mut state = State::initial();
    state.ws = serde_json::from_str(
        r#"{
        "projects":[{"id":5,"name":"Notes"}],
        "threads":[{"id":4,"project":5,"title":"Review","provider":"Echo","status":"idle"}],
        "providers":[],"control":true,"prompts":["Check the build"]
    }"#,
    )?;
    state.page = Page::Projects;
    let mut rt = Runtime::new(state, view::screen, (393.0, 852.0), Env::new(true, 3.0));
    rt.set_safe_area([59.0, 0.0, 34.0, 0.0]);
    tap(&mut rt, "thread-4")?;
    rt.update(|state, _| state.page = Page::Catalog);
    tap(&mut rt, "prompt-0")?;
    assert_eq!(rt.state.draft.text, "Check the build");
    rt.set_keyboard_inset(310.0);
    tap(&mut rt, "back")?;
    rt.set_keyboard_inset(0.0);
    tap(&mut rt, "thread-4")?;
    assert_eq!(rt.state.draft.text, "Check the build");
    tap(&mut rt, "back")?;
    tap(&mut rt, "tab-settings")?;
    tap(&mut rt, "leave")?;
    assert!(rt.state.page == Page::Disconnect);
    tap(&mut rt, "disconnect")?;
    assert!(rt.state.draft.text.is_empty() && rt.state.saved.is_empty());
    Ok(())
}

#[test]
fn rewind_requires_a_visible_current_prompt_and_permission_to_stop() -> Result<()> {
    let mut s = State::initial();
    s.page = Page::Tree;
    s.thread = 1;
    s.transcript = serde_json::from_str(
        r#"{
        "running":false, "rewind":{"thread":1,"prompt":3,"turn":"abc","revision":0},
        "messages":[{"id":3,"role":"user","body":"wrong chat","edited":false,"version":0}]
    }"#,
    )?;
    let mut rt = Runtime::new(s, view::screen, (320.0, 650.0), Env::new(true, 2.0));
    let mut shown = |change: fn(&mut State)| {
        rt.update(|s, _| change(s));
        rt.frame(0.0);
        rt.find("rewind").is_some()
    };
    assert!(!shown(|_| {}));
    assert!(shown(|s| s.ws.control = true));
    assert!(!shown(|s| s.before = 7));
    assert!(!shown(|s| {
        s.before = 0;
        s.transcript.running = true;
    }));
    assert!(!shown(|s| s.transcript.turn = Some("different".into())));
    assert!(shown(|s| s.transcript.turn = Some("abc".into())));
    assert!(!shown(|s| s.transcript.stopping = true));
    assert!(!shown(|s| {
        s.transcript.stopping = false;
        s.thread = 2;
    }));
    assert!(!shown(|s| {
        s.thread = 1;
        s.transcript.messages.clear();
    }));
    Ok(())
}

#[test]
fn read_only_threads_hide_all_mutations() -> Result<()> {
    let mut state = State::initial();
    state.page = Page::Chat;
    state.transcript = serde_json::from_str(
        r#"{"running":false,"messages":[{"id":1,"role":"assistant","body":"Result","edited":true,"version":4}]}"#,
    )?;
    let mut rt = Runtime::new(state, view::screen, (320.0, 650.0), Env::new(false, 2.0));
    rt.frame(0.0);
    assert!(rt.find("edit-1").is_none() && rt.find("send").is_none());
    rt.update(|state, _| state.ws.control = true);
    tap(&mut rt, "edit-1")?;
    assert!(rt.state.page == Page::Editor(1, 4));
    assert_eq!(rt.state.edits.text, "Result");
    Ok(())
}

#[test]
fn credentials_must_go_to_one_private_origin() {
    let key = "a".repeat(64);
    assert!(Gateway::new("https://example.test", &key).is_ok());
    for server in [
        "http://example.test",
        "https://user@example.test",
        "https://example.test/api",
        "https://example.test/?k=test",
    ] {
        assert!(Gateway::new(server, &key).is_err());
    }
    assert!(Gateway::new("https://example.test", "short").is_err());
}

#[test]
fn scanned_links_require_a_tap_and_cannot_replace_an_active_session() -> Result<()> {
    let mut rt = Runtime::new(
        State::initial(),
        view::screen,
        (393., 852.),
        Env::new(true, 3.),
    );
    let make = |scope: &str, origin: &str| {
        format!(
            "pbraincode://pair#1~{scope}~{}~{}~{origin}~https://remote.test",
            "0".repeat(32),
            "a".repeat(64)
        )
    };
    for (scope, origin) in [
        ("sync", "https://desk.local"),
        ("control", "http://desk.local"),
        ("view", "https://user@desk.local"),
        ("control", "https://example.org"),
    ] {
        rt.update(|s, tx| s.scan(&make(scope, origin), tx));
        assert!(rt.state.invitation.is_none());
    }
    let url = make("view", "https://desk.local");
    rt.update(|s, tx| s.scan(&url, tx));
    rt.frame(0.);
    assert!(rt.find("pair").is_some() && rt.find("key").is_none());
    assert!(!rt.state.busy && rt.state.gateway.is_none());
    tap(&mut rt, "cancel-pair")?;
    assert!(rt.state.invitation.is_none());
    rt.update(|s, tx| {
        s.page = Page::Projects;
        s.scan(&url, tx);
    });
    assert!(rt.state.invitation.is_none());
    Ok(())
}

#[test]
fn qr_failed_first_read_keeps_both_routes_and_the_redeemed_grant() -> Result<()> {
    let url = format!(
        "tasto://pair#1~view~{}~{}~https://desk.local~https://remote.test",
        "0".repeat(32),
        "a".repeat(64)
    );
    let mut paired = link::Link::parse(&url, false)?;
    let session = "b".repeat(64);
    paired.accept(link::Grant {
        claim: paired.claim(),
        key: session.clone(),
    })?;
    let mut state = State::initial();
    state.gateway = Some(Gateway::Paired(paired));
    state.failed(&anyhow::anyhow!("Network changed"));
    let mut rt = Runtime::new(state, view::screen, (393., 852.), Env::new(true, 3.));
    rt.update(|s, tx| s.scan(&url, tx));
    rt.frame(0.);
    assert!(rt.find("retry-workspace").is_some() && rt.find("disconnect").is_some());
    assert!(rt.find("key").is_none() && rt.state.invitation.is_none());
    let Some(Gateway::Paired(link)) = &rt.state.gateway else {
        anyhow::bail!("Lost the paired session")
    };
    assert_eq!(link.secret, session);
    assert_eq!(link.local, "https://desk.local");
    assert_eq!(link.fallback.as_deref(), Some("https://remote.test"));
    Ok(())
}

#[test]
fn saved_rows_append_to_current_input_and_ignore_another_project() -> Result<()> {
    let mut state = State::initial();
    state.ws = serde_json::from_str(
        r#"{"projects":[{"id":9,"name":"Notes"}],"threads":[{"id":6,"project":9,"title":"Run","provider":"Local","status":"idle"}],
        "providers":[],"prompts":[],"control":true,"project_drafts":true}"#,
    )?;
    state.thread = 6;
    state.page = Page::Catalog;
    state.draft = TextEdit::new("More typing");
    let mut rt = Runtime::new(state, view::screen, (390., 844.), Env::new(true, 3.));
    rt.frame(0.);
    assert!(rt.find("project-drafts").is_some() && rt.find("save-draft").is_some());
    rt.update(|s, tx| {
        s.accept(
            Reply::Drafts(3, net::DraftOperation::List(0), net::DraftPage::default()),
            tx,
        );
    });
    assert!(rt.state.page == Page::Catalog);
    rt.update(|s, tx| {
        let row = net::Draft {
            parallel: false,
            seq: 1,
            id: "a".repeat(32),
            body: "Saved text".into(),
        };
        s.accept(
            Reply::Drafts(
                9,
                net::DraftOperation::Save("Saved text".into()),
                net::DraftPage {
                    rows: vec![row],
                    undo: None,
                },
            ),
            tx,
        );
    });
    assert_eq!(rt.state.draft.text, "More typing");
    assert!(rt.find("draft-edit-0").is_none());
    rt.update(|s, _| s.ws.draft_edits = Some(1));
    rt.frame(0.);
    tap(&mut rt, "draft-edit-0")?;
    assert_eq!(rt.state.shelf.editor.text, "Saved text");
    rt.update(|s, _| {
        s.shelf.editor.insert(" changes");
        s.failed(&anyhow::anyhow!("offline"));
    });
    assert!(rt.state.shelf.editor.text.contains("changes"));
    tap(&mut rt, "back")?;
    assert_eq!(rt.state.draft.text, "More typing");
    tap(&mut rt, "draft-0")?;
    assert_eq!(rt.state.draft.text, "More typing\nSaved text");
    assert!(rt.state.page == Page::Chat);
    Ok(())
}

fn phone_with_draft() -> Result<Runtime<State>> {
    let mut state = State::initial();
    state.ws = serde_json::from_str(
        r#"{"projects":[{"id":5,"name":"Notes"}],
        "threads":[{"id":4,"project":5,"title":"Review","provider":"Echo","status":"idle"},
                   {"id":7,"project":5,"title":"Other","provider":"Echo","status":"idle"}],
        "providers":[],"control":true,"prompts":[]}"#,
    )?;
    state.thread = 4;
    state.page = Page::Chat;
    state.gateway = Some(Gateway::new("http://127.0.0.1:0", &"a".repeat(64))?);
    state.transcript.delivery = Some(target(1));
    state.draft = TextEdit::new("  café 👋\n  ");
    let mut rt = Runtime::new(state, view::screen, (320., 660.), Env::new(true, 2.));
    rt.set_safe_area([45., 0., 24., 0.]);
    Ok(rt)
}

#[test]
fn undo_preserves_whitespace_and_ignores_a_stale_release() -> Result<()> {
    let mut rt = phone_with_draft()?;
    tap(&mut rt, "send")?;
    let started = rt.state.held.as_ref().context("Missing hold")?.started;
    assert!(!rt.state.busy && rt.find("send-now").is_some());
    let last_tick = started
        .checked_add(Duration::from_millis(2999))
        .context("Instant overflow")?;
    rt.update(|s, tx| {
        assert!(s.poll_send(last_tick, tx));
    });
    assert_eq!(rt.state.held.as_ref().map(|h| h.seconds), Some(1));
    tap(&mut rt, "undo-send")?;
    assert_eq!(rt.state.draft.text, "  café 👋\n  ");
    assert!(!rt.state.busy && rt.find("draft").is_some());
    tap(&mut rt, "send")?;
    rt.update(|s, _| s.send_now(started));
    assert!(!rt.state.busy && rt.state.held.is_some());
    tap(&mut rt, "undo-send")?;
    Ok(())
}

#[test]
fn interrupted_sends_cannot_resume_after_a_change_of_context() -> Result<()> {
    let changes: [fn(&mut State, &mut Tx); 7] = [
        |s, tx| s.attention(false, tx),
        |s, _| s.disconnect(),
        |s, _| s.ws.control = false,
        |s, _| s.thread = 7,
        |s, _| s.draft = TextEdit::new("edited"),
        |s, _| s.transcript.running = true,
        |s, _| s.page = Page::Tree,
    ];
    for change in changes {
        let mut rt = phone_with_draft()?;
        tap(&mut rt, "send")?;
        let started = rt.state.held.as_ref().context("Missing hold")?.started;
        let deadline = started
            .checked_add(send_grace::SEND_GRACE)
            .context("Instant overflow")?;
        rt.update(|s, tx| {
            change(s, tx);
            s.poll_send(deadline, tx);
            s.send_now(started);
        });
        assert!(!rt.state.busy && rt.state.held.is_none());
    }
    Ok(())
}

#[test]
fn delivery_acknowledgments_belong_to_the_original_thread_and_text() -> Result<()> {
    let mut rt = phone_with_draft()?;
    rt.update(|s, tx| s.accept(Reply::Sent(7, s.draft.text.clone().into()), tx));
    assert_eq!(rt.state.draft.text, "  café 👋\n  ");
    assert!(!rt.state.busy);
    rt.update(|s, tx| {
        s.gateway = None;
        s.accept(Reply::Sent(4, "earlier input".to_owned().into()), tx);
    });
    assert_eq!(rt.state.draft.text, "  café 👋\n  ");
    rt.update(|s, tx| s.accept(Reply::Sent(4, s.draft.text.clone().into()), tx));
    assert_eq!(rt.state.draft.text, "");
    Ok(())
}

#[test]
fn desktop_only_commands_never_enter_the_mobile_run_queue() -> Result<()> {
    let mut rt = phone_with_draft()?;
    for command in ["  /brain ask", "/github review"] {
        rt.update(|s, _| s.draft = TextEdit::new(command));
        tap(&mut rt, "send")?;
        assert!(rt.state.held.is_none() && !rt.state.busy);
        assert!(rt.state.error.contains("computer"));
        assert_eq!(rt.state.draft.text, command);
    }
    Ok(())
}

fn target(turn: u8) -> net::Delivery {
    net::Delivery {
        route: [9; 32],
        after: Some([turn; 32]),
    }
}

fn active_chat() -> Result<Runtime<State>> {
    let mut rt = phone_with_draft()?;
    rt.update(|s, _| {
        s.transcript.running = true;
        s.transcript.delivery = Some(target(1));
        s.transcript.turn = Some("running".into());
    });
    Ok(rt)
}

fn finish(rt: &mut Runtime<State>, turn: u8, success: bool) {
    rt.update(|s, tx| {
        let page = Transcript {
            succeeded: success,
            delivery: Some(target(turn)),
            ..Transcript::default()
        };
        s.accept(Reply::Messages(4, 0, page), tx);
    });
}

#[test]
fn automatic_refresh_keeps_queue_and_undo_responsive() -> Result<()> {
    let mut rt = active_chat()?;
    let due = Instant::now()
        .checked_sub(Duration::from_secs(3))
        .context("time")?;
    rt.update(|s, tx| {
        s.refresh = Some(due);
        assert!(s.poll(tx));
        assert!(s.worker.is_busy() && !s.busy);
        assert_eq!(s.refresh, Some(due));
    });
    tap(&mut rt, "queue")?;
    assert!(
        rt.state
            .matches_front(&"  café 👋\n  ".to_owned().into(), target(1))
    );
    tap(&mut rt, "withdraw-last")?;
    assert!(rt.state.queues.is_empty());
    assert_eq!(rt.state.draft.text, "  café 👋\n  ");
    Ok(())
}

#[test]
fn phone_queue_reorders_and_withdraws_without_stopping_the_provider() -> Result<()> {
    let mut rt = active_chat()?;
    rt.set_keyboard_inset(276.);
    tap(&mut rt, "queue")?;
    rt.update(|s, _| s.draft = TextEdit::new("next"));
    tap(&mut rt, "queue")?;
    tap(&mut rt, "follow-ups")?;
    rt.set_keyboard_inset(0.);
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    tap(&mut rt, "earlier-1")?;
    assert!(rt.state.matches_front(&"next".to_owned().into(), target(1)));
    tap(&mut rt, "withdraw-0")?;
    assert_eq!(rt.state.draft.text, "next");
    let queue = rt.state.queue().context("queued first")?;
    assert_eq!(
        queue.items.front().map(files::Pending::text),
        Some("  café 👋\n  ")
    );
    assert!(!queue.running && rt.state.transcript.running && !rt.state.busy);
    rt.update(|s, tx| {
        s.draft.clear();
        assert!(s.escape_send(&rune::Key::Escape.into(), tx));
    });
    rt.frame(0.);
    assert_eq!(rt.state.draft.text, "  café 👋\n  ");
    assert!(rt.state.queues.is_empty() && rt.state.transcript.running);
    Ok(())
}

#[test]
fn queue_countdown_preserves_new_typing_even_if_the_body_matches() -> Result<()> {
    let mut rt = active_chat()?;
    tap(&mut rt, "queue")?;
    rt.update(|s, _| s.draft = TextEdit::new("  café 👋\n  "));
    finish(&mut rt, 1, true);
    let started = rt.state.held.as_ref().context("countdown")?.started;
    tap(&mut rt, "undo-send")?;
    assert_eq!(rt.state.draft.text, "  café 👋\n  ");
    assert!(!rt.state.queue().context("queue")?.running);
    rt.update(|s, _| s.send_now(started));
    assert!(!rt.state.busy);
    Ok(())
}

#[test]
fn received_turn_advances_only_its_own_queue_and_never_erases_a_draft() -> Result<()> {
    let mut rt = active_chat()?;
    tap(&mut rt, "queue")?;
    rt.update(|s, _| s.draft = TextEdit::new("next"));
    tap(&mut rt, "queue")?;
    rt.update(|s, tx| {
        s.gateway = None;
        s.draft = TextEdit::new("  café 👋\n  ");
        for (id, prior) in [(7, 1), (4, 7)] {
            s.accept(
                Reply::Delivered(id, s.draft.text.clone().into(), target(prior), target(2)),
                tx,
            );
        }
        assert_eq!(s.queue().map(|q| q.items.len()), Some(2));
        s.accept(
            Reply::Delivered(4, s.draft.text.clone().into(), target(1), target(2)),
            tx,
        );
    });
    assert_eq!(rt.state.draft.text, "  café 👋\n  ");
    assert!(rt.state.matches_front(&"next".to_owned().into(), target(2)));
    Ok(())
}

#[test]
fn failed_foreign_or_interrupted_turns_cannot_auto_send() -> Result<()> {
    for (turn, success, interrupt) in [(1, false, false), (2, true, false), (1, true, true)] {
        let mut rt = active_chat()?;
        tap(&mut rt, "queue")?;
        if interrupt {
            rt.update(|s, tx| s.attention(false, tx));
        }
        finish(&mut rt, turn, success);
        assert!(!rt.state.busy && rt.state.held.is_none());
        assert!(!rt.state.queue().context("paused queue")?.running);
    }
    Ok(())
}

#[test]
fn navigating_between_threads_pauses_and_separates_their_queues() -> Result<()> {
    let mut rt = active_chat()?;
    tap(&mut rt, "queue")?;
    finish(&mut rt, 1, true);
    rt.update(|s, _| s.gateway = None);
    tap(&mut rt, "back")?;
    tap(&mut rt, "thread-7")?;
    assert!(rt.state.queue().is_none() && rt.state.held.is_none());
    tap(&mut rt, "back")?;
    tap(&mut rt, "thread-4")?;
    assert!(!rt.state.queue().context("restored")?.running);
    tap(&mut rt, "back")?;
    tap(&mut rt, "tab-settings")?;
    tap(&mut rt, "leave")?;
    assert!(rt.state.page == Page::Disconnect);
    tap(&mut rt, "disconnect")?;
    assert!(rt.state.queues.is_empty());
    Ok(())
}

#[test]
fn queue_storage_errors_and_capacity_never_discard_the_editor() -> Result<()> {
    let mut rt = active_chat()?;
    rt.update(|s, _| {
        s.queue_file = queue_file::Archive::Unavailable;
        s.enqueue();
        assert!(s.queue().is_none());
        assert_eq!(s.draft.text, "  café 👋\n  ");
        s.queue_file = queue_file::Archive::Session;
        for i in 0..=outbox::LIMIT {
            s.draft = TextEdit::new(i.to_string());
            s.enqueue();
        }
        assert_eq!(s.draft.text, "8");
        assert_eq!(s.queue().map(|q| q.items.len()), Some(8));
    });
    Ok(())
}

fn pick_fixture(
    rt: &mut Runtime<State>,
    key: &str,
    handles: Option<Vec<rune::FileHandle>>,
) -> Result<()> {
    tap(rt, key)?;
    rt.resolve_file_dialog_handles(handles)?;
    for _ in 0..200 {
        rt.update(|s, tx| {
            s.poll(tx);
        });
        rt.frame(0.02);
        if !rt.state.busy {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    anyhow::bail!("File copy timed out")
}

#[test]
fn phone_attachment_picker_keeps_snapshots_and_undo_returns_the_whole_draft() -> Result<()> {
    use rune::FileHandle;
    let mut rt = phone_with_draft()?;
    rt.frame(0.);
    assert!(rt.find("attach").is_none());
    rt.update(|s, _| {
        s.ws.file_uploads = true;
        s.transcript.delivery = Some(target(1));
    });
    rt.frame(0.25);
    tap(&mut rt, "attach")?;
    assert!(rt.state.page == Page::Files);
    pick_fixture(&mut rt, "pick-photos", None).context("Cancel photo picker")?;
    assert_eq!(rt.state.selected(), []);
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("readme.txt");
    std::fs::write(&path, "before")?;
    pick_fixture(
        &mut rt,
        "pick-files",
        Some(vec![FileHandle::from_path(path.clone())]),
    )?;
    std::fs::write(&path, "after")?;
    let photo = FileHandle::from_bytes("photo.jpeg", vec![255, 216, 255, 0, 42]);
    pick_fixture(&mut rt, "pick-photos", Some(vec![photo])).context("Add photo")?;
    assert_eq!(rt.state.selected().len(), 2, "{}", rt.state.error);
    let original = rt.state.pending();
    let upload = rt
        .state
        .dispatch(original.clone(), false)
        .context("upload")?;
    let file = upload.item.parts().first().context("file")?;
    assert_eq!(std::fs::read(upload.dir.join(&file.digest))?, b"before");
    tap(&mut rt, "back")?;
    tap(&mut rt, "send")?;
    tap(&mut rt, "undo-send")?;
    assert_eq!(rt.state.pending(), original);
    rt.frame(0.25);
    tap(&mut rt, "attach")?;
    assert!(rt.state.page == Page::Files);
    tap(&mut rt, "remove-file-0")?;
    assert!(!upload.dir.join(&file.digest).exists());
    tap(&mut rt, "back")?;
    rt.update(|s, tx| {
        s.gateway = None;
        s.accept(Reply::Sent(4, original), tx);
    });
    assert_eq!(rt.state.selected().len(), 1);
    assert_eq!(rt.state.draft.text, "  café 👋\n  ");
    Ok(())
}

#[test]
fn queued_attachments_move_restore_and_cannot_fall_back_to_text() -> Result<()> {
    let mut rt = active_chat()?;
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("queue.json");
    rt.update(|s, _| {
        s.ws.file_uploads = true;
        s.queue_file = queue_file::Archive::Paired(file.clone());
    });
    tap(&mut rt, "attach")?;
    let item = rune::FileHandle::from_bytes("snapshot.txt", b"first".to_vec());
    pick_fixture(&mut rt, "pick-files", Some(vec![item]))?;
    let first = rt.state.pending();
    let upload = rt.state.dispatch(first.clone(), true).context("upload")?;
    let part = first.parts().first().context("file")?;
    let copy = upload.dir.join(&part.digest);
    tap(&mut rt, "back")?;
    tap(&mut rt, "queue")?;
    rt.update(|s, _| s.draft = TextEdit::new("second"));
    tap(&mut rt, "queue")?;
    tap(&mut rt, "follow-ups")?;
    tap(&mut rt, "later-0")?;
    tap(&mut rt, "edit-queued-1")?;
    rt.paste("with file");
    tap(&mut rt, "queue-save")?;
    let mut first = first;
    first.replace_text("  café 👋\n  with file".into());
    let queues = queue_file::load(&file)?;
    rt.update(|s, _| {
        s.queues = queues;
        s.ws.file_uploads = false;
    });
    assert!(!rt.state.queue().context("paused")?.running);
    tap(&mut rt, "withdraw-1")?;
    assert_eq!(rt.state.pending(), first);
    assert!(rt.state.dispatch(first.clone(), true).is_none());
    std::fs::remove_file(&copy)?;
    assert!(upload.stream().is_err());
    rt.update(|s, _| {
        s.disconnect();
    });
    assert!(!file.exists() && rt.state.selected().is_empty());
    Ok(())
}

#[test]
fn failed_batch_and_saving_text_leave_original_photo_on_phone() -> Result<()> {
    use rune::FileHandle;
    let mut rt = phone_with_draft()?;
    rt.update(|s, _| {
        s.ws.file_uploads = true;
        s.transcript.delivery = Some(target(1));
    });
    rt.frame(0.25);
    tap(&mut rt, "attach")?;
    let original = FileHandle::from_bytes("first.heic", b"\0\0\0\x18ftypheic".to_vec());
    pick_fixture(&mut rt, "pick-photos", Some(vec![original]))?;
    let prior = rt.state.pending();
    let dir = rt
        .state
        .dispatch(prior.clone(), false)
        .context("upload")?
        .dir;
    let temp = FileHandle::from_bytes("fine.txt", b"text".to_vec());
    let mut over = b"\0\0\0\x18ftypheic".to_vec();
    over.resize(usize::try_from(upload::MAX_IMAGES)?.saturating_add(1), 1);
    let big = FileHandle::from_bytes("big.heic", over);
    pick_fixture(&mut rt, "pick-files", Some(vec![temp, big]))?;
    assert!(rt.state.error.contains("10 MiB"));
    assert_eq!(rt.state.pending(), prior);
    assert_eq!(std::fs::read_dir(&dir)?.count(), 1);
    tap(&mut rt, "back")?;
    rt.update(|s, _| {
        let text = s.draft.text.clone();
        s.accept_drafts(
            5,
            net::DraftOperation::Save(text),
            net::DraftPage::default(),
        );
    });
    assert!(rt.state.page == Page::Drafts);
    assert_eq!(rt.state.pending(), prior);
    rt.update(|s, _| s.disconnect());
    assert!(!dir.exists());
    Ok(())
}

fn review_snapshot(ticket: &str) -> Transcript {
    Transcript {
        running: true,
        turn: Some("active".into()),
        delivery: Some(target(1)),
        activity: Some(Box::new(live::Activity {
            preview: "Reading the manifest".into(),
            waiting: true,
            review: Some(live::Review {
                ticket: ticket.to_owned(),
                what: "write example.txt".into(),
            }),
            ..live::Activity::default()
        })),
        ..Transcript::default()
    }
}

#[test]
fn visible_request_is_frozen_even_when_a_refresh_finishes() -> Result<()> {
    let mut rt = active_chat()?;
    rt.update(|s, _| s.transcript = review_snapshot("first"));
    let draft = rt.state.draft.text.clone();
    tap(&mut rt, "review-tool")?;
    assert!(rt.state.page == Page::Review && rt.find("allow-once").is_some());
    rt.update(|s, tx| {
        s.accept(Reply::Messages(4, 0, review_snapshot("next")), tx);
        s.answer("next", true);
        assert!(!s.busy);
        assert!(s.pending_review().is_some_and(|p| p.ticket == "first"));
    });
    tap(&mut rt, "decline")?;
    assert!(rt.state.busy && rt.state.page == Page::Chat);
    assert!(rt.state.pending_review().is_none());
    assert_eq!(rt.state.draft.text, draft);
    Ok(())
}

#[test]
fn a_review_preserves_the_queue_and_cannot_appear_outside_the_current_turn() -> Result<()> {
    let mut rt = active_chat()?;
    tap(&mut rt, "queue")?;
    rt.update(|s, _| {
        s.transcript = review_snapshot("original");
        s.open_review("stale");
        assert!(s.page == Page::Chat);
        s.ws.control = false;
        assert!(s.activity().is_none());
        s.ws.control = true;
        s.before = 90;
        assert!(s.activity().is_none());
        s.before = 0;
        s.transcript.stopping = true;
        assert!(s.activity().is_none());
        s.transcript.stopping = false;
    });
    tap(&mut rt, "review-tool")?;
    tap(&mut rt, "allow-once")?;
    assert!(
        rt.state
            .queue()
            .is_some_and(|q| q.running && q.items.len() == 1)
    );
    assert!(rt.state.busy && rt.state.pending_review().is_none());
    assert_eq!(
        review::description("line\nfile\u{202e}txt"),
        "line\nfile\\u{202e}txt"
    );
    Ok(())
}

#[test]
fn editing_a_followup_keeps_the_composer_and_waits_for_resume() -> Result<()> {
    let mut rt = active_chat()?;
    tap(&mut rt, "queue")?;
    rt.update(|s, _| s.draft = TextEdit::new("my current draft"));
    tap(&mut rt, "follow-ups")?;
    tap(&mut rt, "edit-queued-0")?;
    assert_eq!(rt.presented_focus_key(), Some("queue-body"));
    rt.paste("supplement");
    finish(&mut rt, 1, true);
    rt.frame(0.);
    assert!(rt.state.held.is_none());
    tap(&mut rt, "queue-save")?;
    assert!(rt.state.page == Page::Outbox);
    let queue = rt.state.queue().context("queue")?;
    let changed = "  café 👋\n  supplement";
    assert_eq!(queue.items.front().context("follow-up")?.text(), changed);
    assert!(!queue.running);
    tap(&mut rt, "back")?;
    assert_eq!(rt.state.draft.text, "my current draft");
    rt.state.queues.get_mut(&4).context("queue")?.running = true;
    finish(&mut rt, 1, true);
    let held = rt.state.held.as_ref().context("countdown")?;
    assert_eq!(held.item.text(), changed);
    assert!(rt.state.matches_front(&held.item, target(1)));
    Ok(())
}

#[test]
fn followup_rejects_old_saves_and_keeps_edits_on_storage_error() -> Result<()> {
    let mut rt = active_chat()?;
    tap(&mut rt, "queue")?;
    tap(&mut rt, "follow-ups")?;
    tap(&mut rt, "edit-queued-0")?;
    let Page::QueueEdit(first) = rt.state.page else {
        anyhow::bail!("missing follow-up editor");
    };
    rt.paste("cancel");
    rt.update(|s, tx| assert!(s.escape_send(&rune::Key::Escape.into(), tx)));
    tap(&mut rt, "edit-queued-0")?;
    assert_eq!(rt.state.edits.text, "  café 👋\n  ");
    let Page::QueueEdit(second) = rt.state.page else {
        anyhow::bail!("missing reopened editor");
    };
    for body in [" ", "/brain run 1", "broken\0text", "/github issues"] {
        rt.state.edits = TextEdit::new(body);
        rt.state.save_queued(second);
        assert_ne!(rt.state.error, "");
        assert!(rt.state.page == Page::QueueEdit(second));
    }
    rt.state.edits = TextEdit::new("retry");
    rt.state.save_queued(first);
    assert!(rt.state.page == Page::QueueEdit(second));
    rt.state.queue_file = queue_file::Archive::Unavailable;
    tap(&mut rt, "queue-save")?;
    assert!(rt.state.error.contains("storage"));
    assert_eq!(rt.state.edits.text, "retry");
    assert_eq!(
        rt.state.editing_queued().context("old")?.text(),
        "  café 👋\n  "
    );
    rt.state.queue_file = queue_file::Archive::Session;
    tap(&mut rt, "queue-save")?;
    assert!(rt.state.page == Page::Outbox);
    assert_eq!(
        rt.state
            .queue()
            .context("queue")?
            .items
            .front()
            .context("saved")?
            .text(),
        "retry"
    );
    assert!(rt.state.transcript.running && rt.state.held.is_none());
    Ok(())
}

fn local_drafts(path: &std::path::Path, project: i64) -> State {
    let mut s = State::initial();
    s.ws.control = true;
    s.ws.draft_edits = Some(1);
    s.ws.project_drafts = true;
    s.ws.threads.push(net::Thread {
        id: 4,
        parent: None,
        project,
        status: "idle".into(),
        provider: "Echo".into(),
        title: "Hello".into(),
    });
    s.page = Page::Projects;
    s.restore_private(path.to_path_buf());
    s
}

#[test]
fn private_text_and_files_recover_only_in_the_right_thread_and_clear_on_ack() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("private");
    let mut s = local_drafts(&file, 8);
    s.chat(4);
    s.draft = TextEdit::new(" \nCafé 🦜\n ");
    s.files.drafts.insert(
        4,
        vec![upload::Part {
            name: "notes.txt".into(),
            bytes: 34,
            digest: "a".repeat(64),
        }],
    );
    let mut rt = Runtime::new(s, view::screen, (390., 844.), Env::new(true, 3.));
    rt.update(|s, tx| s.attention(false, tx));
    assert!(file.exists());
    assert!(local_drafts(&file, 10).saved.is_empty());
    assert!(local_drafts(&dir.path().join("other"), 8).saved.is_empty());
    let mut restored = local_drafts(&file, 8);
    restored.chat(4);
    assert_eq!(restored.draft.text, " \nCafé 🦜\n ");
    assert_eq!(restored.selected().len(), 1);
    assert!(restored.held.is_none() && restored.queues.is_empty());
    let pending = restored.pending();
    let mut app = Runtime::new(restored, view::screen, (390., 844.), Env::new(true, 3.));
    app.update(|s, tx| s.sent(91, &pending, tx));
    assert!(file.exists());
    app.update(|s, tx| s.sent(4, &pending, tx));
    assert!(!file.exists());
    Ok(())
}

#[test]
fn recovered_edit_cannot_overwrite_a_replacement_at_the_same_list_position() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("private");
    let mut s = local_drafts(&file, 5);
    s.chat(4);
    s.draft = TextEdit::new("Private");
    s.page = Page::DraftEditor;
    s.shelf.edit_id = Some("a".repeat(32));
    s.shelf.editor = TextEdit::new("Offline edit");
    s.back();
    let mut recovered = local_drafts(&file, 5);
    recovered.chat(4);
    recovered.page = Page::Drafts;
    recovered.shelf.rows.push(net::Draft {
        parallel: false,
        seq: 3,
        id: "b".repeat(32),
        body: "Computer edit".into(),
    });
    let mut rt = Runtime::new(recovered, view::screen, (320., 650.), Env::new(true, 2.));
    tap(&mut rt, "resume-edit")?;
    assert_eq!(rt.state.shelf.editor.text, "Offline edit");
    assert!(rt.find("commit-draft").is_none());
    assert!(rt.find("copy-draft").is_some());
    tap(&mut rt, "back")?;
    tap(&mut rt, "drop-edit")?;
    tap(&mut rt, "keep-edit")?;
    assert!(rt.state.private_edit().is_some());
    tap(&mut rt, "drop-edit")?;
    tap(&mut rt, "confirm-drop")?;
    assert_eq!(rt.state.draft.text, "Private");
    assert!(rt.find("draft-edit-0").is_some());
    let mut saved = local_drafts(&file, 5);
    saved.chat(4);
    assert!(saved.private_edit().is_none());
    rt.update(|s, _| s.disconnect());
    assert!(!file.exists());
    Ok(())
}

#[test]
fn draft_checkpoint_keeps_new_typing_and_an_unreadable_file_is_left_alone() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("private");
    let mut state = local_drafts(&path, 7);
    state.chat(4);
    state.draft = TextEdit::new("Newer typing");
    state.accept_drafts(
        7,
        net::DraftOperation::Save("Previous".into()),
        net::DraftPage::default(),
    );
    assert_eq!(
        local_drafts(&path, 7).saved.get(&4).context("newer text")?,
        "Newer typing"
    );
    state.accept_drafts(
        7,
        net::DraftOperation::Save("Newer typing".into()),
        net::DraftPage::default(),
    );
    assert!(!path.exists());
    std::fs::write(&path, "{")?;
    let mut invalid = local_drafts(&path, 7);
    assert!(invalid.recovery.failed && !invalid.recovery.allow_cleanup());
    invalid.chat(4);
    invalid.draft = TextEdit::new("Save elsewhere");
    invalid.persist_private();
    assert_eq!(std::fs::read_to_string(&path)?, "{");
    Ok(())
}

#[test]
fn recovery_follows_the_revision_after_reordering_and_acknowledges_only_the_edit() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("private");
    let id = "e".repeat(32);
    let mut s = local_drafts(&path, 7);
    s.chat(4);
    s.draft = TextEdit::new("Unrelated composer text");
    s.page = Page::DraftEditor;
    s.shelf.edit_id = Some(id.clone());
    s.shelf.editor = TextEdit::new("Revision");
    s.back();
    assert_eq!(
        std::fs::metadata(&path)?.permissions().mode() & 0o777,
        0o600
    );
    let mut viewer = State::initial();
    viewer.restore_private(path.clone());
    assert!(!viewer.recovery.has_drafts());
    let mut resumed = local_drafts(&path, 7);
    resumed.chat(4);
    resumed.page = Page::Drafts;
    for (seq, key) in [(9, "a".repeat(32)), (8, id.clone())] {
        resumed.shelf.rows.push(net::Draft {
            parallel: false,
            seq,
            id: key,
            body: "Previous".into(),
        });
    }
    let mut rt = Runtime::new(resumed, view::screen, (390., 844.), Env::new(true, 3.));
    tap(&mut rt, "resume-edit")?;
    assert!(rt.find("commit-draft").is_some());
    assert_eq!(rt.state.shelf.edit_id.as_ref(), Some(&id));
    rt.update(|s, _| {
        s.accept_drafts(
            7,
            net::DraftOperation::Edit(id, "Revision".into()),
            net::DraftPage::default(),
        );
    });
    let mut saved = local_drafts(&path, 7);
    saved.chat(4);
    assert_eq!(saved.draft.text, "Unrelated composer text");
    assert!(saved.private_edit().is_none());
    Ok(())
}

#[test]
fn leaving_an_edit_requires_confirmation_when_the_archive_is_unreadable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("private");
    std::fs::write(&file, "{")?;
    let mut s = local_drafts(&file, 5);
    s.chat(4);
    s.page = Page::DraftEditor;
    s.shelf.edit_id = Some("a".repeat(32));
    s.shelf.editor = TextEdit::new("Still here");
    let mut rt = Runtime::new(s, view::screen, (390., 844.), Env::new(true, 3.));
    tap(&mut rt, "back")?;
    tap(&mut rt, "keep-unsaved")?;
    assert_eq!(rt.state.shelf.editor.text, "Still here");
    assert!(rt.find("copy-draft").is_some());
    tap(&mut rt, "back")?;
    tap(&mut rt, "leave-unsaved")?;
    assert!(rt.state.page == Page::Drafts);
    assert_eq!(std::fs::read_to_string(&file)?, "{");
    Ok(())
}

mod agents;
mod paired;
mod send_recovery;
