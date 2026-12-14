//! T3 sessions, outstanding work, schedules and unsupported state import as
//! inert records. The fixture mirrors the columns of a current T3 database.
use anyhow::{Context, Result, ensure};
use omarchycode::{PastWork, Store};
use rusqlite::Connection;
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command},
    time::Duration,
};

const SCHEMA: &str = "
CREATE TABLE projection_projects(project_id TEXT PRIMARY KEY,title TEXT NOT NULL,
 workspace_root TEXT NOT NULL,scripts_json TEXT NOT NULL,created_at TEXT NOT NULL,
 updated_at TEXT NOT NULL,deleted_at TEXT,default_model_selection_json TEXT,pinned_at TEXT,
 archived_at TEXT);
CREATE TABLE orchestration_v2_projection_threads(thread_id TEXT PRIMARY KEY,project_id TEXT NOT NULL,
 title TEXT NOT NULL,default_provider TEXT NOT NULL,runtime_mode TEXT NOT NULL,
 interaction_mode TEXT NOT NULL,active_provider_thread_id TEXT,created_at TEXT NOT NULL,
 updated_at TEXT NOT NULL,archived_at TEXT,deleted_at TEXT,payload_json TEXT NOT NULL,
 provider_instance_id TEXT);
CREATE TABLE orchestration_v2_projection_messages(message_id TEXT PRIMARY KEY,thread_id TEXT NOT NULL,
 run_id TEXT,node_id TEXT,role TEXT NOT NULL,streaming INTEGER NOT NULL,created_at TEXT NOT NULL,
 updated_at TEXT NOT NULL,payload_json TEXT NOT NULL);
CREATE TABLE orchestration_v2_projection_runs(run_id TEXT PRIMARY KEY,thread_id TEXT NOT NULL,
 ordinal INTEGER NOT NULL,provider TEXT NOT NULL,provider_thread_id TEXT,status TEXT NOT NULL,
 requested_at TEXT NOT NULL,completed_at TEXT,payload_json TEXT NOT NULL,provider_instance_id TEXT);
CREATE TABLE orchestration_v2_projection_runtime_requests(runtime_request_id TEXT PRIMARY KEY,
 thread_id TEXT NOT NULL,node_id TEXT NOT NULL,provider_turn_id TEXT,kind TEXT NOT NULL,
 status TEXT NOT NULL,created_at TEXT NOT NULL,resolved_at TEXT,payload_json TEXT NOT NULL);
CREATE TABLE orchestration_v2_effect_outbox(effect_id TEXT PRIMARY KEY,command_id TEXT NOT NULL,
 thread_id TEXT NOT NULL,effect_type TEXT NOT NULL,payload_json TEXT NOT NULL,status TEXT NOT NULL,
 attempt_count INTEGER NOT NULL DEFAULT 0,available_at TEXT NOT NULL,lease_owner TEXT,
 lease_expires_at TEXT,created_at TEXT NOT NULL,updated_at TEXT NOT NULL,completed_at TEXT,
 last_error TEXT);
CREATE TABLE orchestration_v2_projection_provider_threads(provider_thread_id TEXT PRIMARY KEY,
 thread_id TEXT,owner_node_id TEXT,provider TEXT NOT NULL,provider_session_id TEXT,
 status TEXT NOT NULL,first_run_ordinal INTEGER,last_run_ordinal INTEGER,updated_at TEXT NOT NULL,
 payload_json TEXT NOT NULL,driver TEXT,provider_instance_id TEXT);
CREATE TABLE scheduled_tasks(task_id TEXT PRIMARY KEY,title TEXT NOT NULL,prompt TEXT NOT NULL,
 enabled INTEGER NOT NULL,schedule_json TEXT NOT NULL,project_id TEXT NOT NULL,thread_id TEXT,
 workspace_strategy_json TEXT NOT NULL,model_selection_json TEXT NOT NULL,runtime_mode TEXT NOT NULL,
 interaction_mode TEXT NOT NULL,created_by TEXT NOT NULL,creation_source TEXT NOT NULL,
 created_at TEXT NOT NULL,updated_at TEXT NOT NULL,next_run_at TEXT,last_run_at TEXT,
 last_run_status TEXT NOT NULL,run_count INTEGER NOT NULL,webhook_token TEXT,webhook_secret TEXT,
 last_run_webhook_delivery_id TEXT,thread_mode TEXT NOT NULL DEFAULT 'new_thread');
";

const T: &str = "2026-12-01T00:00:00.000Z";
/// Kill the writer once this much of its transaction has spilled to the WAL.
const WAL_MARK: u64 = 4_194_304;
const SECRETS: [&str; 3] = ["HOOK-TOKEN-1", "HOOK-SECRET-1", "SHARE-SECRET-1"];

fn thread_payload() -> String {
    json!({
        "pinnedAt": T, "branch": "feature/x", "guestShare": {"token": "SHARE-SECRET-1"},
        "limitRecovery": {"requestId": "lr1", "runId": "r9",
            "resetAt": "2099-01-01T00:00:00.000Z", "autoResume": true}
    })
    .to_string()
}

fn provider_payload(native: Option<&str>, driver: &str) -> String {
    json!({"nativeThreadRef": native.map(|id| json!({"driver": driver, "nativeId": id})),
           "pendingBackgroundTasks": []})
    .to_string()
}

fn rows(db: &Connection, root: &Path) -> Result<()> {
    let root = root.to_str().context("root")?;
    let other = format!("{root}/other");
    db.execute("INSERT INTO projection_projects VALUES('p1','demo',?1,'[{\"command\":\"make dev\"}]',?2,?2,NULL,NULL,?2,NULL),
        ('p2','other',?3,'[]',?2,?2,NULL,NULL,NULL,NULL)", rusqlite::params![root, T, other])?;
    db.execute(
        "INSERT INTO orchestration_v2_projection_threads VALUES
        ('t1','p1','work','codex','full-access','default','pt1',?1,?1,NULL,NULL,?2,'codex'),
        ('t2','p1','gone','codex','full-access','default',NULL,?1,?1,NULL,?1,'{}','codex')",
        rusqlite::params![T, thread_payload()],
    )?;
    for (id, thread, role, text) in [
        ("m1", "t1", "user", "first question"),
        ("a1", "t1", "assistant", "answer"),
        ("m2", "t1", "user", "queued follow up"),
        ("g1", "t2", "user", "deleted conversation"),
    ] {
        db.execute("INSERT INTO orchestration_v2_projection_messages VALUES(?1,?2,NULL,NULL,?3,0,?4,?4,?5)",
            rusqlite::params![id, thread, role, T, json!({"text": text}).to_string()])?;
    }
    db.execute_batch(&format!("
        INSERT INTO orchestration_v2_projection_runs VALUES
         ('r1','t1',1,'codex','pt1','completed','{T}','{T}','{{}}','codex'),
         ('r2','t1',2,'codex','pt1','queued','{T}',NULL,'{{\"userMessageId\":\"m2\",\"queuePosition\":1}}','codex'),
         ('r3','t2',1,'codex',NULL,'running','{T}',NULL,'{{}}','codex');
        INSERT INTO orchestration_v2_projection_runtime_requests VALUES
         ('q1','t1','n1','turn1','command','pending','{T}',NULL,'{{}}'),
         ('q2','t1','n1','turn1','command','resolved','{T}','{T}','{{}}');
        INSERT INTO orchestration_v2_effect_outbox VALUES
         ('e1','c1','t1','provider-turn.start','{{\"runId\":\"r2\"}}','running',1,'{T}','x','{T}','{T}','{T}',NULL,NULL),
         ('e2','c2','t1','checkpoint.capture','{{}}','succeeded',1,'{T}',NULL,NULL,'{T}','{T}','{T}',NULL);
        INSERT INTO scheduled_tasks VALUES
         ('s1','Nightly','check the build',1,'{{\"type\":\"interval\",\"everyMs\":3600000}}','p1','t1','{{\"type\":\"root\"}}',
          '{{\"model\":\"gpt-example\"}}','full-access','default','user','mcp','{T}','{T}','{T}',NULL,'succeeded',3,
          'HOOK-TOKEN-1','HOOK-SECRET-1',NULL,'continue'),
         ('s2','Once','say hello',0,'{{\"type\":\"once\",\"runAt\":\"{T}\"}}','p1',NULL,'{{\"type\":\"root\"}}',
          '{{}}','full-access','default','user','mcp','{T}','{T}',NULL,NULL,'never',0,NULL,NULL,NULL,'new_thread');
    "))?;
    sessions(db)
}

fn sessions(db: &Connection) -> Result<()> {
    let main = json!({"nativeThreadRef": {"driver": "codex", "nativeId": "0199-abc"},
        "goal": {"objective": "ship it", "status": "active"},
        "pendingBackgroundTasks": [{"taskId": "bg1", "kind": "shell", "description": "npm run watch"}]});
    for (id, provider, status, payload) in [
        ("pt1", "codex", "idle", main.to_string()),
        (
            "pt2",
            "claudeAgent",
            "active",
            provider_payload(Some("sess-2"), "claudeAgent"),
        ),
        (
            "pt3",
            "opencode",
            "not_loaded",
            provider_payload(None, "opencode"),
        ),
        (
            "pt4",
            "grok",
            "idle",
            provider_payload(Some("x; rm -rf ~"), "grok"),
        ),
    ] {
        db.execute(
            "INSERT INTO orchestration_v2_projection_provider_threads
            VALUES(?1,'t1',NULL,?2,NULL,?3,1,1,?4,?5,?2,?2)",
            rusqlite::params![id, provider, status, T, payload],
        )?;
    }
    Ok(())
}

fn fixture() -> Result<(tempfile::TempDir, PathBuf, Connection)> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let source = root.join("statev2.sqlite");
    let db = Connection::open(&source)?;
    db.execute_batch(SCHEMA)?;
    rows(&db, &root)?;
    Ok((dir, source, db))
}

fn work(store: &Store, thread: i64) -> Result<Vec<PastWork>> {
    let mut all = store.past_work(thread, None)?;
    all.sort_by(|a, b| (&a.kind, &a.detail).cmp(&(&b.kind, &b.detail)));
    Ok(all)
}

fn status_of(all: &[PastWork], kind: &str) -> Vec<String> {
    all.iter()
        .filter(|w| w.kind == kind)
        .map(|w| w.status.clone())
        .collect()
}

/// Bytes of every file in the workspace, including the WAL.
fn contains_secret(dir: &Path) -> Result<bool> {
    for entry in fs::read_dir(dir)?.take(4096) {
        let path = entry?.path();
        if path.is_file() {
            let data = fs::read(&path)?;
            for secret in SECRETS {
                if data.windows(secret.len()).any(|w| w == secret.as_bytes()) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

#[test]
fn outstanding_work_imports_paused_and_nothing_runs() -> Result<()> {
    let (dir, source, _db) = fixture()?;
    let app = dir.path().join("app");
    let marker = dir.path().join("launched");
    let store = Store::at(&app)?;
    let launcher = json!([{"name": "Codex", "command": "touch", "args": [marker]}]);
    fs::write(app.join("providers.json"), launcher.to_string())?;
    let first = store.migrate_t3(&source, false)?;
    assert_eq!(
        (first.imported, first.outstanding, first.sessions),
        (3, 6, 4)
    );
    let store = Store::at(&app)?;
    let thread = store.snapshot()?.threads.first().context("thread")?.clone();
    assert_eq!(
        (thread.status.as_str(), thread.provider.as_str()),
        ("idle", "Codex")
    );
    let bodies: Vec<String> = store
        .messages(thread.id)?
        .into_iter()
        .map(|m| m.body)
        .collect();
    assert_eq!(bodies, ["first question", "answer", "queued follow up"]);
    let all = work(&store, thread.id)?;
    for kind in ["run", "request", "effect", "goal", "background", "resume"] {
        assert_eq!(status_of(&all, kind), ["paused"], "{kind}");
    }
    let run = all.iter().find(|w| w.kind == "run").context("run")?;
    assert!(run.detail.contains("not send it again") && run.detail.contains("queued follow up"));
    assert_eq!(
        status_of(&all, "session"),
        ["resumable", "resumable", "unavailable", "unavailable"]
    );
    let details: Vec<&str> = all
        .iter()
        .filter(|w| w.kind == "session")
        .map(|w| w.detail.as_str())
        .collect();
    assert!(
        details
            .iter()
            .any(|d| d.contains("claude --resume sess-2") && d.contains("still had it open"))
    );
    assert!(details.iter().any(|d| d.contains("codex resume 0199-abc")));
    assert!(!details.iter().any(|d| d.contains("rm -rf")));
    let again = store.migrate_t3(&source, true)?;
    assert_eq!(
        (
            again.imported,
            again.outstanding,
            again.sessions,
            again.schedules
        ),
        (0, 0, 0, 0)
    );
    assert!(!marker.exists(), "an import or reopen started a provider");
    Ok(())
}

#[test]
fn a_later_import_closes_work_that_t3_finished() -> Result<()> {
    let (dir, source, db) = fixture()?;
    let store = Store::at(dir.path().join("app"))?;
    store.migrate_t3(&source, false)?;
    db.execute_batch(&format!("
        UPDATE orchestration_v2_projection_runs SET status='completed' WHERE run_id='r2';
        UPDATE orchestration_v2_projection_runtime_requests SET status='resolved' WHERE runtime_request_id='q1';
        UPDATE orchestration_v2_effect_outbox SET status='succeeded' WHERE effect_id='e1';
        UPDATE orchestration_v2_projection_provider_threads SET updated_at='2026-12-02',
         payload_json=json_set(json_set(payload_json,'$.goal.status','complete'),'$.pendingBackgroundTasks',json('[]'))
         WHERE provider_thread_id='pt1';
        UPDATE orchestration_v2_projection_threads SET payload_json=json_set(payload_json,
         '$.limitRecovery.autoResume',json('false')) WHERE thread_id='t1';
        INSERT INTO orchestration_v2_projection_runs VALUES
         ('r4','t1',3,'codex','pt1','waiting','{T}',NULL,'{{}}','codex');
    "))?;
    let next = store.migrate_t3(&source, false)?;
    assert_eq!(next.outstanding, 7);
    let thread = store.snapshot()?.threads.first().context("thread")?.id;
    let all = work(&store, thread)?;
    let expect = [
        ("run", vec!["completed", "paused"]),
        ("request", vec!["resolved"]),
        ("effect", vec!["succeeded"]),
        ("goal", vec!["complete"]),
        ("background", vec!["closed"]),
        ("resume", vec!["closed"]),
    ];
    for (kind, mut statuses) in expect {
        let mut found = status_of(&all, kind);
        found.sort();
        statuses.sort_unstable();
        assert_eq!(found, statuses, "{kind}");
    }
    assert_eq!(store.migrate_t3(&source, false)?.outstanding, 0);
    db.execute(
        "UPDATE orchestration_v2_projection_runs SET status='queued' WHERE run_id='r2'",
        [],
    )?;
    assert_eq!(store.migrate_t3(&source, false)?.outstanding, 1);
    Ok(())
}

#[test]
fn a_session_that_moved_rolls_back_the_whole_import() -> Result<()> {
    let (dir, source, db) = fixture()?;
    let store = Store::at(dir.path().join("app"))?;
    store.migrate_t3(&source, false)?;
    let thread = store.snapshot()?.threads.first().context("thread")?.id;
    let before = work(&store, thread)?.len();
    db.execute_batch(&format!("
        INSERT INTO orchestration_v2_projection_threads SELECT 't3','p1','fork',default_provider,
         runtime_mode,interaction_mode,NULL,created_at,updated_at,NULL,NULL,'{{}}',provider_instance_id
         FROM orchestration_v2_projection_threads WHERE thread_id='t1';
        UPDATE orchestration_v2_projection_provider_threads SET thread_id='t3' WHERE provider_thread_id='pt2';
        INSERT INTO orchestration_v2_projection_messages VALUES('m3','t1',NULL,NULL,'user',0,'{T}','{T}','{{\"text\":\"later\"}}');
    "))?;
    let error = store
        .migrate_t3(&source, false)
        .err()
        .context("conflict accepted")?;
    assert!(error.to_string().contains("moved to another conversation"));
    assert_eq!(store.messages(thread)?.len(), 3);
    assert_eq!(store.snapshot()?.threads.len(), 1);
    assert_eq!(work(&store, thread)?.len(), before);
    db.execute("UPDATE orchestration_v2_projection_provider_threads SET thread_id='t1' WHERE provider_thread_id='pt2'", [])?;
    let retry = store.migrate_t3(&source, false)?;
    assert_eq!((retry.imported, retry.sessions), (1, 0));
    Ok(())
}

#[test]
fn schedules_stay_paused_and_webhook_secrets_stay_in_t3() -> Result<()> {
    let (dir, source, db) = fixture()?;
    let store = Store::at(dir.path().join("app"))?;
    assert_eq!(store.migrate_t3(&source, false)?.schedules, 2);
    let thread = store.snapshot()?.threads.first().context("thread")?.id;
    let list = store.t3_schedules(None)?;
    let nightly = list
        .iter()
        .find(|s| s.title == "Nightly")
        .context("nightly")?;
    assert!(nightly.enabled_in_t3 && nightly.webhook);
    assert_eq!(
        (nightly.thread, nightly.runs, nightly.mode.as_str()),
        (Some(thread), 3, "continue")
    );
    assert_eq!(
        nightly.schedule,
        json!({"type": "interval", "everyMs": 3_600_000})
    );
    let once = list.iter().find(|s| s.title == "Once").context("once")?;
    assert!(!once.enabled_in_t3 && !once.webhook && once.thread.is_none());
    assert!(
        !contains_secret(store.directory())?,
        "a credential was imported"
    );
    assert_eq!(store.migrate_t3(&source, false)?.schedules, 0);
    db.execute_batch("UPDATE scheduled_tasks SET schedule_json='{bad',updated_at='2026-12-03' WHERE task_id='s1';
        INSERT INTO orchestration_v2_projection_messages VALUES('m4','t1',NULL,NULL,'user',0,'2026-12-03','2026-12-03','{\"text\":\"new\"}');")?;
    assert!(store.migrate_t3(&source, false).is_err());
    assert_eq!(store.messages(thread)?.len(), 3);
    db.execute("UPDATE scheduled_tasks SET schedule_json='{\"type\":\"interval\",\"everyMs\":60000}',title='Hourly' WHERE task_id='s1'", [])?;
    let fixed = store.migrate_t3(&source, false)?;
    assert_eq!((fixed.imported, fixed.schedules), (1, 1));
    assert!(
        store
            .t3_schedules(None)?
            .iter()
            .any(|s| s.title == "Hourly")
    );
    db.execute(
        "UPDATE scheduled_tasks SET project_id='p2',updated_at='2026-12-04' WHERE task_id='s2'",
        [],
    )?;
    assert!(store.migrate_t3(&source, false).is_err());
    assert_eq!(store.t3_schedules(None)?.len(), 2);
    assert_eq!(store.snapshot()?.threads.len(), 1);
    Ok(())
}

fn settings(root: &Path, extra: &str) -> Result<()> {
    let mut settings = json!({"defaultTheme": "dark", "experimentalFlag": true,
        "providerInstances": {"codex": {"driver": "codex", "config": {"binaryPath": "/untrusted"}}}});
    settings
        .as_object_mut()
        .context("settings")?
        .insert(extra.into(), json!(1));
    fs::write(root.join("settings.json"), settings.to_string())?;
    fs::write(
        root.join("client-settings.json"),
        r#"{"sendShortcut":"enter","timestampFormat":"24h"}"#,
    )?;
    fs::write(
        root.join("desktop-settings.json"),
        r#"{"updateChannel":"beta"}"#,
    )?;
    fs::write(
        root.join("keybindings.json"),
        r#"[{"key":"mod+k","command":"open"}]"#,
    )?;
    Ok(())
}

#[test]
fn unsupported_state_is_kept_as_data_and_counted() -> Result<()> {
    let (dir, source, _db) = fixture()?;
    let root = source.parent().context("root")?;
    settings(root, "density")?;
    let store = Store::at(dir.path().join("app"))?;
    let first = store.migrate_with_preferences(&source, false, true)?;
    assert_eq!((first.configurations, first.stale_settings), (4, 0));
    let listed: Vec<(String, String)> = store
        .t3_unsupported()?
        .into_iter()
        .map(|u| (u.scope, u.key))
        .collect();
    for (scope, key) in [
        ("settings.json", "experimentalFlag"),
        ("settings.json", "providerInstances"),
        ("client-settings.json", "timestampFormat"),
        ("desktop-settings.json", "updateChannel"),
        ("keybindings.json", "entries"),
        ("thread", "pinnedAt"),
        ("thread", "branch"),
        ("thread", "guestShare"),
        ("thread", "runtime_mode"),
        ("project", "scripts_json"),
        ("project", "pinned_at"),
    ] {
        assert!(
            listed.contains(&(scope.into(), key.into())),
            "{scope} {key}"
        );
    }
    assert!(!listed.contains(&("settings.json".into(), "defaultTheme".into())));
    assert_eq!(first.unsupported, listed.len());
    let thread = store.snapshot()?.threads.first().context("thread")?.id;
    let state = store.t3_state("thread", thread)?.context("thread state")?;
    let text = |key: &str| state.get(key).and_then(serde_json::Value::as_str);
    assert_eq!(
        (text("branch"), text("pinnedAt")),
        (Some("feature/x"), Some(T))
    );
    assert!(state.get("guestShare").is_none());
    let project = store.snapshot()?.threads.first().context("thread")?.project;
    let saved = store
        .t3_state("project", project)?
        .context("project state")?;
    let scripts = saved
        .get("scripts_json")
        .and_then(serde_json::Value::as_str);
    assert!(scripts.is_some_and(|s| s.contains("make dev")));
    assert!(!contains_secret(store.directory())?);
    let preferences = store.t3_preferences()?;
    settings(root, "spacing")?;
    let next = store.migrate_with_preferences(&source, false, true)?;
    assert_eq!((next.configurations, next.stale_settings), (0, 1));
    assert_eq!(json!(store.t3_preferences()?), json!(preferences));
    let keys: Vec<String> = store.t3_unsupported()?.into_iter().map(|u| u.key).collect();
    assert!(keys.contains(&"spacing".into()) && !keys.contains(&"density".into()));
    Ok(())
}

fn cli(app: &Path, source: &Path) -> Result<Child> {
    Ok(Command::new(env!("CARGO_BIN_EXE_omarchycode"))
        .arg("import-t3")
        .arg(source)
        .env("OMARCHYCODE_HOME", app)
        .env("HOME", app)
        .env_remove("TASTO_HOME")
        .env_remove("PBRAINCODE_HOME")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?)
}

fn counts(app: &Path) -> Result<(i64, i64, i64)> {
    let db = Connection::open(app.join("state.db"))?;
    let ok: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    ensure!(ok == "ok", "integrity check failed");
    Ok(db.query_row(
        "SELECT (SELECT count(*) FROM threads WHERE source IS NOT NULL),
         (SELECT count(*) FROM messages),(SELECT count(*) FROM t3_work)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?)
}

/// The child holds the workspace write lock once `BEGIN IMMEDIATE` fails here.
fn holds_write_lock(app: &Path) -> Result<bool> {
    let db = Connection::open(app.join("state.db"))?;
    db.busy_timeout(Duration::ZERO)?;
    match db.execute_batch("BEGIN IMMEDIATE; ROLLBACK;") {
        Ok(()) => Ok(false),
        Err(rusqlite::Error::SqliteFailure(e, _))
            if e.code == rusqlite::ErrorCode::DatabaseBusy =>
        {
            Ok(true)
        }
        Err(e) => Err(e.into()),
    }
}

#[test]
fn an_import_killed_inside_its_transaction_writes_nothing_and_resumes() -> Result<()> {
    let (dir, source, db) = fixture()?;
    let app = dir.path().join("app");
    drop(Store::at(&app)?);
    // Holding the source keeps the import waiting inside its write transaction.
    db.execute_batch("BEGIN EXCLUSIVE")?;
    let mut child = cli(&app, &source)?;
    let mut inside = false;
    for _ in 0..400 {
        if child.try_wait()?.is_some() {
            break;
        }
        if holds_write_lock(&app)? {
            inside = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.kill()?;
    child.wait()?;
    db.execute_batch("ROLLBACK")?;
    assert!(inside, "the import never reached its write transaction");
    assert_eq!(counts(&app)?, (0, 0, 0));
    assert!(!holds_write_lock(&app)?);
    let status = cli(&app, &source)?.wait()?;
    assert!(status.success());
    let full = counts(&app)?;
    assert_eq!((full.0, full.1), (1, 3));
    assert_eq!(Store::at(&app)?.migrate_t3(&source, false)?.imported, 0);
    assert_eq!(counts(&app)?, full);
    Ok(())
}

#[test]
fn an_import_killed_while_writing_is_all_or_nothing() -> Result<()> {
    let (dir, source, db) = fixture()?;
    db.execute_batch(&format!("
        WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<300)
        INSERT INTO orchestration_v2_projection_threads SELECT 'b'||i,'p1','bulk','codex','full-access',
         'default',NULL,'{T}','{T}',NULL,NULL,'{{}}','codex' FROM n;
        WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<3000)
        INSERT INTO orchestration_v2_projection_messages SELECT 'bm'||i,'b'||(i%300+1),NULL,NULL,
         'assistant',0,'{T}','{T}',json_object('text',hex(randomblob(4096))) FROM n;
    "))?;
    let app = dir.path().join("app");
    drop(Store::at(&app)?);
    let wal = app.join("state.db-wal");
    let mut child = cli(&app, &source)?;
    for _ in 0..2000 {
        let size = fs::metadata(&wal).map_or(0, |m| m.len());
        if child.try_wait()?.is_some() || size > WAL_MARK {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    // A child that already finished cannot be killed. Either outcome is checked below.
    let _ = child.kill();
    child.wait()?;
    let after = counts(&app)?;
    assert!(
        after == (0, 0, 0) || (after.0, after.1) == (301, 3003),
        "partial import {after:?}"
    );
    let resumed = Store::at(&app)?.migrate_t3(&source, false)?;
    let expected = if after.0 == 0 { 3003 } else { 0 };
    assert_eq!(resumed.imported, expected);
    assert_eq!((counts(&app)?.0, counts(&app)?.1), (301, 3003));
    Ok(())
}
