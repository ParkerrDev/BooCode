use super::{After, Choice, Step, Tool, t3};
use crate::Store;
use anyhow::{Context, Result};
use rusqlite::Connection;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn everything() -> Choice {
    Choice {
        threads: true,
        ..Choice::default()
    }
}

fn moved() -> Choice {
    Choice {
        after: After::Move,
        ..everything()
    }
}

/// A home folder with a T3 Code in it: one thread of the person's with a
/// folded turn and one taken back, in a checkout, and one an agent started.
pub(super) fn home() -> Result<(tempfile::TempDir, PathBuf)> {
    let dir = tempfile::tempdir()?;
    let home = dir.path().canonicalize()?;
    let data = home.join(".t3/userdata");
    fs::create_dir_all(data.join("attachments"))?;
    fs::create_dir_all(data.join("secrets"))?;
    for folder in ["site", "site-checkout", ".codex"] {
        fs::create_dir_all(home.join(folder))?;
    }
    fs::write(data.join("attachments/shot.txt"), "hello")?;
    fs::write(data.join("secrets/key"), "kept")?;
    fs::write(data.join("statev2.sqlite.bak-old"), "older copy")?;
    fs::write(
        data.join("settings.json"),
        r#"{"providerInstances":{
          "codex":{"driver":"codex","enabled":true,"config":{"homePath":"~/.codex"}},
          "gone":{"driver":"codex","enabled":true,"config":{"homePath":"~/missing"}},
          "claudeAgent":{"driver":"claudeAgent","enabled":true}},
          "mcpServers":{
          "notes":{"enabled":true,"transport":{"type":"stdio","command":"notes","args":["--all"],
            "env":[{"name":"PLACE","value":"here"},{"name":"NOTES_KEY","value":"","sensitive":true,"valueRedacted":true}]}},
          "maps":{"enabled":true,"transport":{"type":"http","url":"https://maps.example/mcp"}},
          "locked":{"enabled":true,"transport":{"type":"http","url":"https://locked.example/mcp","headers":[{"name":"X"}]}},
          "off":{"enabled":false,"transport":{"type":"stdio","command":"off"}}}}"#,
    )?;
    let db = Connection::open(data.join("statev2.sqlite"))?;
    db.pragma_update(None, "journal_mode", "wal")?;
    db.execute_batch(SCHEMA)?;
    db.execute(
        "INSERT INTO projection_projects VALUES('p','Site',?,NULL)",
        [text(&home.join("site"))?],
    )?;
    for (id, title, extra) in [
        ("mine", "Fix the header", r#""worktreePath":"#),
        ("kid", "Read the docs", ""),
    ] {
        let payload = if id == "mine" {
            format!("{{{extra}{:?}}}", text(&home.join("site-checkout"))?)
        } else {
            r#"{"lineage":{"relationshipToParent":"subagent"}}"#.to_owned()
        };
        db.execute(
            "INSERT INTO orchestration_v2_projection_threads
             VALUES(?,'p',?,'codex',1,NULL,?,'2026-12-01T09:00:10Z')",
            [id, title, &payload],
        )?;
    }
    db.execute_batch(TURNS)?;
    Ok((dir, home))
}

fn text(path: &Path) -> Result<&str> {
    path.to_str().context("path")
}

const SCHEMA: &str = "
 CREATE TABLE projection_projects(project_id,title,workspace_root,deleted_at);
 CREATE TABLE orchestration_v2_projection_threads(thread_id,project_id,title,default_provider,created_at,deleted_at,payload_json,updated_at);
 CREATE TABLE orchestration_v2_projection_messages(message_id,thread_id,run_id,role,payload_json,streaming,created_at);
 CREATE TABLE orchestration_v2_projection_runs(run_id,thread_id,ordinal,status,requested_at,completed_at);
 CREATE TABLE orchestration_v2_projection_turn_items(turn_item_id,thread_id,run_id,ordinal,type,status,payload_json,updated_at);";

const TURNS: &str = r#"
 INSERT INTO orchestration_v2_projection_runs VALUES
  ('r1','mine',1,'completed','2026-12-01T08:00:00Z','2026-12-01T08:01:30Z'),
  ('r2','mine',2,'rolled_back','2026-12-01T09:00:00Z','2026-12-01T09:00:10Z');
 INSERT INTO orchestration_v2_projection_messages VALUES
  ('u1','mine','r1','user','{"text":"Fix it","attachments":[{"id":"shot","name":"shot.txt","mimeType":"text/plain","sizeBytes":5}]}',0,'2026-12-01T08:00:00Z'),
  ('a1','mine','r1','assistant','{"text":"Looking at the styles"}',0,'2026-12-01T08:00:20Z'),
  ('a2','mine','r1','assistant','{"text":"Fixed the header"}',0,'2026-12-01T08:01:30Z'),
  ('u2','mine','r2','user','{"text":"Never mind"}',0,'2026-12-01T09:00:00Z'),
  ('k1','kid',NULL,'user','{"text":"Agent talk"}',0,'2026-12-01T08:00:30Z');
 INSERT INTO orchestration_v2_projection_turn_items VALUES
  ('i1','mine','r1',1,'assistant_message','completed','{"messageId":"a1","text":"Looking at the styles"}','2026-12-01T08:00:20Z'),
  ('i2','mine','r1',2,'command_execution','completed','{"input":"ls","output":"style.css","exitCode":0}','2026-12-01T08:00:40Z');"#;

fn count(store: &Store, sql: &str) -> Result<i64> {
    Ok(store.db()?.query_row(sql, [], |r| r.get(0))?)
}

#[test]
fn one_call_brings_the_persons_own_threads_and_nothing_twice() -> Result<()> {
    let (_dir, home) = home()?;
    let store = Store::at(home.join("app"))?;
    let found = store.setup_look(&home)?;
    let t3 = found.t3.context("T3 Code")?;
    assert_eq!((t3.threads, t3.projects, t3.open), (1, 1, false));
    let agent = t3.agents.first().context("agent")?;
    assert_eq!((agent.name.as_str(), agent.threads), ("Codex", 1));
    let ids: Vec<_> = found
        .accounts
        .iter()
        .filter(|a| a.t3)
        .map(|a| &a.id)
        .collect();
    assert_eq!(
        ids,
        ["t3:claudeAgent", "t3:codex"],
        "the lost folder is not offered"
    );
    // As a first start from the launcher leaves it.
    fs::create_dir(home.join("app/Projects"))?;
    store.project("Projects", &[text(&home.join("app/Projects"))?.to_owned()])?;
    let before = count(&store, "SELECT count(*) FROM projects")?;
    let steps = std::cell::RefCell::new(Vec::new());
    let hear = |step, n| {
        if n == 0 {
            steps.borrow_mut().push(step);
        }
    };
    for _ in 0..2 {
        let done = store.set_up(&home, &everything(), &hear)?;
        assert_eq!((done.threads, done.freed, done.waiting), (1, None, false));
    }
    let round = [Step::Accounts, Step::Threads];
    assert_eq!(steps.into_inner(), [round, round].concat());
    let threads = store.snapshot()?.threads;
    assert_eq!(threads.len(), 1);
    let thread = threads.first().context("thread")?;
    assert_eq!(thread.title, "Fix the header");
    assert_eq!(thread.provider, "Codex");
    // It stays in its project and works in its own checkout.
    assert_eq!(count(&store, "SELECT count(*) FROM projects")?, before);
    let folder: String = store
        .db()?
        .query_row("SELECT path FROM thread_folders", [], |r| r.get(0))?;
    assert_eq!(folder, text(&home.join("site-checkout"))?);
    let messages = store.messages(thread.id)?;
    let bodies: Vec<_> = messages.iter().map(|m| m.body.as_str()).collect();
    assert_eq!(bodies, ["Fix it", "Fixed the header"]);
    assert_eq!(count(&store, "SELECT count(*) FROM message_times")?, 2);
    assert_eq!(count(&store, "SELECT elapsed_ms FROM reply_turns")?, 90_000);
    assert_eq!(count(&store, "SELECT count(*) FROM activity")?, 2);
    assert_eq!(count(&store, "SELECT count(*) FROM attachments")?, 1);
    Ok(())
}

#[test]
fn a_move_empties_t3_code_only_once_everything_is_here() -> Result<()> {
    let (_dir, home) = home()?;
    let data = home.join(".t3/userdata");
    let store = Store::at(home.join("app"))?;
    // Someone else has the database open: it is copied and stays.
    let open = Connection::open(data.join("statev2.sqlite"))?;
    let _: i64 = open.query_row("SELECT count(*) FROM projection_projects", [], |r| r.get(0))?;
    let done = store.set_up(&home, &moved(), &|_, _| ())?;
    assert_eq!((done.threads, done.freed, done.waiting), (1, None, true));
    assert!(data.join("statev2.sqlite").is_file());
    assert!(data.join("attachments/shot.txt").is_file());
    drop(open);
    let done = store.set_up(&home, &moved(), &|_, _| ())?;
    assert!(done.freed.context("freed")? > 0 && !done.waiting);
    assert!(t3::files(&home).is_empty() && t3::database(&home).is_none());
    // What T3 Code needs to go on as an empty app is still there.
    assert!(data.join("settings.json").is_file() && data.join("secrets/key").is_file());
    assert!(home.join("site-checkout").is_dir());
    assert_eq!(store.snapshot()?.threads.len(), 1);
    assert!(store.setup_look(&home)?.t3.is_none());
    Ok(())
}

#[test]
fn a_server_that_answers_counts_as_open() -> Result<()> {
    let (_dir, home) = home()?;
    let state = home.join(".t3/userdata/server-runtime.json");
    let server = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let port = server.local_addr()?.port();
    fs::write(
        &state,
        format!(r#"{{"pid":{},"port":{port}}}"#, std::process::id()),
    )?;
    assert!(t3::open(&home));
    let store = Store::at(home.join("app"))?;
    assert_eq!(store.leave_t3(&home)?, None);
    assert_ne!(t3::files(&home), Vec::<PathBuf>::new());
    drop(server);
    assert!(!t3::open(&home));
    fs::write(state, r#"{"pid":2147483646,"port":1}"#)?;
    assert!(!t3::open(&home));
    Ok(())
}

#[test]
fn a_copy_of_a_thread_elsewhere_is_not_one_of_ours() -> Result<()> {
    let (_dir, home) = home()?;
    let app = home.join("app");
    let store = Store::at(&app)?;
    fs::create_dir_all(app.join("Projects"))?;
    store.write(|db| Ok(db.execute("DELETE FROM projects", [])?))?;
    store.project("Projects", &[text(&app.join("Projects"))?.to_owned()])?;
    let at = crate::away::Origin {
        device: "0123456789abcdef0123456789abcdef".into(),
        thread: 7,
    };
    let guest = crate::away::Guest {
        title: "Theirs".into(),
        project: "Site".into(),
        provider: "Codex".into(),
        loose: false,
    };
    store.open_copy(&at, &guest)?;
    let done = store.set_up(&home, &Choice::default(), &|_, _| ())?;
    assert_eq!(done.threads, 0);
    let own = "SELECT count(*) FROM projects WHERE source IS NULL";
    assert_eq!(count(&store, own)?, 1, "the first project stays");
    Ok(())
}

/// A task T3 runs by the clock, in the project of its only thread.
fn scheduled(home: &Path) -> Result<()> {
    Connection::open(home.join(".t3/userdata/statev2.sqlite"))?.execute_batch(
        r"CREATE TABLE scheduled_tasks(task_id,title,prompt,enabled,schedule_json,project_id,
            thread_id,model_selection_json,created_at,updated_at,next_run_at,last_run_at,
            last_run_status,run_count);
           INSERT INTO scheduled_tasks VALUES('s1','Weekly','Look',1,'{}','p','mine','{}',
            '2026-12-01T00:00:00Z','2026-12-01T00:00:00Z',NULL,NULL,'never',0);",
    )?;
    Ok(())
}

#[test]
fn only_what_was_picked_comes_over() -> Result<()> {
    let (_dir, home) = home()?;
    scheduled(&home)?;
    let store = Store::at(home.join("app"))?;
    let t3 = store.setup_look(&home)?.t3.context("T3 Code")?;
    assert_eq!(t3.servers, ["maps", "notes"]);
    let tool = Tool {
        agent: "claude".into(),
        kind: crate::tools::Kind::Skill,
        name: "poems".into(),
    };
    let choice = Choice {
        without: vec!["codex".into()],
        accounts: Some(["t3:claudeAgent".to_owned()].into()),
        tools: vec![(tool.clone(), false)],
        servers: t3.servers,
        ..everything()
    };
    for _ in 0..2 {
        assert_eq!(store.set_up(&home, &choice, &|_, _| ())?.threads, 0);
    }
    assert!(store.tools_off()?.contains(&tool) && store.t3_schedules(None)?.is_empty());
    let agents: Vec<_> = store.profiles()?.into_iter().map(|p| p.command).collect();
    assert!(agents.iter().any(|c| c == "claude") && !agents.iter().any(|c| c == "codex"));
    // The one without a secret works at once, the other waits for its key.
    let extensions = store.extension_home();
    let maps = fs::read_to_string(extensions.join("maps").join(crate::extensions::FILE))?;
    assert!(maps.contains("https://maps.example/mcp"));
    let notes = fs::read_to_string(extensions.join("notes").join(crate::extensions::FILE))?;
    assert!(notes.contains("NOTES_KEY") && notes.contains("--all"));
    // What was left out stays out until it is chosen.
    store.catch_up(&home)?;
    assert!(store.snapshot()?.threads.is_empty());
    let done = store.set_up(&home, &everything(), &|_, _| ())?;
    assert!(done.threads == 1 && store.t3_schedules(None)?.len() == 1);
    let split = Choice {
        after: After::Move,
        ..choice
    };
    assert!(store.set_up(&home, &split, &|_, _| ()).is_err());
    Ok(())
}

/// Another turn in the thread there, finished or not.
fn turn(home: &Path, n: u8, status: &str) -> Result<()> {
    let db = Connection::open(home.join(".t3/userdata/statev2.sqlite"))?;
    db.execute_batch(&format!(
        r#"INSERT OR REPLACE INTO orchestration_v2_projection_runs VALUES
            ('n{n}','mine',{n},'{status}','2026-12-02T0{n}:00:00Z','2026-12-02T0{n}:00:09Z');
           DELETE FROM orchestration_v2_projection_runs WHERE rowid NOT IN
            (SELECT max(rowid) FROM orchestration_v2_projection_runs GROUP BY run_id);
           DELETE FROM orchestration_v2_projection_messages WHERE run_id='n{n}';
           INSERT INTO orchestration_v2_projection_messages VALUES
            ('q{n}','mine','n{n}','user','{{"text":"Ask {n}"}}',0,'2026-12-02T0{n}:00:00Z'),
            ('r{n}','mine','n{n}','assistant','{{"text":"Reply {n}"}}',0,'2026-12-02T0{n}:00:09Z');
           UPDATE orchestration_v2_projection_threads
            SET updated_at='2026-12-02T0{n}:00:09Z{status}' WHERE thread_id='mine';"#
    ))?;
    Ok(())
}

#[test]
fn what_is_new_in_t3_code_arrives_by_itself() -> Result<()> {
    let (_dir, home) = home()?;
    let store = Store::at(home.join("app"))?;
    let bodies = |store: &Store| -> Result<Vec<String>> {
        let id = store.snapshot()?.threads.first().context("thread")?.id;
        Ok(store.messages(id)?.into_iter().map(|m| m.body).collect())
    };
    assert_eq!(
        store.catch_up(&home)?.messages,
        0,
        "nothing is followed yet"
    );
    store.set_up(&home, &everything(), &|_, _| ())?;
    assert_eq!(store.catch_up(&home)?.messages, 0);
    turn(&home, 3, "running")?;
    store.catch_up(&home)?;
    assert_eq!(bodies(&store)?.len(), 2, "a turn that goes on waits");
    turn(&home, 3, "completed")?;
    let db = Connection::open(home.join(".t3/userdata/statev2.sqlite"))?;
    db.execute_batch(
        "UPDATE orchestration_v2_projection_threads
         SET title='Fix the footer',updated_at='2026-12-02T04' WHERE thread_id='mine'",
    )?;
    assert_eq!(store.catch_up(&home)?.messages, 2);
    assert_eq!(
        bodies(&store)?,
        ["Fix it", "Fixed the header", "Ask 3", "Reply 3"]
    );
    let thread = store.snapshot()?.threads.first().context("thread")?.clone();
    assert_eq!(thread.title, "Fix the footer");
    assert_eq!(store.catch_up(&home)?.messages, 0, "nothing comes twice");

    // Once it goes on here, it is this workspace's own.
    store.write(|db| {
        let sql = "INSERT INTO messages(thread,role,body) VALUES(?,'user','Here now')";
        Ok(db.execute(sql, [thread.id])?)
    })?;
    turn(&home, 5, "completed")?;
    assert_eq!(store.catch_up(&home)?.messages, 0);
    assert_eq!(bodies(&store)?.len(), 5);

    // Deleted here, it does not come back by itself.
    store.delete_thread(thread.id)?;
    turn(&home, 6, "completed")?;
    store.catch_up(&home)?;
    assert!(store.snapshot()?.threads.is_empty());
    Ok(())
}
