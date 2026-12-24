use anyhow::{Context, Result};
use omarchycode::Store;
use rusqlite::Connection;
use std::{fs, path::Path, sync::atomic::AtomicBool};

#[test]
fn interrupted_name_upgrade_keeps_old_formats_and_can_retry() -> Result<()> {
    let dir = tempfile::tempdir()?;
    Store::at(dir.path())?;
    let db = Connection::open(dir.path().join("state.db"))?;
    db.execute_batch(
        "PRAGMA user_version=3;
         DROP TABLE name_formats;
         CREATE TABLE name_formats(revision INTEGER PRIMARY KEY, project INTEGER, root TEXT,
         identity TEXT, action TEXT CHECK(action IN ('name-file','name-branch','name-identifier')),
         parent INTEGER, model TEXT, source TEXT, created INTEGER);
         CREATE INDEX formats_by_folder ON name_formats(project,root,identity,action,revision);
         INSERT INTO name_formats VALUES(1000000000001,1,'folder','id','name-file',0,'{}','Demo',27);
         CREATE TABLE name_formats_v3(unfinished TEXT);",
    )?;
    let version = || db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0));
    let rows = || {
        db.query_row(
            "SELECT count(*) FROM name_formats WHERE revision=1000000000001 AND project=1
         AND root='folder' AND identity='id' AND action='name-file' AND parent=0 AND model='{}'
         AND source='Demo' AND created=27",
            [],
            |r| r.get::<_, i64>(0),
        )
    };
    assert!(Store::at(dir.path()).is_err());
    assert_eq!((version()?, rows()?), (3, 1));
    db.execute_batch("DROP TABLE name_formats_v3; UPDATE name_formats SET revision=42;")?;
    // Fail during the copy, after the original table was renamed.
    assert!(Store::at(dir.path()).is_err());
    assert_eq!(version()?, 3);
    assert!(!db.table_exists(None, "name_formats_v3")?);
    db.execute_batch("UPDATE name_formats SET revision=1000000000001;")?;
    for _ in 0..2 {
        Store::at(dir.path())?;
        assert_eq!((version()?, rows()?), (4, 1));
    }
    db.execute_batch("INSERT INTO name_formats VALUES(1000000000002,1,'folder','id','name-release',0,'{}','Demo',28)")?;
    Ok(())
}

/// A service started against a newer workspace exits once with `EX_CONFIG`,
/// which its unit lists in `RestartPreventExitStatus`, and leaves the file
/// as it was. The compatible version then reads the same data.
#[test]
fn an_older_client_stops_once_and_leaves_the_newer_workspace_intact() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let project = store.snapshot()?.projects.first().context("project")?.id;
    drop(store);
    let path = dir.path().join("state.db");
    Connection::open(&path)?.execute_batch("PRAGMA user_version=5;")?;
    let before = fs::read(&path)?;
    for _ in 0..2 {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_omarchycode"))
            .args(["alerts", "watch"])
            .env("OMARCHYCODE_HOME", dir.path())
            .env_remove("HOME")
            .env_remove("TASTO_HOME")
            .env_remove("PBRAINCODE_HOME")
            .output()?;
        assert_eq!(
            out.status.code(),
            Some(i32::from(omarchycode::INCOMPATIBLE_EXIT))
        );
        assert!(String::from_utf8_lossy(&out.stderr).contains("compatible version"));
        assert_eq!(
            fs::read(&path)?,
            before,
            "the refused start changed the workspace"
        );
    }
    for unit in ["pbraincode-alerts", "maintenance/pbraincode-upstream"] {
        let text = fs::read_to_string(format!("omarchy/{unit}.service"))?;
        assert!(
            text.contains("RestartPreventExitStatus=78"),
            "{unit} would retry"
        );
    }
    Connection::open(&path)?.execute_batch("PRAGMA user_version=4;")?;
    let projects = Store::at(dir.path())?.snapshot()?.projects;
    assert!(projects.iter().any(|p| p.id == project));
    Ok(())
}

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

#[test]
fn configuration_migration_keeps_commands_inert_and_respects_local_changes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let db = fixture(root)?;
    db.execute("UPDATE orchestration_v2_projection_threads SET default_provider='codex', payload_json=?",
        [r#"{"modelSelection":{"instanceId":"codex","model":"gpt-example","options":[{"id":"reasoningEffort","value":"medium"}]}}"#])?;
    let file = root.join("source.sqlite");
    let store = Store::at(root.join("dest"))?;
    let settings = root.join("settings.json");
    fs::write(
        &settings,
        r#"{"defaultTheme":"dark","favorites":[{"provider":"claudeAgent","model":"opus"}],"providerInstances":{"opencode":{"config":{"commandPath":"/untrusted","customModels":[{"slug":"x/model"}]}}}}"#,
    )?;
    fs::write(
        root.join("client-settings.json"),
        r#"{"sendShortcut":"mod-enter","chatWidth":"full"}"#,
    )?;
    let original = store.configured()?;
    let before = store.interface()?;
    let imported = store.migrate_with_preferences(&file, true, true)?;
    assert_eq!((imported.configurations, imported.models), (2, 1));
    let prefs = store.t3_preferences()?.context("settings")?;
    assert_eq!(prefs.favorites, [("Claude".into(), "opus".into())]);
    assert_eq!(prefs.custom, [("OpenCode".into(), "x/model".into())]);
    assert_eq!(prefs.command_send, Some(true));
    assert_eq!(prefs.wide, Some(true));
    let after = store.interface()?;
    assert!(after.revision > before.revision);
    assert!(after.value.chat.command_send);
    assert!(
        after
            .value
            .models
            .favorites
            .contains(&("Claude".into(), "opus".into()))
    );
    assert!(
        after
            .value
            .models
            .custom
            .contains(&("OpenCode".into(), "x/model".into()))
    );
    assert_eq!(store.settings()?.theme, "dark");
    assert_eq!(original, store.configured()?);
    let thread = store.snapshot()?.threads.pop().context("missing thread")?;
    assert_eq!(thread.model.as_deref(), Some("gpt-example"));
    assert_eq!(thread.effort.as_deref(), Some("medium"));
    store.set_model(thread.id, None)?;
    let next = store.migrate_with_preferences(&file, true, true)?;
    assert_eq!((next.configurations, next.models, next.imported), (0, 0, 0));
    assert_eq!(store.interface()?, after);
    assert!(store.thread_by_id(thread.id)?.model.is_none());
    Ok(())
}

#[test]
fn invalid_settings_cannot_publish_partial_history() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let _db = fixture(root)?;
    let store = Store::at(root.join("dest"))?;
    let path = root.join("settings.json");
    fs::write(&path, "{broken")?;
    let db = root.join("source.sqlite");
    assert!(store.migrate_with_preferences(&db, true, true).is_err());
    assert!(store.snapshot()?.threads.is_empty());
    assert!(store.t3_preferences()?.is_none());
    assert_eq!(store.migrate_t3(&db, true)?.imported, 1);
    Ok(())
}

#[test]
fn alternate_providers_keep_their_models_without_invoking_the_cli() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let db = fixture(root)?;
    db.execute_batch(
        r#"
        UPDATE orchestration_v2_projection_threads SET default_provider='grok',
        payload_json='{"modelSelection":{"instanceId":"grok","model":"grok-4.7",
        "options":[{"id":"reasoningEffort","value":"low"}]}}';
        INSERT INTO orchestration_v2_projection_threads VALUES(
        't2','project','check','antigravity',2,NULL,
        '{"modelSelection":{"instanceId":"antigravity","model":"gemini-4-hydrogen",
        "options":[{"id":"thought_level","value":"medium"}]}}');
    "#,
    )?;
    let path = root.join("dest");
    let store = Store::at(&path)?;
    fs::write(
        path.join("providers.json"),
        r#"[{"name":"Grok","command":"grok","args":["--prompt-file","/dev/stdin"]},{"name":"Antigravity","command":"agy","args":["--disable-slash-commands"]}]"#,
    )?;
    fs::write(root.join("settings.json"), "{}")?;
    let result = store.migrate_with_preferences(&root.join("source.sqlite"), false, true)?;
    assert_eq!(result.models, 2);
    assert_eq!(store.thread_by_id(1)?.model.as_deref(), Some("grok-4.7"));
    assert_eq!(store.thread_by_id(1)?.effort.as_deref(), Some("low"));
    assert_eq!(store.thread_by_id(2)?.effort.as_deref(), Some("medium"));
    assert_eq!(
        store.thread_by_id(2)?.model.as_deref(),
        Some("gemini-4-hydrogen")
    );
    Ok(())
}

#[test]
fn plans_and_agent_links_are_history_only_and_page_in_both_directions() -> Result<()> {
    let root = tempfile::tempdir()?;
    let source = fixture(root.path())?;
    source.execute_batch(r#"
        INSERT INTO orchestration_v2_projection_threads VALUES('kid','project','child','Echo',2,NULL,'{}');
        INSERT INTO orchestration_v2_projection_threads VALUES('gone','project','removed','Echo',3,1,'{}');
        CREATE TABLE orchestration_v2_projection_plans AS SELECT 'thread' thread_id,'p' plan_id,
         'active' status,'{"steps":[{"text":"Read files","status":"pending"}]}' payload_json;
        CREATE TABLE orchestration_v2_projection_subagents AS SELECT 'thread' thread_id,hex(zeroblob(367)) subagent_id,
         'running' status,'Echo' provider,'{"title":"Inspect","prompt":"private"}' payload_json,'kid' child_thread_id;
        INSERT INTO orchestration_v2_projection_subagents VALUES('gone','skip','done','Echo','{}','kid');
    "#)?;
    let store = Store::at(root.path().join("app"))?;
    let path = root.path().join("source.sqlite");
    assert_eq!(store.migrate_t3(&path, false)?.work, 0);
    assert_eq!(store.migrate_t3(&path, true)?.work, 2);
    assert_eq!(store.migrate_t3(&path, true)?.work, 0);
    let first = store.past_work(1, None)?;
    let agent = first.first().context("missing agent")?;
    assert_eq!(agent.detail, "Inspect");
    assert_eq!(agent.related, Some(2));
    assert_eq!(first.last().context("plan")?.detail, "pending · Read files");
    let reverse = store.past_work(2, None)?;
    assert_eq!(reverse.len(), 1);
    assert_eq!(reverse.first().context("parent")?.related, Some(1));
    assert!(store.children(1, None)?.is_empty());
    assert!(store.messages(2)?.is_empty());
    assert!(store.thread_by_id(2)?.parent.is_none());
    source.execute_batch("UPDATE orchestration_v2_projection_subagents SET status='completed'")?;
    assert_eq!(store.migrate_t3(&path, true)?.work, 1);
    source.execute_batch("UPDATE orchestration_v2_projection_subagents SET status='running'")?;
    assert_eq!(store.migrate_t3(&path, true)?.work, 0);
    for n in 1..=25 {
        source.execute("INSERT INTO orchestration_v2_projection_plans SELECT thread_id,?,status,payload_json FROM orchestration_v2_projection_plans WHERE plan_id='p'",[n.to_string()])?;
    }
    assert_eq!(store.migrate_t3(&path, true)?.work, 25);
    let page = store.past_work(1, None)?;
    assert_eq!(page.len(), 25);
    let last = store.past_work(1, Some(page.last().context("cursor")?.id))?;
    assert_eq!(last.first().context("missing task")?.status, "completed");
    assert_eq!(last.len(), 2);
    Ok(())
}

type PlanTurns = (String, String, Option<i64>, Option<i64>);

/// A T3 source with three runs in the test thread, one elsewhere, a todo list and a proposed plan.
fn plan_source(root: &Path) -> Result<Connection> {
    let source = fixture(root)?;
    source.execute_batch(r#"
        CREATE TABLE orchestration_v2_projection_runs(run_id TEXT PRIMARY KEY,thread_id,ordinal,requested_at);
        INSERT INTO orchestration_v2_projection_runs VALUES
         ('r1','thread',1,'2026-12-01T08:00:00Z'),('r2','thread',2,'2026-12-02T08:00:00Z'),
         ('r3','thread',3,'2026-12-03T08:00:00Z'),('other','elsewhere',9,'2026-12-04T08:00:00Z');
        CREATE TABLE orchestration_v2_projection_plans(plan_id,thread_id,status,payload_json);
        INSERT INTO orchestration_v2_projection_plans VALUES
         ('todo','thread','active','{"kind":"todo_list","runId":"r1","steps":[{"text":"Read","status":"in_progress"}]}'),
         ('draft','thread','draft','{"kind":"proposed_plan","runId":"r2","markdown":"1. Fix the parser"}');
    "#)?;
    Ok(source)
}

fn plan_turns(store: &Store, text: &str) -> Result<PlanTurns> {
    let work = store.past_work(1, None)?;
    let plan = work
        .iter()
        .find(|w| w.detail.contains(text))
        .context("plan")?;
    Ok((
        plan.status.clone(),
        plan.detail.clone(),
        plan.created_turn,
        plan.reported_turn,
    ))
}

fn update_todo(source: &Connection, status: &str, steps: &str, reporter: &str) -> Result<()> {
    let payload = format!(r#"{{"kind":"todo_list","runId":"r1",{reporter}"steps":[{steps}]}}"#);
    source.execute(
        "UPDATE orchestration_v2_projection_plans SET status=?,payload_json=? WHERE plan_id='todo'",
        [status, payload.as_str()],
    )?;
    Ok(())
}

#[test]
fn a_later_turn_reports_a_plan_without_becoming_its_creator() -> Result<()> {
    let root = tempfile::tempdir()?;
    let source = plan_source(root.path())?;
    let path = root.path().join("source.sqlite");
    let store = Store::at(root.path().join("app"))?;
    assert_eq!(store.migrate_t3(&path, true)?.work, 2);
    assert_eq!(plan_turns(&store, "Fix the parser")?.2, Some(2));
    assert_eq!(plan_turns(&store, "Read")?.3, Some(1));
    let (read, write) = (
        r#"{"text":"Read","status":"completed"}"#,
        r#"{"text":"Write","status":"pending"}"#,
    );
    update_todo(&source, "active", &format!("{read},{write}"), "")?;
    let same_run = store.migrate_t3(&path, true)?.work;
    assert_eq!(same_run, 1, "the same run can update its own plan");
    let done = r#"{"text":"Write","status":"completed"}"#;
    let later_turn = r#""reportedByRunId":"r3","#;
    update_todo(&source, "completed", &format!("{read},{done}"), later_turn)?;
    assert_eq!(store.migrate_t3(&path, true)?.work, 1);
    let detail = "completed · Read\ncompleted · Write".to_owned();
    let later = ("completed".to_owned(), detail, Some(1), Some(3));
    assert_eq!(plan_turns(&store, "Write")?, later);
    drop(store);
    let reopened = Store::at(root.path().join("app"))?;
    assert_eq!(reopened.migrate_t3(&path, true)?.work, 0);
    assert_eq!(
        plan_turns(&reopened, "Write")?,
        later,
        "reopening keeps both turns"
    );
    update_todo(
        &source,
        "active",
        r#"{"text":"Read","status":"pending"}"#,
        "",
    )?;
    let stale = reopened.migrate_t3(&path, true)?.work;
    assert_eq!(stale, 0, "an older copy cannot undo a later turn");
    update_todo(&source, "active", "", r#""reportedByRunId":"other","#)?;
    reopened.migrate_t3(&path, true)?;
    assert_eq!(
        plan_turns(&reopened, "Write")?,
        later,
        "another thread's run is not a turn here"
    );
    Ok(())
}

#[test]
fn config_requires_a_private_workspace_before_importing_any_data() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let _db = fixture(root)?;
    fs::write(root.join("settings.json"), "{}")?;
    let store = Store::at(root.join("dest"))?;
    fs::set_permissions(store.directory(), fs::Permissions::from_mode(0o755))?;
    let source = root.join("source.sqlite");
    assert!(store.migrate_with_preferences(&source, true, true).is_err());
    assert!(store.t3_preferences()?.is_none());
    assert!(store.snapshot()?.threads.is_empty());
    fs::set_permissions(store.directory(), fs::Permissions::from_mode(0o700))?;
    assert_eq!(
        store
            .migrate_with_preferences(&source, true, true)?
            .imported,
        1
    );
    Ok(())
}

#[test]
fn work_rejects_stale_agent_updates_and_accepts_a_newer_retry() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let db = fixture(temp.path())?;
    db.execute_batch("CREATE TABLE orchestration_v2_projection_subagents(thread_id,subagent_id,status,provider,payload_json,child_thread_id)")?;
    let store = Store::at(temp.path().join("dest"))?;
    let source = temp.path().join("source.sqlite");
    for (time, status, changed) in [
        ("2026-12-02T08:00:00Z", "completed", 1),
        ("2026-12-01T08:00:00Z", "running", 0),
        ("2026-12-03T08:00:00Z", "running", 1),
    ] {
        db.execute("DELETE FROM orchestration_v2_projection_subagents", [])?;
        db.execute("INSERT INTO orchestration_v2_projection_subagents VALUES('thread','first',?,'Echo',json_object('updatedAt',?),NULL)",[status,time])?;
        assert_eq!(store.migrate_t3(&source, true)?.work, changed);
        let expected = if changed == 0 { "completed" } else { status };
        assert_eq!(
            store.past_work(1, None)?.first().context("record")?.status,
            expected
        );
    }
    Ok(())
}

#[test]
fn imported_codex_instance_uses_the_linked_account_directory() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let db = fixture(root)?;
    db.execute_batch(
        r#"UPDATE orchestration_v2_projection_threads SET default_provider='codex_team',
        payload_json='{"modelSelection":{"instanceId":"codex_team","model":"gpt-example"}}';"#,
    )?;
    let store = Store::at(root.join("dest"))?;
    let second = store.create_account("codex", "Work")?;
    let settings = serde_json::json!({"providerInstances":{"codex_team":{
    "driver":"codex","enabled":true,"displayName":"Other","config":{
        "homePath":root,"shadowHomePath":second.home,"binaryPath":"untrusted","customModels":["gpt-example"]
    }}}});
    fs::write(root.join("settings.json"), serde_json::to_vec(&settings)?)?;
    let result = store.migrate_with_preferences(&root.join("source.sqlite"), false, true)?;
    assert_eq!(result.models, 1);
    let t = store.thread_by_id(1)?;
    assert_eq!(t.provider, "Work");
    assert_eq!(t.model.as_deref(), Some("gpt-example"));
    assert_eq!(
        store.t3_preferences()?.context("settings")?.custom,
        vec![("Work".into(), "gpt-example".into())]
    );
    Ok(())
}

#[test]
fn an_open_editor_refuses_a_changed_workspace_before_mutating_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let settings = store.interface()?;
    let mut changed = settings.value.clone();
    changed.compact = !changed.compact;
    let db = Connection::open(dir.path().join("state.db"))?;
    let projects = store.snapshot()?.projects.len();
    let roots = [dir.path().to_string_lossy().to_string()];
    for (upgrade, restore) in [
        ("CREATE TABLE newer(id INTEGER)", "DROP TABLE newer"),
        ("PRAGMA user_version=5", "PRAGMA user_version=4"),
        (
            "DROP INDEX transcript",
            "CREATE INDEX transcript ON messages(thread,id)",
        ),
    ] {
        db.execute_batch(upgrade)?;
        assert!(matches!(
            store.project("new project", &roots),
            Err(omarchycode::Error::Incompatible)
        ));
        assert!(matches!(
            store.save_interface(settings.revision, &changed),
            Err(omarchycode::Error::Incompatible)
        ));
        db.execute_batch(restore)?;
        assert_eq!(store.snapshot()?.projects.len(), projects);
        assert_eq!(store.interface()?, settings);
    }
    store.save_interface(settings.revision, &changed)?;
    assert_eq!(store.interface()?.value, changed);
    Ok(())
}

#[test]
fn first_use_of_an_older_project_records_identity_only_in_a_compatible_workspace() -> Result<()> {
    let home = tempfile::tempdir()?;
    let root = tempfile::tempdir()?;
    let store = Store::at(home.path())?;
    let path = root.path().canonicalize()?.to_string_lossy().into_owned();
    let project = store.project("older", std::slice::from_ref(&path))?;
    let db = Connection::open(home.path().join("state.db"))?;
    db.execute("DELETE FROM folder_identities WHERE project=?", [project])?;
    let count = || {
        db.query_row(
            "SELECT count(*) FROM folder_identities WHERE project=?",
            [project],
            |r| r.get::<_, i64>(0),
        )
    };
    db.execute_batch("CREATE TABLE future(id INTEGER)")?;
    assert!(matches!(
        store.verify_directory(project, &path),
        Err(omarchycode::Error::Incompatible)
    ));
    assert_eq!(count()?, 0);
    db.execute_batch("DROP TABLE future")?;
    store.verify_directory(project, &path)?;
    store.verify_directory(project, &path)?;
    assert_eq!(count()?, 1);
    Ok(())
}
