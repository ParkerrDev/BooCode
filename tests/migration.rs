use anyhow::{Context, Result};
use omarchycode::Store;
use rusqlite::Connection;
use std::{fs, path::Path, sync::atomic::AtomicBool};

fn fixture(dir: &Path) -> Result<Connection> {
    let db = Connection::open(dir.join("source.sqlite"))?;
    db.execute_batch(r#"
        CREATE TABLE projection_projects AS SELECT 'project' project_id,'example' title,'/tmp' workspace_root,NULL deleted_at;
        CREATE TABLE orchestration_v2_projection_threads AS SELECT 'thread' thread_id,'project' project_id,'test' title,'Echo' default_provider,1 created_at,NULL deleted_at,'{"worktreePath":"/unavailable-test-checkout"}' payload_json;
        CREATE TABLE orchestration_v2_projection_messages AS SELECT 'msg' message_id,'user' role,'{"text":"","attachments":[{"id":"safe-id","name":"../test.md","mimeType":"text/plain","sizeBytes":5}]}' payload_json,'thread' thread_id,0 streaming,1 created_at;
        CREATE TABLE orchestration_v2_projection_turn_items AS SELECT 'thread' thread_id,'activity' turn_item_id,'command_execution' type,'completed' status,'{"title":"old command"}' payload_json,'2026-01-01' updated_at;
        INSERT INTO orchestration_v2_projection_turn_items VALUES('thread','secret','secret_request','pending','{}','2026-01-01');
    "#)?;
    db.execute("UPDATE orchestration_v2_projection_threads SET payload_json=json_object('worktreePath',?1)",[dir.join("checkout").to_string_lossy().as_ref()])?;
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
        vec![root.join("checkout").to_string_lossy().into_owned()]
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
    db.execute("UPDATE orchestration_v2_projection_threads SET payload_json=json_object('worktreePath','/elsewhere')",[])?;
    assert!(s.import_t3(&source).is_err());
    assert_eq!(
        s.thread_by_id(child)?.project,
        s.thread_by_id(parent.id)?.project
    );
    assert_eq!(s.snapshot()?.projects.len(), 2);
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
    db.execute("UPDATE orchestration_v2_projection_messages SET payload_json=replace(payload_json,'text/plain','image/gif')",[])?;
    assert!(s.migrate_t3(&source, true).is_err());
    let id = s.snapshot()?.threads.first().context("thread")?.id;
    let msg = s.messages(id)?.first().context("message")?.id;
    assert!(!s.attachments(msg)?.first().context("file")?.available);
    Ok(())
}

#[test]
fn archived_text_cannot_block_a_later_reusable_prompt() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let db = fixture(root)?;
    let s = Store::at(root.join("app"))?;
    let legacy = Connection::open(s.directory().join("state.db"))?;
    legacy.execute("INSERT INTO prompts(body) VALUES(?)", ["x".repeat(524_289)])?;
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
    assert_eq!(s.messages(id)?.len(), 5);
    assert_eq!(s.prompts("")?, vec!["share me"]);
    assert_eq!(
        s.prompts_after(0, 1)?.first().context("page")?.1,
        "share me"
    );
    Ok(())
}
