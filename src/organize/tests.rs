use crate::{Source, Store};
use anyhow::{Context, Result};
use rusqlite::Connection;
use serde_json::json;
use std::fs;

#[test]
fn jsonl_is_repeatable_scoped_and_excludes_tool_data() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let home = dir.path();
    let store = Store::at(home.join("state"))?;
    let codex = home.join(".codex/sessions/2026/12/12");
    let claude = home.join(".claude/projects/chat");
    fs::create_dir_all(&codex)?;
    fs::create_dir_all(&claude)?;
    let rows = [
        json!({"type":"session_meta","payload":{"id":"same","cwd":home}}),
        json!({"type":"response_item","payload":{"type":"message","role":"developer","content":"hidden"}}),
        json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Fix the build"}]}}),
        json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Done"}]}}),
    ];
    fs::write(
        codex.join("chat.jsonl"),
        rows.map(|v| v.to_string()).join("\n"),
    )?;
    let row = json!({"type":"user","sessionId":"same","uuid":"id","cwd":home,"message":{"role":"user","content":[{"type":"tool_result","text":"hidden"},{"type":"text","text":"Design sidebar"}]}});
    fs::write(claude.join("chat.jsonl"), row.to_string())?;
    assert_eq!(store.import_local(home, Source::Codex)?.added, 2);
    assert_eq!(store.import_local(home, Source::Claude)?.added, 1);
    let threads = store.snapshot()?.threads;
    assert_eq!(threads.len(), 2);
    let a = threads.first().context("first")?;
    let b = threads.last().context("last")?;
    assert_eq!(a.project, b.project);
    let msg = store.messages(b.id)?.first().context("question")?.clone();
    assert_eq!(msg.body, "Fix the build");
    store.edit(msg.id, "Local edit")?;
    assert_eq!(store.import_local(home, Source::Codex)?.added, 0);
    assert_eq!(
        store.messages(b.id)?.first().context("edit")?.body,
        "Local edit"
    );
    assert_eq!(
        store.messages(a.id)?.first().context("Claude")?.body,
        "Design sidebar"
    );
    assert_eq!(store.prompts("hidden")?, Vec::<String>::new());
    let project = store
        .snapshot()?
        .projects
        .into_iter()
        .find(|p| p.id == a.project)
        .context("original checkout")?;
    let path = claude.to_str().context("clone")?;
    store.edit_project(&project, "Renamed", path)?;
    let report = store.import_local(home, Source::Claude)?;
    assert_eq!((report.added, report.skipped), (0, 0));
    let updated = store
        .snapshot()?
        .projects
        .into_iter()
        .find(|p| p.id == a.project)
        .context("moved checkout")?;
    assert_eq!(updated.name, "Renamed");
    assert_eq!(updated.roots, [path]);
    Ok(())
}

#[test]
fn merge_during_run_keeps_originals_and_skips_new_output() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let a = store.thread(1, "Codex", None)?;
    let b = store.thread(1, "Claude", None)?;
    let db = store.db()?;
    db.execute(
        "INSERT INTO messages(thread,role,body) VALUES(?,'user','Alpha'),(?,'assistant','Beta')",
        [a, b],
    )?;
    db.execute("UPDATE threads SET status='running' WHERE id=?", [a])?;
    let branch = store.snapshot_branch(a, None)?;
    let merged = store.snapshot_branch(a, Some(b))?;
    assert!(store.snapshot_branch(a, Some(a)).is_err());
    db.execute(
        "INSERT INTO messages(thread,role,body) VALUES(?,'assistant','Late')",
        [a],
    )?;
    assert_eq!(store.messages(branch.thread)?.len(), 1);
    assert_eq!(
        store
            .messages(merged.thread)?
            .iter()
            .map(|m| m.body.as_str())
            .collect::<Vec<_>>(),
        ["Alpha", "Beta"]
    );
    assert_eq!(store.messages(a)?.len(), 2);
    assert_eq!(store.thread_by_id(a)?.status, "running");
    assert!(
        store
            .edit(store.messages(a)?.first().context("live")?.id, "bad")
            .is_err()
    );
    assert_eq!(store.messages(b)?.len(), 1);
    Ok(())
}

#[test]
fn grouping_undo_and_project_edits_refuse_stale_writes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let a = store.thread(1, "Codex", None)?;
    let b = store.thread(1, "Claude", None)?;
    let db = store.db()?;
    db.execute("INSERT INTO messages(thread,role,body) VALUES(?,'user','Design sidebar'),(?,'user','Fix search')",[a,b])?;
    let plan = store.organize_preview(false)?;
    let project = store
        .snapshot()?
        .projects
        .first()
        .context("project")?
        .clone();
    db.execute("UPDATE threads SET status='running' WHERE id=?", [a])?;
    assert!(store.organize_apply(&plan).is_err());
    assert!(store.groups()?.is_empty());
    db.execute("UPDATE threads SET status='idle' WHERE id=?", [a])?;
    store.organize_apply(&plan)?;
    assert_eq!(store.groups()?.get(&b).context("missing label")?, "Fixes");
    assert_eq!(store.thread_by_id(a)?.title, "Design sidebar");
    store.organize_undo()?;
    assert!(store.groups()?.is_empty());
    assert_eq!(store.thread_by_id(a)?.title, "New thread");
    let clone = tempfile::tempdir()?;
    let path = clone.path().to_str().context("folder")?;
    db.execute(
        "INSERT INTO bs_sessions VALUES(?,'old',1,'session',NULL)",
        [a],
    )?;
    store.edit_project(&project, "Renamed", path)?;
    assert_eq!(
        db.query_row("SELECT count(*) FROM bs_sessions", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    assert!(store.edit_project(&project, "Stale", path).is_err());
    assert_eq!(
        store.snapshot()?.projects.first().context("renamed")?.name,
        "Renamed"
    );
    Ok(())
}

#[test]
fn opencode_uses_text_parts_in_message_order() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join(".local/share/opencode");
    fs::create_dir_all(&root)?;
    let db = Connection::open(root.join("opencode.db"))?;
    db.execute_batch(
        r#"
    CREATE TABLE session(id,directory,title,time_created);
    CREATE TABLE message(id,session_id,time_created,data);
    CREATE TABLE part(id,session_id,message_id,time_created,data);
    INSERT INTO session VALUES('s','/repo','Trial',1);
    INSERT INTO message VALUES('m','s',1,'{"role":"user"}'),
    ('m2','s',2,'{"role":"assistant","providerID":"local","modelID":"test"}');
    INSERT INTO part VALUES('a','s','m',2,'{"type":"text","text":"Visible"}'),
    ('b','s','m',3,'{"type":"text","text":"Synthetic","synthetic":true}'),
    ('c','s','m',4,'{"type":"tool","text":"Hidden"}');
    "#,
    )?;
    let store = Store::at(dir.path().join("state"))?;
    assert_eq!(store.import_local(dir.path(), Source::OpenCode)?.added, 1);
    assert_eq!(store.import_local(dir.path(), Source::OpenCode)?.added, 0);
    assert_eq!(store.prompts("")?, ["Visible"]);
    let data = store.snapshot()?;
    let thread = data.threads.first().context("OpenCode")?;
    assert_eq!(thread.model.as_deref(), Some("local/test"));
    Ok(())
}

#[test]
fn labels_must_cover_each_thread_exactly_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let a = store.thread(1, "Codex", None)?;
    let b = store.thread(1, "Claude", None)?;
    store.db()?.execute("INSERT INTO messages(thread,role,body) VALUES(?,'user','Design sidebar'),(?,'user','Fix search')",[a,b])?;
    let mut batch = store.organize_preview(false)?;
    let label = |id| json!({"id":id,"title":"Check sync","group":"Sync"});
    let response = |id| json!({"items":[label(a),label(id)]}).to_string();
    let original = batch.clone();
    assert!(super::decode(&mut batch, &response(a)).is_err());
    assert!(super::decode(&mut batch, &response(999)).is_err());
    assert_eq!(batch, original);
    super::decode(
        &mut batch,
        &format!("{}\n\nI grouped these together.", response(b)),
    )?;
    assert!(batch.iter().all(|p| p.group == "Sync"));
    Ok(())
}

#[test]
#[ignore = "requires a local inference server on port 8082"]
fn local_organizer_previews_without_writing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let a = store.thread(1, "Codex", None)?;
    let b = store.thread(1, "Claude", None)?;
    store.db()?.execute("INSERT INTO messages(thread,role,body) VALUES(?,'user','Add mobile QR scanning'),(?,'user','Fix project sidebar icons')",[a,b])?;
    let plan = store.organize_preview(true)?;
    assert_eq!(plan.len(), 2);
    assert!(store.groups()?.is_empty());
    store.organize_apply(&plan)?;
    for p in &plan {
        assert_eq!(store.groups()?.get(&p.id), Some(&p.group));
        assert_eq!(store.thread_by_id(p.id)?.title, p.title);
    }
    store.organize_undo()?;
    assert!(store.groups()?.is_empty());
    Ok(())
}

#[test]
fn import_keeps_the_last_compatible_selection_and_respects_later_picks() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let store = Store::at(root.join("private"))?;
    let codex = root.join(".codex/sessions");
    let claude = root.join(".claude/projects");
    fs::create_dir_all(&codex)?;
    fs::create_dir_all(&claude)?;
    let records = [
        json!({"type":"session_meta","payload":{"id":"abc","cwd":root}}),
        json!({"type":"turn_context","payload":{"model":"older","effort":"low"}}),
        json!({"type":"response_item","payload":{"type":"message","role":"user","content":"Build"}}),
        json!({"type":"turn_context","payload":{"model":"latest","effort":"high"}}),
    ];
    fs::write(
        codex.join("a.jsonl"),
        records.map(|r| r.to_string()).join(
            "
",
        ),
    )?;
    fs::write(
        claude.join("a.jsonl"),
        json!({"type":"assistant","sessionId":"xyz","uuid":"answer",
        "cwd":root,"message":{"model":"claude-sonnet-4-6","role":"assistant","content":"Done"}})
        .to_string(),
    )?;
    store.import_local(root, Source::Codex)?;
    store.import_local(root, Source::Claude)?;
    let data = store.snapshot()?;
    let first = data
        .threads
        .iter()
        .find(|t| t.provider == "Codex")
        .context("Codex thread")?;
    assert_eq!(first.model.as_deref(), Some("latest"));
    assert_eq!(first.effort.as_deref(), Some("high"));
    let second = data
        .threads
        .iter()
        .find(|t| t.provider == "Claude")
        .context("Claude thread")?;
    assert_eq!(second.model.as_deref(), Some("claude-sonnet-4-6"));
    store.set_model(first.id, Some("my-local-edit"))?;
    store.import_local(root, Source::Codex)?;
    assert_eq!(
        store.thread_by_id(first.id)?.model.as_deref(),
        Some("my-local-edit")
    );
    Ok(())
}

#[test]
fn cancellation_and_bad_final_batch_leave_no_plan_or_partial_changes() -> Result<()> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let log = dir.path().join("requests");
    let script = r"import sys, json
payload=json.loads(sys.stdin.read().splitlines()[-1])
items=payload['threads']
with open(sys.argv[1],'a') as f:
    print(len(items),file=f)
print(json.dumps({'items':[{'id': row['id'] if len(items)>1 else -1, 'group':'Done', 'title':'Label'} for row in items]}))";
    store.add_profile(crate::Profile {
        name: "Test".into(),
        command: "python3".into(),
        args: vec!["-c".into(), script.into(), log.display().to_string()],
        home: None,
        usage_account: None,
        usage_file: None,
    })?;
    let db = store.db()?;
    for _ in 0..33 {
        let id = store.thread(1, "Codex", None)?;
        db.execute(
            "INSERT INTO messages(thread,role,body) VALUES(?,'user','One task')",
            [id],
        )?;
    }
    let thread = store.thread(1, "Test", None)?;
    let stop = AtomicBool::new(true);
    assert!(matches!(
        store.run_organizer(thread, super::DRAFT, &stop, |_| {}),
        Err(crate::Error::Stopped)
    ));
    assert!(!log.exists());
    assert_eq!(store.thread_by_id(thread)?.status, "stopped");
    stop.store(false, Ordering::Release);
    assert!(
        store
            .run_organizer(thread, super::DRAFT, &stop, |_| {})
            .is_err()
    );
    assert_eq!(fs::read_to_string(log)?, "32\n1\n");
    assert_eq!(store.thread_by_id(thread)?.status, "failed");
    assert_eq!(
        db.query_row("SELECT count(*) FROM organization_plans", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    assert_eq!(store.thread_by_id(1)?.title, "New thread");
    assert!(store.groups()?.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires a local inference server on port 8082"]
fn local_skill_batches_preserve_every_thread_through_review_and_undo() -> Result<()> {
    use std::sync::atomic::AtomicBool;
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let log = dir.path().join("calls.jsonl");
    store.add_profile(crate::Profile {
        name: "Loopback".into(),
        command: "python3".into(),
        args: vec![
            "-c".into(),
            include_str!("../../tests/organizer.py").into(),
            log.display().to_string(),
        ],
        home: None,
        usage_account: None,
        usage_file: None,
    })?;
    let db = store.db()?;
    for n in 1..=36 {
        let thread = store.thread(1, "Codex", None)?;
        let task = match n % 3 {
            0 => format!("Fix broken QR pairing for test device {n}"),
            1 => format!("Correct contrast in sidebar project icon {n}"),
            _ => format!("Package and sign the Mac release for build {n}"),
        };
        db.execute(
            "INSERT INTO messages(thread,role,body) VALUES(?,'user',?)",
            rusqlite::params![thread, task],
        )?;
    }
    let thread = store.thread(1, "Loopback", None)?;
    let prompt = format!(
        "{} Use Pairing, Sidebar and Releases as folders. Keep the number in each title.",
        super::DRAFT
    );
    store.run_organizer(thread, &prompt, &AtomicBool::new(false), |_| {})?;
    assert_eq!(fs::read_to_string(log)?, "32\n4\n");
    let (history, _) = store.desktop_page(thread, None)?;
    let reply = history.last().context("organizer reply")?;
    let work = reply.work.as_ref().context("organizer activity")?;
    assert_eq!(store.reply_for_turn(thread, &work.turn)?, Some(reply.id));
    let plan = store.organization_plan(thread, reply.id)?;
    assert_eq!(plan.len(), 36);
    assert!(store.groups()?.is_empty());
    store.organize_apply(&plan)?;
    let groups = store.groups()?;
    assert_eq!(groups.len(), 36);
    for item in plan.iter().take(36) {
        assert_eq!(groups.get(&item.id), Some(&item.group));
        assert_eq!(store.thread_by_id(item.id)?.title, item.title);
    }
    store.organize_undo()?;
    assert!(store.groups()?.is_empty());
    for item in plan.iter().take(36) {
        assert_eq!(store.thread_by_id(item.id)?.title, item.before);
    }
    Ok(())
}

#[test]
fn legacy_plan_recovers_its_project_and_rejects_moves_before_apply() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let other = store.project("Other", &[dir.path().to_string_lossy().into_owned()])?;
    let thread = store.thread(1, "Codex", None)?;
    let organizer = store.thread(1, "Claude", None)?;
    let db = store.db()?;
    db.execute(
        "INSERT INTO messages(thread,role,body) VALUES(?,'assistant','Review')",
        [organizer],
    )?;
    let message = db.last_insert_rowid();
    let prior =
        json!([{"id":thread,"before":"New thread","previous":"","title":"Links","group":"Review"}]);
    db.execute(
        "INSERT INTO organization_plans VALUES(?,?)",
        rusqlite::params![message, prior.to_string()],
    )?;
    let plan = store.organization_plan(organizer, message)?;
    assert_eq!(plan.first().context("missing suggestion")?.project, 1);
    store.organize_apply(&plan)?;
    assert_eq!(
        store.organization_review(organizer, message)?,
        Vec::<super::Proposal>::new()
    );
    store.organize_undo()?;
    assert_eq!(store.organization_review(organizer, message)?, plan);
    db.execute("UPDATE threads SET project=? WHERE id=?", [other, thread])?;
    assert!(store.organize_apply(&plan).is_err());
    assert_eq!(store.thread_by_id(thread)?.title, "New thread");
    assert!(store.groups()?.is_empty());
    Ok(())
}

#[test]
fn accept_one_organization_proposal_with_a_separate_explanation() {
    let value = json!({"items":[{"id":7,"title":"Fix unexpected } in JSON","group":"Parsing"}]});
    let summary = "Both threads stay in one folder called `Parsing`. No files changed.";
    for text in [
        format!("{value}\n\n{summary}"),
        format!("```json\n{value}\n```\r\n\r\n{summary}"),
    ] {
        let result = super::proposal(&text);
        assert!(result.is_ok_and(|a| {
            a.items
                .first()
                .is_some_and(|p| p.id == 7 && p.title == "Fix unexpected } in JSON")
        }));
    }
    for text in [
        format!("The proposal follows.\n{value}"),
        format!("{value} ignored"),
        format!("```json\n{value}"),
        format!("{value}\n\n{value}"),
        format!("{value}\n\nCorrection follows\n{value}"),
        format!("{value}\n\nAlternative\n```\n[]\n```"),
        format!("{value}\n\n{}", "z".repeat(2048)),
    ] {
        assert!(super::proposal(&text).is_err());
    }
}
