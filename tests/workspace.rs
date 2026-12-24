use anyhow::{Context, Result};
use omarchycode::{Error, Profile, Settings, Store, Transfer, TransferState};
use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use tempfile::{TempDir, tempdir};

fn fixture() -> Result<(TempDir, Store, i64)> {
    let dir = tempdir()?;
    fs::write(
        dir.path().join("providers.json"),
        r#"[
 {"name":"Echo","command":"cat"},
 {"name":"Missing","command":"/omarchycode/invalid"},
 {"name":"Slow","command":"sh","args":["-c","cat; sleep 120"]}
 ]"#,
    )?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Echo", None)?;
    Ok((dir, store, id))
}
fn send(store: &Store, id: i64, text: &str) -> Result<String> {
    let mut out = String::new();
    store.run(id, text, &AtomicBool::new(false), |part| out.push_str(part))?;
    Ok(out)
}
#[test]
fn queued_destination_binds_thread_and_working_folders() -> Result<()> {
    let (dir, store, id) = fixture()?;
    let target = store.delivery_target(id, "Echo")?;
    let other = store.thread(1, "Echo", None)?;
    let attempt = |thread, expected| {
        store.run_for(
            (thread, Some(expected)),
            ("private", &[], &[]),
            &AtomicBool::new(false),
            (|_| {}, |_| {}),
        )
    };
    assert!(attempt(other, &target).is_err());
    assert!(store.messages(other)?.is_empty());
    store.add_root(1, dir.path().to_str().context("fixture path")?)?;
    assert!(attempt(id, &target).is_err());
    assert!(store.messages(id)?.is_empty());
    assert_eq!(store.prompts("private")?, Vec::<String>::new());
    let fresh = store.delivery_target(id, "Echo")?;
    attempt(id, &fresh)?;
    assert_eq!(store.messages(id)?.len(), 2);
    Ok(())
}

#[test]
fn queued_destinations_allow_only_their_own_followups() -> Result<()> {
    let (_dir, store, id) = fixture()?;
    let legacy =
        serde_json::from_value::<omarchycode::DeliveryTarget>(serde_json::json!(vec![0; 32]))?;
    let target = store.delivery_target(id, "Echo")?;
    let run = |expected: &omarchycode::DeliveryTarget, prompt: &str| -> Result<String> {
        let mut turn = None;
        store.run_for(
            (id, Some(expected)),
            (prompt, &[], &[]),
            &AtomicBool::new(false),
            (|ack| turn = Some(ack), |_| {}),
        )?;
        turn.context("missing turn")
    };
    assert!(run(&legacy, "unbound").is_err());
    let first = run(&target, "first")?;
    let mut sibling = target.clone();
    sibling.follow(Some(&target), &first);
    assert_eq!(sibling, store.delivery_target(id, "Echo")?);
    let second = run(&sibling, "second")?;
    let mut stale = target;
    stale.follow(Some(&sibling), &second);
    assert!(run(&stale, "stale").is_err());
    let current = store.delivery_target(id, "Echo")?;
    send(&store, id, "another client")?;
    assert!(run(&current, "unsent").is_err());
    assert_eq!(store.messages(id)?.len(), 6);
    Ok(())
}

#[test]
fn queued_context_rejects_edits_and_undo_but_ignores_unseen_messages() -> Result<()> {
    let (dir, store, parent) = fixture()?;
    send(&store, parent, "before handoff")?;
    let early = store.messages(parent)?.last().context("early")?.id;
    let child = store.thread(1, "Echo", Some(parent))?;
    send(&store, child, "child")?;
    let queued = store.delivery_target(child, "Echo")?;
    let second = Store::at(dir.path())?;
    send(&second, parent, "later")?;
    let late = second.messages(parent)?.last().context("late")?.id;
    second.edit(late, "outside the child's history")?;
    assert_eq!(queued, store.delivery_target(child, "Echo")?);
    second.edit(early, "inside the child's history")?;
    assert_ne!(queued, store.delivery_target(child, "Echo")?);
    let before = store.delivery_target(child, "Echo")?;
    let reply = second.messages(child)?.last().context("reply")?.id;
    second.edit(reply, "changed")?;
    let edited = store.delivery_target(child, "Echo")?;
    assert_ne!(before, edited);
    second.undo(reply)?;
    for stale in [queued, before, edited] {
        let result = store.run_for(
            (child, Some(&stale)),
            ("hold for review", &[], &[]),
            &AtomicBool::new(false),
            (|_| {}, |_| {}),
        );
        assert!(matches!(result, Err(Error::Invalid(_))));
    }
    assert_eq!(store.prompts("hold for review")?, Vec::<String>::new());
    assert_eq!(store.messages(child)?.len(), 2);
    Ok(())
}

#[test]
fn edit_undo_and_catalog_survive_restart() -> Result<()> {
    let (dir, s, id) = fixture()?;
    let text = "Hello 🙋🏾‍♂️".repeat(2000);
    assert_eq!(send(&s, id, &text)?, text);
    let m = s.messages(id)?;
    let user = m.first().context("question")?.id;
    let assistant = m.last().context("answer")?.id;
    s.edit(user, "first")?;
    s.edit(user, "second")?;
    s.edit(assistant, "answer")?;
    let s = Store::at(dir.path())?;
    assert_eq!(s.messages(id)?.first().context("latest")?.body, "second");
    let previous = s.revision(user, 2, 1)?;
    assert_eq!((previous.body.as_str(), previous.total), ("first", 2));
    assert_eq!(s.revision(user, 2, 2)?.body, text);
    assert_eq!(s.revision(assistant, 1, 1)?.body, text);
    assert!(s.revision(user, 2, 0).is_err());
    assert!(s.revision(user, 2, 3).is_err());
    s.undo(user)?;
    assert!(s.revision(user, 2, 1).is_err());
    assert_eq!(s.revision(user, 3, 1)?.body, text);
    let answer = send(&s, id, "next")?;
    assert!(answer.contains("user: first") && answer.contains("assistant: answer"));
    assert!(!answer.contains("second"));
    s.undo(assistant)?;
    s.undo(user)?;
    assert!(s.undo(user).is_err());
    let old = s.messages(id)?;
    assert!(old.iter().take(2).all(|m| !m.edited && m.body == text));
    assert_eq!(
        s.prompts("")?,
        vec![text.as_str(), "next", "first", "second"]
    );
    assert_eq!(s.import_prompts(&["next".into()])?, 0);
    Ok(())
}
#[test]
fn projects_and_delegation_stay_scoped() -> Result<()> {
    let (dir, s, id) = fixture()?;
    let root = dir.path().display().to_string();
    let project = s.project("Tools", std::slice::from_ref(&root))?;
    assert!(s.add_root(project, &root).is_err());
    s.add_root(project, ".")?;
    assert!(s.thread(project, "Echo", Some(id)).is_err());
    assert!(s.thread(project, "Disabled", None).is_err());
    let owner = s.thread(project, "Echo", None)?;
    let reply = send(&s, owner, "parent")?;
    assert!(reply.contains(&root));
    let child = s.thread(project, "Echo", Some(owner))?;
    assert!(send(&s, child, "review")?.contains("user: parent"));
    assert!(s.messages(id)?.is_empty());
    Ok(())
}
#[test]
fn a_failed_launch_keeps_the_prompt() -> Result<()> {
    let (_dir, s, _) = fixture()?;
    let id = s.thread(1, "Missing", None)?;
    assert!(send(&s, id, "why").is_err());
    assert_eq!(s.prompts("")?, vec!["why"]);
    assert_eq!(
        s.snapshot()?.threads.first().context("thread")?.status,
        "failed"
    );
    assert_eq!(s.messages(id)?.last().context("error")?.role, "error");
    Ok(())
}
fn history_fixture(dir: &TempDir) -> Result<rusqlite::Connection> {
    use rusqlite::{Connection, functions::FunctionFlags};
    let db = Connection::open(dir.path().join("state.db"))?;
    db.create_scalar_function("reusable", 1, FunctionFlags::SQLITE_UTF8, |ctx| {
        Ok(ctx
            .get_raw(0)
            .as_str()
            .is_ok_and(|text| omarchycode::validate_body(text).is_ok()))
    })?;
    Ok(db)
}

#[test]
fn phone_pages_cross_the_desktop_limit_without_gaps_during_a_new_turn() -> Result<()> {
    let (dir, store, thread) = fixture()?;
    let other = store.thread(1, "Echo", None)?;
    let db = history_fixture(&dir)?;
    db.execute(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<4201)
         INSERT INTO messages(thread,role,body)
         SELECT CASE WHEN i=301 THEN ? ELSE ? END,'assistant',i FROM n",
        [other, thread],
    )?;
    assert!(store.conversation_page(thread, Some(301)).is_err());
    let mut cursor = None;
    let mut seen = vec![];
    for index in 0..110 {
        let (_, messages, older) = store.conversation_page(thread, cursor)?;
        assert!(!messages.is_empty() && messages.len() <= 40);
        seen.extend(messages.iter().rev().map(|m| m.id));
        if index == 0 {
            send(&store, thread, "while reading")?;
        }
        cursor = older;
        if cursor.is_none() {
            break;
        }
    }
    assert!(cursor.is_none());
    assert_eq!(
        seen,
        (1..=4201).rev().filter(|id| *id != 301).collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn history_cursors_follow_only_matching_editable_messages_in_the_current_thread() -> Result<()> {
    let (dir, store, thread) = fixture()?;
    let other = store.thread(1, "Echo", None)?;
    let db = history_fixture(&dir)?;
    db.execute(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<1002)
         INSERT INTO messages(thread,role,body)
         SELECT CASE WHEN i=1 THEN ? ELSE ? END,
                CASE WHEN i=2 THEN 'error' ELSE 'assistant' END,
                CASE WHEN i%2=0 OR i=1 THEN 'match' ELSE 'skip' END FROM n",
        [other, thread],
    )?;
    let (latest, older) = store.search_message_page(thread, "MATCH", None)?;
    assert_eq!(latest.len(), 250);
    assert_eq!(older, Some(504));
    let (first, end) = store.search_message_page(thread, "MATCH", older)?;
    assert_eq!(
        first.iter().map(|m| m.id).collect::<Vec<_>>(),
        (4..=502).step_by(2).collect::<Vec<_>>()
    );
    assert!(end.is_none());
    Ok(())
}

#[test]
fn full_replies_can_be_revised_and_undone_without_entering_the_prompt_catalog() -> Result<()> {
    let (dir, store, thread) = fixture()?;
    send(&store, thread, "a short request")?;
    let messages = store.messages(thread)?;
    let request = messages.first().context("user")?.id;
    let reply = messages.last().context("assistant")?.id;
    let old = "è".repeat(omarchycode::MAX_REPLY_BYTES / 2);
    let new = "ø".repeat(omarchycode::MAX_REPLY_BYTES / 2);
    store.edit(reply, &old)?;
    assert!(store.edit(request, &new).is_err());
    assert!(
        store
            .revise_if_unchanged(reply, 1, Some(&format!("{old}x")))
            .is_err()
    );
    for text in [" ", "a\0b"] {
        assert!(store.edit(reply, text).is_err());
    }
    store.revise_if_unchanged(reply, 1, Some(&new))?;
    assert!(store.revise_if_unchanged(reply, 1, Some("stale")).is_err());
    drop(store);
    let reopened = Store::at(dir.path())?;
    assert_eq!(reopened.revision(reply, 2, 1)?.body, old);
    assert_eq!(
        reopened.messages(thread)?.last().context("saved")?.body,
        new
    );
    reopened.undo(reply)?;
    let after = reopened.messages(thread)?;
    assert_eq!(after.len(), 2);
    assert_eq!(after.last().context("restored")?.body, old);
    assert_eq!(reopened.prompts("")?, ["a short request"]);
    Ok(())
}

#[test]
fn a_full_size_reply_keeps_its_own_page_and_a_route_to_previous_messages() -> Result<()> {
    let (dir, store, thread) = fixture()?;
    let db = history_fixture(&dir)?;
    let body = "\u{1}".repeat(2_097_152);
    for _ in 0..2 {
        db.execute(
            "INSERT INTO messages(thread,role,body) VALUES(?,'assistant',?)",
            rusqlite::params![thread, body],
        )?;
    }
    let (_, last, older) = store.conversation_page(thread, None)?;
    assert_eq!(last.len(), 1);
    assert!(serde_json::to_vec(&last)?.len() < 16 * 1024 * 1024);
    assert_eq!(older, Some(last.first().context("newer")?.id));
    let (_, first, end) = store.conversation_page(thread, older)?;
    assert_eq!(first.first().context("older")?.body, body);
    assert!(end.is_none());
    Ok(())
}

#[test]
fn reopening_reclaims_an_abandoned_turn_without_replaying_its_prompt() -> Result<()> {
    let (dir, store, id) = fixture()?;
    send(&store, id, "retained")?;
    let db = rusqlite::Connection::open(dir.path().join("state.db"))?;
    db.execute("UPDATE threads SET status='running' WHERE id=?", [id])?;
    db.execute(
        "INSERT INTO live_turns(thread,openair_stop) VALUES(?,1)",
        [id],
    )?;
    let interrupted = store.inspect(id)?.turn.context("missing simulated turn")?;
    drop(db);
    let reopened = Store::at(dir.path())?;
    let status = reopened.inspect(id)?;
    assert_eq!(status.status, "stopped");
    assert!(status.turn.is_none() && !status.openair_stop);
    assert_eq!(reopened.messages(id)?.len(), 2);
    assert_eq!(reopened.prompts("")?, ["retained"]);
    assert!(
        reopened
            .stop_turn(id, &interrupted, omarchycode::Origin::OpenAir)
            .is_err()
    );
    assert!(send(&reopened, id, "continue")?.ends_with("continue"));
    assert_eq!(reopened.messages(id)?.len(), 4);
    Ok(())
}
#[test]
fn cancellation_releases_a_live_turn_without_blocking_peers() -> Result<()> {
    let (dir, s, other) = fixture()?;
    let id = s.thread(1, "Slow", None)?;
    let cancel = Arc::new(AtomicBool::new(false));
    let token = cancel.clone();
    let (tx, rx) = mpsc::sync_channel(1);
    let task = thread::spawn(move || {
        s.run(id, "working", &token, |_| {
            let _signal = tx.try_send(());
        })
    });
    rx.recv_timeout(Duration::from_secs(5))?;
    let s = Store::at(dir.path())?;
    assert_eq!(s.inspect(id)?.status, "running");
    assert!(s.inspect(id)?.turn.is_some());
    let root = std::env::current_dir()?;
    assert!(
        s.reconnect(1, root.to_str().context("working folder")?)
            .is_err()
    );
    assert!(send(&s, id, "second").is_err());
    assert!(
        s.edit(s.messages(id)?.first().context("question")?.id, "change")
            .is_err()
    );
    assert_eq!(send(&s, other, "ok")?, "ok");
    cancel.store(true, Ordering::Release);
    assert!(matches!(task.join(), Ok(Err(Error::Stopped))));
    assert_eq!(
        s.snapshot()?.threads.first().context("thread")?.status,
        "stopped"
    );
    Ok(())
}
#[test]
fn usage_only_reports_observed_values() -> Result<()> {
    let (dir, s, _) = fixture()?;
    let path = dir.path().join("limits.json");
    s.add_profile(Profile {
        name: "Work".into(),
        command: "codex".into(),
        args: vec![],
        home: Some(dir.path().to_owned()),
        usage_file: Some(path.clone()),
        usage_account: None,
    })?;
    let read = || s.providers()?.pop().context("profile");
    assert!(read()?.usage.is_none());
    fs::write(
        &path,
        r#"{"limits":[{"percent":0.35,"label":"Weekly","resetsAt":"Friday"},{"percent":-1}],"resetCredits":{"available":2}}"#,
    )?;
    assert_eq!(read()?.usage.as_deref(), Some("Weekly 35% used, 65% left"));
    assert_eq!(
        read()?.reset.as_deref(),
        Some("Free resets: 2 · Weekly Friday")
    );
    fs::write(path, r#"{"limitsStale":true,"limits":[{"percent":0}]}"#)?;
    assert!(read()?.usage.is_none());
    Ok(())
}
#[test]
fn settings_never_import_a_command() -> Result<()> {
    let (_dir, s, _) = fixture()?;
    let mut prefs = Settings {
        theme: "black".into(),
        provider: Some("Echo".into()),
    };
    s.save_settings(&prefs)?;
    assert_eq!(s.settings()?, prefs);
    prefs.provider = Some("sh".into());
    assert!(s.save_settings(&prefs).is_err());
    assert!(s.import_prompts(&[String::new(), "test".into()]).is_err());
    assert_eq!(s.prompts("")?, Vec::<String>::new());
    Ok(())
}
#[test]
fn t3_import_preserves_local_edits_and_skips_incomplete_rows() -> Result<()> {
    let (dir, s, _) = fixture()?;
    let path = dir.path().join("old.sqlite");
    let db = rusqlite::Connection::open(&path)?;
    db.execute_batch(r#"
 CREATE TABLE projection_projects AS SELECT 'abc' project_id,'demo' title,'/tmp' workspace_root,NULL deleted_at;
 CREATE TABLE orchestration_v2_projection_threads AS SELECT 't' thread_id,'abc' project_id,'demo' title,'codex' default_provider,1 created_at,NULL deleted_at;
 CREATE TABLE orchestration_v2_projection_messages AS SELECT 'a' message_id,'user' role,'{"text":"draft"}' payload_json,'t' thread_id,0 streaming,1 created_at;
 INSERT INTO orchestration_v2_projection_messages VALUES('b','assistant','{"text":"partial"}','t',1,2);
 "#)?;
    assert_eq!(s.import_t3(&path)?, 1);
    let t = s.snapshot()?.threads.first().context("thread")?.id;
    let id = s.messages(t)?.first().context("imported")?.id;
    s.edit(id, "local")?;
    assert_eq!(s.import_t3(&path)?, 0);
    assert_eq!(s.messages(t)?.first().context("retained")?.body, "local");
    Ok(())
}
#[test]
fn layouts_are_atomic_and_local() -> Result<()> {
    let (dir, s, id) = fixture()?;
    let other = s.thread(1, "Echo", None)?;
    s.save_layout(&[other, id])?;
    assert!(s.save_layout(&[id, id]).is_err());
    assert!(s.save_layout(&[-1]).is_err());
    assert_eq!(Store::at(dir.path())?.layout()?, vec![other, id]);
    Ok(())
}
#[test]
fn disabling_keeps_history_but_blocks_sends() -> Result<()> {
    let (_dir, s, id) = fixture()?;
    send(&s, id, "remember")?;
    s.set_enabled("Echo", false)?;
    assert!(!s.providers()?.iter().any(|p| p.name == "Echo"));
    assert!(send(&s, id, "no").is_err());
    s.set_enabled("Slow", false)?;
    assert!(s.set_enabled("Missing", false).is_err());
    s.set_enabled("Echo", true)?;
    assert!(send(&s, id, "again")?.contains("remember"));
    Ok(())
}
#[test]
fn delegation_does_not_forward_later_parent_messages() -> Result<()> {
    let (_dir, s, parent) = fixture()?;
    send(&s, parent, "shared")?;
    let child = s.thread(1, "Echo", Some(parent))?;
    send(&s, parent, "private")?;
    let input = send(&s, child, "review")?;
    assert!(!input.contains("private"));
    assert!(input.contains("shared"));
    Ok(())
}
#[test]
fn changes_and_worktrees_keep_dirty_files_in_the_source() -> Result<()> {
    let (dir, store, _) = fixture()?;
    let repo = dir.path().join("repo");
    fs::create_dir(&repo)?;
    let run = |args: &[&str]| -> Result<()> {
        let out = std::process::Command::new("git")
            .current_dir(&repo)
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()?;
        anyhow::ensure!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(())
    };
    run(&["init", "-b", "master"])?;
    fs::write(repo.join("data"), "base\n")?;
    run(&["add", "data"])?;
    run(&[
        "-c",
        "user.email=114211845+ParkerrDev@users.noreply.github.com",
        "-c",
        "user.name=ParkerrDev",
        "commit",
        "-m",
        "baseline",
    ])?;
    fs::write(repo.join("data"), "pending\n")?;
    run(&["add", "data"])?;
    fs::write(repo.join("data"), "unstaged\n")?;
    let id = store.project("review", &[repo.to_string_lossy().into_owned()])?;
    let diff = store.review(id)?;
    assert!(diff.contains("+pending") && diff.contains("+unstaged"));
    assert!(store.worktree(id, "--help").is_err());
    let second = store.worktree(id, "parallel")?;
    let checkout = store
        .snapshot()?
        .projects
        .into_iter()
        .find(|p| p.id == second)
        .context("project")?;
    let path = std::path::Path::new(checkout.roots.first().context("checkout")?);
    assert_eq!(fs::read_to_string(path.join("data"))?, "base\n");
    assert_eq!(fs::read_to_string(repo.join("data"))?, "unstaged\n");
    assert!(store.worktree(id, "parallel").is_err());
    Ok(())
}

#[test]
fn search_follows_edits_across_message_roles() -> Result<()> {
    let (_dir, store, id) = fixture()?;
    send(&store, id, "Project brief")?;
    send(&store, id, "Unusual detail")?;
    assert_eq!(store.find_threads("DETAIL")?, vec![id]);
    let reply = store.messages(id)?.last().context("reply")?.id;
    store.edit(reply, "Walkthrough")?;
    assert_eq!(store.find_threads("walkthrough")?, vec![id]);
    store.undo(reply)?;
    assert_eq!(store.find_threads("walkthrough")?, Vec::<i64>::new());
    Ok(())
}

#[test]
fn settings_merge_rejects_a_stale_base_and_invalid_input() -> Result<()> {
    let (dir, local, _) = fixture()?;
    let peer = Store::at(dir.path())?;
    let base = local.settings()?;
    let theme = Settings {
        theme: "dark".into(),
        ..base.clone()
    };
    let changed = Settings {
        provider: Some("Echo".into()),
        ..base.clone()
    };
    local.save_settings(&theme)?;
    assert!(!peer.compare_exchange_settings(&base, &changed)?);
    assert_eq!(local.settings()?, theme);
    let invalid = Settings {
        theme: "invalid".into(),
        ..base
    };
    assert!(peer.compare_exchange_settings(&theme, &invalid).is_err());
    assert!(peer.compare_exchange_settings(&theme, &changed)?);
    assert_eq!(local.settings()?, changed);
    Ok(())
}

#[test]
fn catalog_pages_advance_across_reuse_without_echoing_duplicates() -> Result<()> {
    let (_dir, s, id) = fixture()?;
    let initial = (1..=120).map(|n| n.to_string()).collect::<Vec<_>>();
    s.import_prompts(&initial)?;
    let page = s.prompts_after(0, 100)?;
    assert_eq!(page.len(), 100);
    let cursor = page.last().context("cursor")?.0;
    send(&s, id, "120")?;
    let tail = s.prompts_after(cursor, 100)?;
    assert_eq!(tail.len(), 21);
    let (last, body) = tail.last().context("reused")?;
    assert_eq!(body, "120");
    assert_eq!(s.import_prompts(&initial)?, 0);
    assert_eq!(s.prompts_after(*last, 100)?, Vec::<(i64, String)>::new());
    assert!(s.prompts_after(-1, 1).is_err());
    assert!(s.prompts_after(0, 501).is_err());
    Ok(())
}

#[test]
fn a_stale_editor_cannot_undo_or_overwrite_another_clients_change() -> Result<()> {
    let (dir, s, id) = fixture()?;
    send(&s, id, "first")?;
    let m = s.messages(id)?.first().context("question")?.clone();
    let other = Store::at(dir.path())?;
    other.edit(m.id, "latest")?;
    assert!(
        s.revise_if_unchanged(m.id, m.version, Some("stale"))
            .is_err()
    );
    assert!(s.revise_if_unchanged(m.id, m.version, None).is_err());
    assert_eq!(s.revisions(m.id)?, vec!["first"]);
    assert_eq!(s.messages(id)?.first().context("changed")?.body, "latest");
    let changed = s.messages(id)?.first().context("latest")?.version;
    s.revise_if_unchanged(m.id, changed, None)?;
    assert!(
        other
            .revise_if_unchanged(m.id, m.version, Some("stale after undo"))
            .is_err()
    );
    assert_eq!(
        other.messages(id)?.first().context("restored")?.body,
        "first"
    );
    Ok(())
}

#[test]
fn simultaneous_sessions_and_a_failed_save_preserve_the_first_draft() -> Result<()> {
    use omarchycode::{Client, Session};
    let (_dir, store, _) = fixture()?;
    let first = Session::reserve(&store, Client::Terminal)?;
    let second = Session::reserve(&store, Client::Terminal)?;
    let desktop = Session::reserve(&store, Client::Desktop)?;
    assert!(first.primary && !second.primary && desktop.primary);
    first.save(&"first")?;
    second.save(&"second")?;
    desktop.save(&"desktop")?;
    assert!(first.save(&"x".repeat(16 * 1024 * 1024)).is_err());
    drop(first);
    let next = Session::reserve(&store, Client::Terminal)?;
    assert!(next.primary);
    assert_eq!(next.load::<String>()?.as_deref(), Some("first"));
    assert_eq!(second.load::<String>()?.as_deref(), Some("second"));
    assert_eq!(desktop.load::<String>()?.as_deref(), Some("desktop"));
    Ok(())
}

#[test]
fn selected_models_survive_reopen_and_stay_local_to_one_thread() -> Result<()> {
    let dir = tempdir()?;
    let store = Store::at(dir.path())?;
    let first = store.thread_with_model(1, "Codex", None, Some("example-1"))?;
    let other = store.thread(1, "Codex", Some(first))?;
    let store = Store::at(dir.path())?;
    assert_eq!(
        store.thread_by_id(first)?.model.as_deref(),
        Some("example-1")
    );
    assert_eq!(store.thread_by_id(other)?.model, None);
    for invalid in [
        "",
        " bad",
        "-help",
        "x\n",
        "model name",
        "../test",
        &"a".repeat(193),
    ] {
        assert!(store.set_model(first, Some(invalid)).is_err());
    }
    assert!(
        store
            .thread_with_model(1, "OpenCode", None, Some("missing-prefix"))
            .is_err()
    );
    assert!(
        store
            .thread_with_model(1, "Brainshell", None, Some("test"))
            .is_err()
    );
    assert_eq!(store.snapshot()?.threads.len(), 2);
    assert_eq!(
        store.thread_by_id(first)?.model.as_deref(),
        Some("example-1")
    );
    store.set_model(first, None)?;
    assert!(store.thread_by_id(first)?.model.is_none());
    let third = store.thread_with_model(1, "OpenCode", None, Some("provider/model#high"))?;
    assert_eq!(
        store.thread_by_id(third)?.model.as_deref(),
        Some("provider/model#high")
    );
    let local = store.thread_with_model(1, "Brainshell", None, Some("local/qwen"))?;
    assert!(store.set_model(local, Some("local/")).is_err());
    assert_eq!(
        store.thread_by_id(local)?.model.as_deref(),
        Some("local/qwen")
    );
    Ok(())
}

#[test]
fn stop_permission_expires_before_the_next_turn_in_the_same_thread() -> Result<()> {
    use omarchycode::Origin;
    let (dir, store, other) = fixture()?;
    let id = store.thread(1, "Slow", None)?;
    let mut previous = None;
    for _ in 0..2 {
        let (tx, rx) = mpsc::sync_channel(1);
        let owner = store.clone();
        let task = thread::spawn(move || {
            owner.run(id, "read", &AtomicBool::new(false), |_| {
                let _notice = tx.try_send(());
            })
        });
        rx.recv_timeout(Duration::from_secs(5))?;
        let peer = Store::at(dir.path())?;
        let live = peer.inspect(id)?;
        let turn = live.turn.context("missing ID")?;
        assert_eq!(peer.counts()?, (2, 1));
        assert!(!live.openair_stop && !live.stopping);
        assert!(peer.stop_turn(id, &turn, Origin::OpenAir).is_err());
        peer.allow_openair_stop(id, &turn, true)?;
        assert!(peer.stop_turn(other, &turn, Origin::OpenAir).is_err());
        if let Some(old) = previous.as_deref() {
            assert!(peer.allow_openair_stop(id, old, true).is_err());
            assert!(peer.stop_turn(id, old, Origin::Local).is_err());
            assert!(peer.stop_turn(id, old, Origin::OpenAir).is_err());
        }
        peer.allow_openair_stop(id, &turn, false)?;
        assert!(peer.stop_turn(id, &turn, Origin::OpenAir).is_err());
        peer.allow_openair_stop(id, &turn, true)?;
        peer.stop_turn(id, &turn, Origin::OpenAir)?;
        assert!(peer.stop_turn(id, &turn, Origin::OpenAir).is_err());
        assert!(matches!(task.join(), Ok(Err(Error::Stopped))));
        assert_eq!(store.inspect(id)?.turn, None);
        assert_eq!(store.counts()?, (2, 0));
        previous = Some(turn);
    }
    Ok(())
}

fn repository(path: &std::path::Path, branch: &str) -> Result<String> {
    fs::create_dir(path)?;
    let run = |args: &[&str]| -> Result<()> {
        let data = std::process::Command::new("git")
            .current_dir(path)
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "user.email=114211845+ParkerrDev@users.noreply.github.com",
                "-c",
                "user.name=ParkerrDev",
            ])
            .args(args)
            .output()?;
        anyhow::ensure!(
            data.status.success(),
            "{}",
            String::from_utf8_lossy(&data.stderr)
        );
        Ok(())
    };
    run(&["init", "-b", branch])?;
    fs::write(path.join("data"), branch)?;
    run(&["add", "data"])?;
    run(&["commit", "-m", "baseline"])?;
    fs::write(path.join("data"), format!("dirty-{branch}"))?;
    Ok(path.canonicalize()?.to_string_lossy().into_owned())
}

#[test]
fn working_folder_scopes_context_git_delegation_and_missing_paths() -> Result<()> {
    let (dir, store, _) = fixture()?;
    let first = repository(&dir.path().join("first"), "master")?;
    let second = repository(&dir.path().join("second"), "feature")?;
    let project = store.project("shared", &[first.clone(), second.clone()])?;
    store.add_profile(Profile {
        name: "Read".into(),
        command: "sh".into(),
        args: vec![
            "-c".into(),
            r#"cat data; printf '%s' "$OMARCHYCODE_ROOTS"; cat"#.into(),
        ],
        home: None,
        usage_file: None,
        usage_account: None,
    })?;
    let parent = store.thread_in_folder(project, "Read", None, Some(&second))?;
    let child = store.thread(project, "Read", Some(parent))?;
    let store = Store::at(dir.path())?;
    store.set_folder(parent, Some(&first))?;
    let outside = dir.path().to_string_lossy();
    assert!(store.set_folder(parent, Some(&outside)).is_err());
    assert!(
        store
            .thread_in_folder(project, "Read", None, Some(&outside))
            .is_err()
    );
    let answer = send(&store, child, "read")?;
    assert!(
        answer.contains("dirty-feature") && answer.contains(&second) && !answer.contains(&first)
    );
    assert!(send(&store, parent, "read")?.contains("dirty-master"));
    let diff = store.review_folder(project, Some(&second))?;
    assert!(diff.contains("+dirty-feature") && !diff.contains("dirty-master"));
    assert!(store.worktree(project, "ambiguous").is_err());
    let checkout = store.worktree_in(project, "isolated", Some(&second))?;
    let branch = store.thread(checkout, "Read", None)?;
    assert!(send(&store, branch, "read")?.starts_with("feature"));
    fs::rename(&first, dir.path().join("offline"))?;
    assert!(send(&store, parent, "read").is_err());
    assert!(send(&store, child, "read")?.starts_with("dirty-feature"));
    store.set_folder(child, None)?;
    assert!(send(&store, child, "all").is_err());
    std::os::unix::fs::symlink(&second, &first)?;
    assert!(send(&store, parent, "read").is_err());
    assert!(
        store
            .worktree_in(project, "redirected", Some(&first))
            .is_err()
    );
    Ok(())
}

#[test]
fn a_replacement_at_the_same_path_needs_explicit_approval_per_project() -> Result<()> {
    let (dir, store, _) = fixture()?;
    let path = dir.path().join("source");
    let original = repository(&path, "master")?;
    let create = || store.project("project", std::slice::from_ref(&original));
    let project = create()?;
    let independent = create()?;
    let thread = store.thread_in_folder(project, "Echo", None, Some(&original))?;
    fs::rename(&path, dir.path().join("offline"))?;
    let replacement = repository(&path, "replacement")?;
    assert_eq!(replacement, original);
    let store = Store::at(dir.path())?;
    assert!(store.set_folder(thread, Some(&original)).is_err());
    assert!(store.verify_directory(project, &original).is_err());
    assert!(send(&store, thread, "do not send").is_err());
    assert!(store.messages(thread)?.is_empty());
    let diff = store.review_folder(project, Some(&original))?;
    assert!(diff.contains("Folder identity changed") && !diff.contains("dirty-replacement"));
    assert!(
        store
            .worktree_in(project, "unexpected", Some(&original))
            .is_err()
    );
    assert!(
        store
            .reconnect(project, &dir.path().to_string_lossy())
            .is_err()
    );
    store.reconnect(project, &replacement)?;
    assert!(store.review(project)?.contains("+dirty-replacement"));
    assert_eq!(send(&store, thread, "ok")?, "ok");
    assert!(store.verify_directory(independent, &original).is_err());
    fs::rename(&path, dir.path().join("removed"))?;
    std::os::unix::fs::symlink(dir.path().join("offline"), &path)?;
    assert!(store.reconnect(project, &original).is_err());
    Ok(())
}

#[test]
fn a_restart_renumbers_the_drive_without_losing_the_folder() -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let (dir, store, _) = fixture()?;
    let path = dir.path().join("source");
    let root = repository(&path, "master")?;
    let project = store.project("project", std::slice::from_ref(&root))?;
    let thread = store.thread_in_folder(project, "Echo", None, Some(&root))?;
    // What an earlier version saved, under the device number of another boot.
    let old = format!("9999:{}", fs::metadata(&path)?.ino());
    let db = rusqlite::Connection::open(dir.path().join("state.db"))?;
    db.execute(
        "UPDATE folder_identities SET identity=?1 WHERE project=?2",
        rusqlite::params![old, project],
    )?;
    db.execute(
        "INSERT INTO name_formats(revision,project,root,identity,action,parent,model,source)
         VALUES(1000000000000,?1,?2,?3,'name-branch',0,'{}','Echo')",
        rusqlite::params![project, root, old],
    )?;
    assert_eq!(send(&store, thread, "still here")?, "still here");
    let kept: (String, String) = db.query_row(
        "SELECT i.identity,n.identity FROM folder_identities i JOIN name_formats n USING(project)
         WHERE i.project=?",
        [project],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    assert_eq!(kept.0, kept.1);
    assert_ne!(kept.0, old);
    store.verify_directory(project, &root)?;
    Ok(())
}

#[test]
fn stale_and_offline_readings_do_not_count_as_zero_or_hide_fresh_windows() -> Result<()> {
    let (dir, store, _) = fixture()?;
    let path = dir.path().join("observed.json");
    store.add_profile(Profile {
        name: "Personal".into(),
        command: "codex".into(),
        args: vec![],
        home: Some(dir.path().to_owned()),
        usage_file: Some(path.clone()),
        usage_account: None,
    })?;
    let read = || {
        store
            .providers()?
            .into_iter()
            .find(|p| p.name == "Personal")
            .context("missing account")
    };
    assert_eq!(read()?.usage_status, "No reading");
    for (report, status) in [
        (
            r#"{"ready":false,"limits":[{"percent":0.8}]}"#,
            "Not connected",
        ),
        (r#"{"offline":true,"limits":[{"percent":0.8}]}"#, "Offline"),
        (
            r#"{"limitsFetchedAt":1000,"limits":[{"percent":1.0}]}"#,
            "Stale",
        ),
        (
            r#"{"limits":[{"percent":1,"resetsAt":"2020-01-01T00:00:00Z"}]}"#,
            "Stale",
        ),
        (r#"{"limits":[]}"#, "No limits reported"),
        ("[", "Invalid reading"),
    ] {
        fs::write(&path, report)?;
        let p = read()?;
        assert_eq!(p.usage_status, status);
        assert!(p.peak.is_none() && p.usage.is_none() && p.valid_until.is_none());
    }
    fs::write(
        &path,
        r#"{
        "limits":[{"label":"Expired","percent":1,"resetsAt":"2000-01-01T00:00:00+00:00"},
                  {"label":"Session","percent":0,"resetsAt":"2099-01-01T00:00:00Z"}],
        "resetCredits":{"available":2,"nextExpiresAt":"2020-01-01T00:00:00Z"}}"#,
    )?;
    let p = read()?;
    assert!(p.peak.is_some_and(|v| v.abs() < f64::EPSILON));
    assert_eq!(p.usage.as_deref(), Some("Session 0% used, 100% left"));
    assert_eq!(p.reset.as_deref(), Some("Session 2099-01-01T00:00:00Z"));
    assert!(p.valid_until.is_some());
    store.set_enabled("Personal", false)?;
    assert!(read().is_err());
    assert!(!store.watched_files()?.contains(&path));
    store.set_enabled("Personal", true)?;
    assert!(store.watched_files()?.contains(&path));
    assert_eq!(read()?.usage_status, "Current");
    Ok(())
}

#[test]
fn provider_test_rejects_failed_commands_and_edits_compare_the_open_definition() -> Result<()> {
    let (_dir, store, id) = fixture()?;
    let echo = store
        .profiles()?
        .into_iter()
        .find(|p| p.name == "Echo")
        .context("Echo")?;
    let mut next = echo.clone();
    next.command = "sh".into();
    next.args = vec![
        "-c".into(),
        r#"test -z "$OMARCHYCODE_THREAD" && test -z "$(ls -A)" && cat"#.into(),
    ];
    next.test()?;
    assert_eq!(store.prompts("")?, Vec::<String>::new());
    assert!(store.messages(id)?.is_empty());
    let mut obsolete = next.clone();
    obsolete.args = vec!["-c".into(), "exit 2".into()];
    assert!(obsolete.test().is_err());
    store.set_enabled("Echo", false)?;
    store.save_profile(Some(&echo), next.clone())?;
    assert!(store.save_profile(Some(&echo), obsolete).is_err());
    assert!(send(&store, id, "hidden").is_err());
    store.set_enabled("Echo", true)?;
    assert!(store.profiles()?.contains(&next));
    let mut invalid = next.clone();
    invalid.usage_file = Some("relative".into());
    assert!(store.save_profile(Some(&next), invalid).is_err());
    store.save_profile(Some(&next), echo)?;
    assert_eq!(send(&store, id, "active")?, "active");
    Ok(())
}

#[test]
fn shared_limits_reject_ambiguous_or_missing_accounts_without_inheriting_totals() -> Result<()> {
    let dir = tempdir()?;
    let store = Store::at(dir.path())?;
    let file = dir.path().join("usage.json");
    let profile = Profile {
        name: "Team".into(),
        command: "codex".into(),
        args: vec![],
        home: Some(dir.path().to_owned()),
        usage_file: Some(file.clone()),
        usage_account: Some("team".into()),
    };
    store.add_profile(profile.clone())?;
    let read = || {
        store
            .providers()?
            .into_iter()
            .find(|p| p.name == "Team")
            .context("Team")
    };
    for (entries, status) in [
        (
            r#"[{"id":"team"},{"id":"team","limits":[{"percent":1}]}]"#,
            "Invalid reading",
        ),
        (r#"[{"id":"other","active":true}]"#, "Account unavailable"),
        ("[]", "Account unavailable"),
        (r#"[{"id":"team","ready":false}]"#, "Not connected"),
        (
            r#"[{"id":"team","limits":[{"percent":0.3}],"stale":true}]"#,
            "Stale",
        ),
    ] {
        fs::write(
            &file,
            format!(
                r#"{{"accounts":{entries},"limits":[{{"percent":0.3}}],"resetCredits":{{"available":3}}}}"#
            ),
        )?;
        let shown = read()?;
        assert_eq!(shown.usage_status, status);
        assert!(shown.peak.is_none() && shown.usage.is_none() && shown.reset.is_none());
    }
    let mut unnamed = profile.clone();
    unnamed.usage_account = None;
    store.save_profile(Some(&profile), unnamed)?;
    assert_eq!(read()?.usage_status, "Select an account");
    Ok(())
}

#[test]
fn branches_survive_diverging_edits_and_retries_keep_only_the_prefix() -> Result<()> {
    let (dir, store, id) = fixture()?;
    send(&store, id, "first")?;
    send(&store, id, "second")?;
    send(&store, id, "after the fork")?;
    let rows = store.messages(id)?;
    let question = rows.get(2).context("prompt")?;
    let answer = rows.get(3).context("reply")?;
    let cursor = store.prompts_after(0, 10)?;
    let fork = store.branch(answer.id, Some(0), Some("alternative"), false)?;
    assert!(fork.prompt.is_none());
    assert_eq!(cursor, store.prompts_after(0, 10)?);
    assert_eq!(store.messages(fork.thread)?.len(), 4);
    assert_ne!(
        store.messages(id)?.get(3).context("original")?.body,
        "alternative"
    );
    store.edit(question.id, "changed after branch")?;
    assert!(store.branch(question.id, Some(0), None, true).is_err());
    let branch_reply = store.messages(fork.thread)?.pop().context("branch reply")?;
    assert!(
        store
            .branch(branch_reply.id, None, Some("discarded"), true)
            .is_err()
    );
    let retry = store.branch(branch_reply.id, Some(1), None, true)?;
    let pending = retry.prompt.context("retry")?;
    assert_eq!(pending, "second");
    let output = send(&store, retry.thread, &pending)?;
    assert!(output.contains("user: first") && output.ends_with("Current request:\nsecond"));
    assert!(!output.contains("alternative") && !output.contains("after the fork"));
    assert!(store.children(id, None)?.is_empty());
    let other = store.branch(question.id, Some(1), Some("rewrite"), true)?;
    assert_eq!(other.prompt.as_deref(), Some("rewrite"));
    assert_eq!(store.messages(other.thread)?.len(), 2);
    let reopened = Store::at(dir.path())?;
    let family = reopened.branches(retry.thread, 0)?;
    assert_eq!(
        family.iter().map(|b| b.origin).collect::<Vec<_>>(),
        [None, Some(id), Some(fork.thread), Some(id)]
    );
    assert_eq!(reopened.branches(id, retry.thread)?.len(), 1);
    assert_eq!(reopened.messages(id)?.len(), 6);
    assert_eq!(
        reopened.messages(fork.thread)?.pop().context("reply")?.body,
        "alternative"
    );
    Ok(())
}

#[test]
fn redo_is_persistent_ordered_and_rejects_a_stale_or_diverged_editor() -> Result<()> {
    let (dir, store, id) = fixture()?;
    send(&store, id, "initial")?;
    for message in store.messages(id)? {
        store.edit(message.id, "one")?;
        store.edit(message.id, "two")?;
        store.undo(message.id)?;
        store.undo(message.id)?;
        let store = Store::at(dir.path())?;
        assert!(store.redo(message.id, Some(3)).is_err());
        store.redo(message.id, Some(4))?;
        let current = store
            .messages(id)?
            .into_iter()
            .find(|m| m.id == message.id)
            .context("revision")?;
        assert!(current.can_redo && current.edited && current.body == "one");
        store.redo(message.id, Some(5))?;
        assert!(store.redo(message.id, None).is_err());
        store.undo(message.id)?;
        assert!(store.edit(message.id, "").is_err());
        store.redo(message.id, None)?;
        store.undo(message.id)?;
        store.edit(message.id, "new path")?;
        assert!(store.redo(message.id, None).is_err());
    }
    assert!(
        store
            .messages(id)?
            .iter()
            .all(|m| m.body == "new path" && !m.can_redo)
    );
    Ok(())
}

#[test]
fn rewind_keeps_the_original_but_sends_only_the_earlier_context() -> Result<()> {
    let (_dir, s, id) = fixture()?;
    send(&s, id, "keep me")?;
    let old = s
        .desktop_page(id, None)?
        .0
        .last()
        .and_then(|m| m.work.clone())
        .context("missing first turn")?;
    send(&s, id, "wrong thread")?;
    let turn = s
        .desktop_page(id, None)?
        .0
        .last()
        .and_then(|m| m.work.clone())
        .context("turn")?;
    assert!(s.rewind(id, &old.turn).is_err());
    let clean = s.rewind(id, &turn.turn)?;
    assert_eq!(s.messages(clean.id)?.len(), 2);
    assert_eq!(s.messages(id)?.len(), 4);
    let sent = send(&s, clean.id, "next")?;
    assert!(sent.contains("keep me") && !sent.contains("wrong thread"));
    assert!(s.rewind(clean.id, &turn.turn).is_err());
    Ok(())
}

#[test]
fn rewind_preview_expires_after_new_turn_or_edit_even_when_text_is_restored() -> Result<()> {
    let (_dir, s, id) = fixture()?;
    assert!(s.rewind_preview(id)?.is_none());
    send(&s, id, "first")?;
    let (old, _) = s.rewind_preview(id)?.context("first")?;
    send(&s, id, "wrong thread")?;
    assert!(s.rewind_checked(&old, true).is_err());
    let (target, text) = s.rewind_preview(id)?.context("target")?;
    assert_eq!(text, "wrong thread");
    s.edit(old.prompt, "other")?;
    s.undo(old.prompt)?;
    assert!(s.rewind_checked(&target, true).is_err());
    let (current, _) = s.rewind_preview(id)?.context("refreshed")?;
    let clean = s.rewind_checked(&current, false)?;
    assert_eq!(s.messages(clean.id)?.len(), 2);
    assert_eq!(s.messages(id)?.len(), 4);
    assert!(s.rewind_preview(clean.id)?.is_none());
    Ok(())
}

#[test]
fn rewind_of_a_running_first_turn_does_not_leak_the_title_or_wait_for_a_reply() -> Result<()> {
    let (_dir, s, _) = fixture()?;
    let id = s.thread(1, "Slow", None)?;
    let agent = s.clone();
    let (tx, rx) = mpsc::channel();
    let task = thread::spawn(move || {
        agent.run_notified(
            id,
            "wrong thread",
            &AtomicBool::new(false),
            (
                |turn| {
                    drop(tx.send(turn));
                },
                |_| {},
            ),
        )
    });
    let turn = rx.recv_timeout(Duration::from_secs(5))?;
    let (target, _) = s.rewind_preview(id)?.context("live prompt")?;
    assert_eq!(turn, target.turn);
    assert!(s.rewind_checked(&target, false).is_err());
    assert!(!s.inspect(id)?.stopping);
    let clean = s.rewind_checked(&target, true)?;
    assert_eq!(clean.title, "New thread");
    assert!(s.messages(clean.id)?.is_empty());
    assert!(matches!(task.join(), Ok(Err(Error::Stopped))));
    assert_eq!(s.inspect(id)?.status, "stopped");
    assert!(s.messages(clean.id)?.is_empty());
    Ok(())
}

#[test]
fn handoff_keeps_the_original_and_sends_current_context_only_on_request() -> Result<()> {
    let (_dir, store, id) = fixture()?;
    let mut other = store.configured()?.into_iter().next().context("echo")?;
    other.name = "Other".into();
    store.add_profile(other)?;
    send(&store, id, "first")?;
    assert!(store.handoff(id, "Wrong", "Other", (None, None)).is_err());
    assert!(
        store
            .handoff(id, "Echo", "Other", (Some("unknown"), None))
            .is_err()
    );
    let next = store.handoff(id, "Echo", "Other", (None, None))?;
    assert_eq!(store.thread_by_id(id)?.provider, "Echo");
    assert_eq!(store.thread_by_id(next)?.provider, "Other");
    assert_eq!(store.messages(next)?.len(), 2);
    let last = store.messages(next)?.last().context("reply")?.id;
    let row = store.transfers(next, None)?;
    let row = row.get(&last).context("handoff row")?;
    assert_eq!(
        (row.sender.as_str(), row.to.provider.as_str()),
        ("Echo", "Other")
    );
    assert_eq!(row.state, TransferState::Pending);
    assert!(store.transfers(next, Some(last))?.is_empty());
    let text = send(&store, next, "second")?;
    assert!(text.contains("assistant: first") && text.ends_with("second"));
    assert_eq!(store.messages(id)?.len(), 2);
    let row = store.transfers(next, None)?;
    let row = row.get(&last).context("answered row")?;
    assert_eq!(row.state, TransferState::Answered);
    let shared = row.shared.context("shared context")?;
    assert_eq!((shared.messages, shared.files), (2, 0));
    assert_eq!(shared.bytes, "user: first\nassistant: first\n".len() as u64);
    Ok(())
}

/// A profile that fails when the current request mentions FAIL.
fn flaky(store: &Store) -> Result<()> {
    let mut flaky = store.configured()?.into_iter().next().context("echo")?;
    flaky.name = "Flaky".into();
    flaky.command = "sh".into();
    flaky.args = vec![
        "-c".into(),
        r#"input=$(cat); printf '%s' "$input" | tail -n 1 | grep -q FAIL && exit 3; printf '%s' "$input""#.into(),
    ];
    Ok(store.add_profile(flaky)?)
}

#[test]
fn a_pending_handoff_retargets_in_place_and_shows_failure_until_a_retry_answers() -> Result<()> {
    let (_dir, store, id) = fixture()?;
    flaky(&store)?;
    send(&store, id, "first")?;
    let branch = store.handoff(id, "Echo", "Flaky", (None, None))?;
    let last = store.messages(branch)?.last().context("reply")?.id;
    let state = |thread| -> Result<Option<(String, TransferState)>> {
        Ok(store
            .transfers(thread, None)?
            .get(&last)
            .map(|t| (t.to.provider.clone(), t.state)))
    };
    assert_eq!(
        state(branch)?,
        Some(("Flaky".into(), TransferState::Pending))
    );
    // Choosing again before a send moves the same row, as T3's pending row does.
    assert_eq!(
        store.handoff(branch, "Flaky", "Missing", (None, None))?,
        branch
    );
    assert_eq!(
        state(branch)?,
        Some(("Missing".into(), TransferState::Pending))
    );
    // Back to the provider it came from, the row hides.
    assert_eq!(
        store.handoff(branch, "Missing", "Echo", (None, None))?,
        branch
    );
    assert_eq!(store.thread_by_id(branch)?.provider, "Echo");
    assert!(store.transfers(branch, None)?.is_empty());
    assert_eq!(
        store.handoff(branch, "Echo", "Flaky", (None, None))?,
        branch
    );
    assert_eq!(
        state(branch)?,
        Some(("Flaky".into(), TransferState::Pending))
    );
    assert_eq!(store.messages(branch)?.len(), 2);
    fails_then_answers(&store, branch, last)?;
    // The source thread kept its own provider and transcript.
    assert_eq!(store.thread_by_id(id)?.provider, "Echo");
    assert_eq!(store.messages(id)?.len(), 2);
    assert_eq!(store.transfers(id, None)?.len(), 0);
    Ok(())
}

/// The first send after a handoff to Flaky fails, and the row shows it
/// until a later send carries the context again and is answered.
fn fails_then_answers(store: &Store, branch: i64, last: i64) -> Result<()> {
    let row = || -> Result<Option<Transfer>> { Ok(store.transfers(branch, None)?.remove(&last)) };
    assert!(send(store, branch, "FAIL now").is_err());
    let failed = row()?.context("failed row")?;
    assert_eq!(failed.state, TransferState::Failed);
    assert_eq!(failed.shared.map(|s| s.messages), Some(2));
    let reply = send(store, branch, "retry")?;
    assert!(reply.contains("user: FAIL now") && reply.ends_with("retry"));
    let answered = row()?.context("answered row")?;
    assert_eq!(answered.to.provider, "Flaky");
    assert_eq!(answered.state, TransferState::Answered);
    assert_eq!(answered.shared.map(|s| s.messages), Some(3));
    assert_eq!(answered.attempts, 2);
    let prompts = store.prompt_models(branch, None)?;
    let providers: Vec<_> = prompts.values().map(|p| p.provider.as_str()).collect();
    // The copied first prompt keeps the provider it went to.
    assert_eq!(providers, ["Echo", "Flaky", "Flaky"]);
    Ok(())
}

/// Another copy of Echo under `name`.
fn echo_as(store: &Store, name: &str) -> Result<()> {
    let mut echo = store.configured()?.into_iter().next().context("echo")?;
    echo.name = name.into();
    Ok(store.add_profile(echo)?)
}

#[test]
fn a_sent_handoff_names_every_provider_the_shared_context_covers() -> Result<()> {
    let (_dir, store, id) = fixture()?;
    echo_as(&store, "Other")?;
    echo_as(&store, "Third")?;
    send(&store, id, "one")?;
    send(&store, id, "two")?;
    let from = |thread: i64| -> Result<Vec<String>> {
        let rows = store.transfers(thread, None)?;
        let row = rows.values().next_back().context("row")?;
        Ok(row.from.iter().map(|e| e.provider.clone()).collect())
    };
    let first = store.handoff(id, "Echo", "Other", (None, None))?;
    send(&store, first, "three")?;
    assert_eq!(from(first)?, ["Echo"]);
    // Pending, the row names the latest model only, as T3's pending row does.
    let second = store.handoff(first, "Other", "Third", (None, None))?;
    assert_eq!(from(second)?, ["Other"]);
    // Sent, it names each model whose prompts the shared context holds, once.
    send(&store, second, "four")?;
    assert_eq!(from(second)?, ["Echo", "Other"]);
    let rows = store.transfers(second, None)?;
    assert_eq!(
        rows.values().map(|t| t.attempts).collect::<Vec<_>>(),
        [1, 1]
    );
    // Back to a provider that already answered, only the turns since count.
    let third = store.handoff(second, "Third", "Echo", (None, None))?;
    send(&store, third, "five")?;
    assert_eq!(from(third)?, ["Other", "Third"]);
    Ok(())
}

#[test]
fn a_stopped_handoff_send_stays_neutral() -> Result<()> {
    let (_dir, store, id) = fixture()?;
    send(&store, id, "first")?;
    let branch = store.handoff(id, "Echo", "Slow", (None, None))?;
    let last = store.messages(branch)?.last().context("reply")?.id;
    let outcome = store.run(branch, "stop me", &AtomicBool::new(true), |_| {});
    assert!(matches!(outcome, Err(Error::Stopped)));
    let rows = store.transfers(branch, None)?;
    assert_eq!(
        rows.get(&last).map(|t| t.state),
        Some(TransferState::Stopped)
    );
    Ok(())
}

#[test]
fn project_creation_uses_a_new_folder_and_keeps_existing_work() -> Result<()> {
    let (dir, store, _) = fixture()?;
    let parent = dir.path().to_str().context("parent")?;
    let id = store.new_repository(parent, "demo project", None)?;
    let root = dir.path().join("demo project");
    assert_eq!(
        fs::read_to_string(root.join(".git/HEAD"))?.trim(),
        "ref: refs/heads/master"
    );
    assert!(
        store
            .snapshot()?
            .projects
            .iter()
            .any(|p| p.id == id && p.name == "demo project")
    );
    fs::write(root.join("file"), "keep")?;
    for name in ["demo project", "../outside", "-x", ""] {
        assert!(store.new_repository(parent, name, None).is_err());
    }
    for url in [
        "file:///home",
        "https://user@example.org/repo",
        "--local",
        "https://example.org/../test",
    ] {
        assert!(store.new_repository(parent, "blocked", Some(url)).is_err());
    }
    assert!(!dir.path().join("blocked").exists());
    assert_eq!(fs::read_to_string(root.join("file"))?, "keep");
    Ok(())
}

fn git_output(path: &str, args: &[&str]) -> Result<String> {
    let out = std::process::Command::new("git")
        .current_dir(path)
        .args(args)
        .output()?;
    anyhow::ensure!(out.status.success(), "git {args:?} failed");
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn a_worktree_that_fails_its_project_check_leaves_nothing_behind() -> Result<()> {
    let (dir, store, _) = fixture()?;
    let source = repository(&dir.path().join("source with spaces"), "master")?;
    let unborn = dir.path().join("unborn");
    let plain = dir.path().join("plain");
    for folder in [&unborn, &plain] {
        fs::create_dir(folder)?;
    }
    let unborn = unborn.canonicalize()?.to_string_lossy().into_owned();
    let plain = plain.canonicalize()?.to_string_lossy().into_owned();
    git_output(&unborn, &["init", "-q", "-b", "master"])?;
    let project = store.project("source", std::slice::from_ref(&source))?;
    let empty = store.project("unborn", std::slice::from_ref(&unborn))?;
    let folder = store.project("plain", std::slice::from_ref(&plain))?;
    let both = store.project("both", &[source.clone(), plain.clone()])?;
    let state = || -> Result<_> {
        let created = fs::read_dir(store.directory().join("worktrees")).map_or(0, Iterator::count);
        Ok((
            created,
            store.snapshot()?.projects.len(),
            git_output(&source, &["branch", "--list"])?,
            git_output(&source, &["worktree", "list", "--porcelain"])?,
            git_output(&unborn, &["worktree", "list", "--porcelain"])?,
        ))
    };
    let before = state()?;
    for (target, branch) in [
        (project, "-c"),
        (project, "bad..name"),
        (project, "master"),
        (empty, "first"),
        (folder, "plain"),
        (both, "ambiguous"),
    ] {
        assert!(store.worktree(target, branch).is_err(), "{branch}");
        assert_eq!(state()?, before, "{branch} left a change behind");
    }
    let checkout = store.worktree(project, "parallel")?;
    let roots = store
        .snapshot()?
        .projects
        .into_iter()
        .find(|p| p.id == checkout)
        .context("checkout project")?
        .roots;
    let root = roots.first().context("checkout root")?;
    assert_eq!(
        fs::read_to_string(std::path::Path::new(root).join("data"))?,
        "master"
    );
    assert!(git_output(&source, &["branch", "--list", "parallel"])?.contains("parallel"));
    Ok(())
}
