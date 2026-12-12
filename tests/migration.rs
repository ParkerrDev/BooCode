use anyhow::{Context, Result};
use omarchycode::Store;
use rusqlite::Connection;
use std::{fs, path::Path, sync::atomic::AtomicBool};

fn checkout(db: &Connection, path: &Path) -> Result<()> {
    db.execute(
        "UPDATE orchestration_v2_projection_threads SET payload_json=json_object('worktreePath',?)",
        [path.to_str().context("checkout path")?],
    )?;
    Ok(())
}

fn fixture(dir: &Path) -> Result<Connection> {
    let db = Connection::open(dir.join("source.sqlite"))?;
    db.execute_batch(r#"
        CREATE TABLE projection_projects AS SELECT 'project' project_id,'example' title,NULL workspace_root,NULL deleted_at;
        CREATE TABLE orchestration_v2_projection_threads AS SELECT 'thread' thread_id,'project' project_id,'test' title,'Echo' default_provider,1 created_at,NULL deleted_at,'{}' payload_json;
        CREATE TABLE orchestration_v2_projection_messages AS SELECT 'msg' message_id,'user' role,'{"text":"","attachments":[{"id":"safe-id","name":"../test.md","mimeType":"text/plain","sizeBytes":5}]}' payload_json,'thread' thread_id,0 streaming,1 created_at;
        CREATE TABLE orchestration_v2_projection_turn_items AS SELECT 'thread' thread_id,'activity' turn_item_id,'command_execution' type,'completed' status,'{"title":"old command"}' payload_json,'2026-01-01' updated_at;
        INSERT INTO orchestration_v2_projection_turn_items VALUES('thread','secret','secret_request','pending','{}','2026-01-01');
    "#)?;
    let dir = dir.canonicalize()?;
    db.execute(
        "UPDATE projection_projects SET workspace_root=?",
        [dir.to_str().context("project path")?],
    )?;
    checkout(&db, &dir.join("checkout"))?;
    fs::create_dir(dir.join("attachments"))?;
    fs::write(dir.join("attachments/safe-id.txt"), "hello")?;
    Ok(db)
}

#[test]
fn repeat_archive_fills_references_once_and_keeps_local_edits() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let _db = fixture(root)?;
    let old = root.join("source.sqlite");
    let s = Store::at(root.join("app"))?;
    let first = s.migrate_t3(&old, false)?;
    assert_eq!(
        (first.imported, first.attachments, first.unavailable),
        (1, 1, 1)
    );
    assert_eq!(s.prompts("")?, Vec::<String>::new());
    let index = s.snapshot()?;
    let thread = index.threads.first().context("thread")?;
    let project = index
        .projects
        .iter()
        .find(|p| p.id == thread.project)
        .context("checkout")?;
    assert_eq!(
        project.roots,
        vec![
            root.canonicalize()?
                .join("checkout")
                .to_string_lossy()
                .into_owned()
        ]
    );
    let id = s.messages(thread.id)?.first().context("file message")?.id;
    let file = s.attachments(id)?.first().context("metadata")?.id;
    let export = root.join("copy");
    assert!(s.export_attachment(file, &export).is_err());
    s.edit(id, "local")?;
    let next = s.migrate_t3(&old, true)?;
    assert_eq!((next.imported, next.unavailable, next.events), (0, 0, 1));
    let again = s.migrate_t3(&old, true)?;
    assert_eq!((again.events, again.imported), (0, 0));
    assert_eq!(
        s.messages(thread.id)?.first().context("retained")?.body,
        "local"
    );
    let actions = s.activity(thread.id, None)?;
    assert_eq!(actions.len(), 1);
    let action = actions.first().context("event")?;
    assert_eq!(action.title.as_deref(), Some("old command"));
    assert_eq!(s.activity(thread.id, Some(action.id))?.len(), 0);
    fs::remove_dir_all(root.join("attachments"))?;
    s.export_attachment(file, &export)?;
    assert_eq!(fs::read_to_string(&export)?, "hello");
    fs::write(&export, "newer")?;
    assert!(s.export_attachment(file, &export).is_err());
    assert_eq!(fs::read_to_string(&export)?, "newer");
    Ok(())
}

#[test]
fn invalid_file_rolls_back_the_import_and_symlinks_are_ignored() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let _db = fixture(root)?;
    let s = Store::at(root.join("app"))?;
    let old = root.join("source.sqlite");
    let file = root.join("attachments/safe-id.txt");
    fs::write(&file, "truncated")?;
    assert!(s.migrate_t3(&old, true).is_err());
    assert_eq!(s.snapshot()?.threads.len(), 0);
    assert_eq!(s.snapshot()?.projects.len(), 1);
    fs::remove_file(&file)?;
    std::os::unix::fs::symlink(&old, &file)?;
    let missing = s.migrate_t3(&old, true)?;
    assert_eq!(missing.unavailable, 1);
    Ok(())
}

#[test]
fn a_missing_checkout_never_runs_in_the_parent_directory() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let _db = fixture(root)?;
    let s = Store::at(root.join("app"))?;
    fs::write(
        s.directory().join("providers.json"),
        r#"[{"name":"Echo","command":"pwd"}]"#,
    )?;
    s.import_t3(&root.join("source.sqlite"))?;
    let id = s.snapshot()?.threads.first().context("imported")?.id;
    let mut text = String::new();
    let result = s.run(id, "check", &AtomicBool::new(false), |part| {
        text.push_str(part);
    });
    assert!(result.is_err());
    assert_eq!(text, "");
    fs::create_dir(root.join("checkout"))?;
    s.run(id, "retry", &AtomicBool::new(false), |part| {
        text.push_str(part);
    })?;
    assert_eq!(
        fs::canonicalize(text.trim())?,
        root.join("checkout").canonicalize()?
    );
    Ok(())
}

#[test]
fn reimport_never_moves_a_locally_delegated_parent() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let db = fixture(root)?;
    let s = Store::at(root.join("app"))?;
    let source = root.join("source.sqlite");
    db.execute(
        "UPDATE orchestration_v2_projection_threads SET payload_json='{}'",
        [],
    )?;
    s.import_t3(&source)?;
    let parent = s.snapshot()?.threads.first().context("thread")?.clone();
    let child = s.thread(parent.project, "Codex", Some(parent.id))?;
    checkout(&db, &root.join("elsewhere"))?;
    assert!(s.import_t3(&source).is_err());
    assert_eq!(
        s.thread_by_id(child)?.project,
        s.thread_by_id(parent.id)?.project
    );
    assert_eq!(s.snapshot()?.projects.len(), 2);
    Ok(())
}

#[test]
fn reimport_keeps_a_local_branch_and_its_original_in_one_project() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let db = fixture(&root)?;
    let store = Store::at(root.join("app"))?;
    let source = root.join("source.sqlite");
    checkout(&db, &root)?;
    store.import_t3(&source)?;
    let thread = store.snapshot()?.threads.first().context("thread")?.id;
    let message = store.messages(thread)?.first().context("message")?.id;
    let branch = store.branch(message, None, None, false)?;
    checkout(&db, &root.join("checkout"))?;
    assert!(store.import_t3(&source).is_err());
    assert_eq!(
        store.thread_by_id(thread)?.project,
        store.thread_by_id(branch.thread)?.project
    );
    Ok(())
}

#[test]
fn remapping_requires_an_untouched_checkout() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let db = fixture(&root)?;
    let store = Store::at(root.join("app"))?;
    let source = root.join("source.sqlite");
    checkout(&db, &root)?;
    assert_eq!(store.migrate_t3(&source, false)?.worktrees, 0);
    let thread = store.snapshot()?.threads.first().context("thread")?.clone();
    let message = store.messages(thread.id)?.first().context("message")?.id;
    checkout(&db, &root.join("checkout"))?;

    let folder = root.to_str().context("project path")?;
    store.set_folder(thread.id, Some(folder))?;
    assert!(store.import_t3(&source).is_err());
    let kept = store.thread_by_id(thread.id)?;
    assert_eq!(kept.project, thread.project);
    assert_eq!(kept.folder.as_deref(), Some(folder));

    store.set_folder(thread.id, None)?;
    store.edit(message, "local edit")?;
    assert!(store.import_t3(&source).is_err());
    assert_eq!(store.thread_by_id(thread.id)?.project, thread.project);
    store.undo(message)?;
    let moved = store.migrate_t3(&source, false)?;
    assert_eq!((moved.worktrees, moved.imported), (1, 0));
    assert_ne!(store.thread_by_id(thread.id)?.project, thread.project);
    Ok(())
}

#[test]
fn checkout_changes_cannot_detach_an_assigned_pull_request() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let db = fixture(&root)?;
    let store = Store::at(root.join("app"))?;
    let source = root.join("source.sqlite");
    checkout(&db, &root)?;
    store.import_t3(&source)?;
    let thread = store.snapshot()?.threads.first().context("thread")?.clone();
    store.alerts_enable(thread.project, "example/project", true)?;
    store.link_alert(thread.id, "example/project", "pr:7")?;
    checkout(&db, &root.join("checkout"))?;
    assert!(store.import_t3(&source).is_err());
    assert_eq!(store.thread_by_id(thread.id)?.project, thread.project);
    Ok(())
}

#[test]
fn import_rejects_changed_attachment_metadata_before_filling_a_reference() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let db = fixture(root)?;
    let s = Store::at(root.join("app"))?;
    let source = root.join("source.sqlite");
    s.import_t3(&source)?;
    let id = s.snapshot()?.threads.first().context("thread")?.id;
    let msg = s.messages(id)?.first().context("message")?.id;
    let original: String = db.query_row(
        "SELECT payload_json FROM orchestration_v2_projection_messages",
        [],
        |row| row.get(0),
    )?;
    for (from, to) in [("text/plain", "image/gif"), ("../test.md", "other.txt")] {
        db.execute(
            "UPDATE orchestration_v2_projection_messages SET payload_json=?",
            [original.replace(from, to)],
        )?;
        assert!(s.migrate_t3(&source, true).is_err());
        assert!(!s.attachments(msg)?.first().context("file")?.available);
    }
    Ok(())
}

#[test]
fn attachment_limit_includes_existing_references_on_repeat_import() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let db = fixture(root)?;
    let s = Store::at(root.join("app"))?;
    let source = root.join("source.sqlite");
    let references = |ids: Vec<u16>| -> Result<()> {
        let files: Vec<_> = ids
            .into_iter()
            .map(|i| {
                serde_json::json!({
                    "id": format!("file{i}"),
                    "name": "note",
                    "mimeType": "text/plain",
                    "sizeBytes": 1
                })
            })
            .collect();
        db.execute(
            "UPDATE orchestration_v2_projection_messages SET payload_json=?",
            [serde_json::json!({"attachments":files}).to_string()],
        )?;
        Ok(())
    };
    references(vec![1, 1])?;
    db.execute(
        "UPDATE orchestration_v2_projection_messages
         SET payload_json=json_set(payload_json,'$.attachments[1].name','other')",
        [],
    )?;
    assert!(s.import_t3(&source).is_err());
    assert!(s.snapshot()?.threads.is_empty());
    references(vec![1, 1])?;
    let first = s.migrate_t3(&source, false)?;
    assert_eq!(
        (first.imported, first.attachments, first.unavailable),
        (1, 1, 1)
    );
    references((0..128).collect())?;
    assert_eq!(s.migrate_t3(&source, false)?.attachments, 128);
    assert_eq!(s.import_t3(&source)?, 0);
    let thread = s.snapshot()?.threads.first().context("thread")?.id;
    let message = s.messages(thread)?.first().context("message")?.id;
    references(vec![127, 128])?;
    assert!(s.import_t3(&source).is_err());
    assert_eq!(s.attachments(message)?.len(), 128);
    Ok(())
}

#[test]
fn a_long_import_keeps_the_oldest_file_and_all_newer_replies_reachable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut db = fixture(root)?;
    let s = Store::at(root.join("app"))?;
    let tx = db.transaction()?;
    {
        let mut append = tx.prepare(
            "INSERT INTO orchestration_v2_projection_messages
             VALUES(?1, 'assistant',json_object('text',?1||':'||hex(zeroblob(4096))),'thread',0,2)",
        )?;
        for number in 1..=4096 {
            append.execute([number.to_string()])?;
        }
    }
    tx.commit()?;
    let source = root.join("source.sqlite");
    assert_eq!(s.import_t3(&source)?, 4097);
    let thread = s.snapshot()?.threads.first().context("thread")?.id;
    let mut cursor = None;
    let mut numbers = Vec::new();
    for _ in 0..=4097 {
        let page = s.messages_before(thread, cursor)?;
        let Some(first) = page.first() else { break };
        cursor = Some(first.id);
        for reply in page.iter().rev().filter(|m| m.role == "assistant") {
            let (number, _) = reply.body.split_once(':').context("reply number")?;
            numbers.push(number.parse::<u32>()?);
        }
    }
    assert_eq!(numbers, (1..=4096).rev().collect::<Vec<_>>());
    let files = s.attachments(cursor.context("oldest message")?)?;
    assert_eq!(files.first().context("file")?.name, "../test.md");
    assert_eq!(s.import_t3(&source)?, 0);
    Ok(())
}

#[test]
fn archived_text_cannot_block_a_later_reusable_prompt() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let db = fixture(root)?;
    let app = root.join("app");
    fs::create_dir(&app)?;
    let legacy = Connection::open(app.join("state.db"))?;
    legacy.execute_batch(
        "CREATE TABLE prompts(id INTEGER PRIMARY KEY,body TEXT NOT NULL UNIQUE);
         PRAGMA user_version=1;",
    )?;
    legacy.execute("INSERT INTO prompts(body) VALUES(?)", ["x".repeat(524_289)])?;
    let s = Store::at(&app)?;
    let payloads = [
        "\n\t".to_owned(),
        "abc\0xyz".into(),
        "y".repeat(131_073),
        "share me".into(),
    ];
    for (i, body) in payloads.into_iter().enumerate() {
        db.execute(
            "INSERT INTO orchestration_v2_projection_messages VALUES(?1,'user',?2,'thread',0,2)",
            [
                format!("m{i}"),
                serde_json::json!({"text":body}).to_string(),
            ],
        )?;
    }
    s.import_t3(&root.join("source.sqlite"))?;
    let id = s.snapshot()?.threads.first().context("thread")?.id;
    let messages = s.messages(id)?;
    assert_eq!(messages.len(), 5);
    assert_eq!(s.prompts("")?, vec!["share me"]);
    let page = s.prompts_after(0, 1)?;
    let (cursor, body) = page.first().context("page")?;
    assert_eq!(body, "share me");
    let archived = messages
        .iter()
        .find(|m| m.body == "abc\0xyz")
        .context("archived user prompt")?;
    s.edit(archived.id, "usable revision")?;
    s.undo(archived.id)?;
    let next = s.prompts_after(*cursor, 10)?;
    assert_eq!(next.len(), 1);
    assert_eq!(next.first().context("edited prompt")?.1, "usable revision");
    Ok(())
}
