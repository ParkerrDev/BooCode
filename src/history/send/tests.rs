use super::{BYTES, LONGEST, MOST, Parcel, Place, imported, worded};
use crate::{Result, Store};
use rusqlite::{Connection, params};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const SCHEMA: &str = "
 CREATE TABLE projection_projects(project_id,title,workspace_root,deleted_at);
 CREATE TABLE orchestration_v2_projection_threads(thread_id,project_id,title,default_provider,created_at,deleted_at,archived_at,payload_json,updated_at);
 CREATE TABLE orchestration_v2_projection_messages(message_id,thread_id,run_id,role,payload_json,streaming,created_at);
 CREATE TABLE orchestration_v2_projection_runs(run_id,thread_id,ordinal,status,requested_at,completed_at);
 CREATE TABLE orchestration_v2_projection_turn_items(turn_item_id,thread_id,run_id,ordinal,type,status,payload_json,updated_at);
 CREATE TABLE orchestration_v2_projection_provider_threads(thread_id,provider_thread_id,provider,status,updated_at,payload_json);";

/// Both apps on one computer, with a T3 Code that does what the real one was
/// seen to do.
struct Both {
    _dir: tempfile::TempDir,
    home: PathBuf,
    store: Store,
    t3: Connection,
    /// Most tests do not wait for a thread to be quiet.
    at_once: bool,
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn part<'a>(of: &'a Value, at: &str) -> Option<&'a str> {
    of.pointer(at).and_then(Value::as_str)
}

fn list(asked: &Value) -> Vec<Value> {
    let messages = asked.get("messages").and_then(Value::as_array);
    messages.cloned().unwrap_or_default()
}

impl Both {
    fn new() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        let data = home.join(".t3/userdata");
        for folder in [&data, &home.join("site"), &home.join("app")] {
            fs::create_dir_all(folder)?;
        }
        fs::write(data.join("settings.json"), "{}")?;
        fs::write(
            home.join("app/providers.json"),
            r#"[{"name":"Claude","command":"claude","args":[]},{"name":"Echo","command":"cat","args":[]}]"#,
        )?;
        fs::set_permissions(home.join("app"), fs::Permissions::from_mode(0o700))?;
        let t3 = Connection::open(data.join("statev2.sqlite"))?;
        t3.pragma_update(None, "journal_mode", "wal")?;
        t3.execute_batch(SCHEMA)?;
        let store = Store::at(home.join("app"))?;
        store.follow(true, &[])?;
        Ok(Self {
            _dir: dir,
            home,
            store,
            t3,
            at_once: true,
        })
    }

    fn thread(&self) -> Result<i64> {
        let root = text(&self.home.join("site"));
        let known = self.store.snapshot()?.projects;
        let known = known.iter().find(|p| p.roots.contains(&root)).map(|p| p.id);
        let project = known.map_or_else(|| self.store.project("Site", &[root]), Ok)?;
        self.store.thread(project, "Claude", None)
    }

    /// A turn that ran here.
    fn here(&self, thread: i64, prompt: &str) -> Result<()> {
        self.store.write(|db| {
            for (role, body) in [
                ("user", prompt.to_owned()),
                ("assistant", format!("{prompt}!")),
            ] {
                db.execute(
                    "INSERT INTO messages(thread,role,body) VALUES(?,?,?)",
                    params![thread, role, body],
                )?;
            }
            Ok(())
        })
    }

    /// A turn that ran in T3 Code. `minute` keeps them in order.
    fn there(&self, thread: &str, prompt: &str, (minute, status): (u32, &str)) -> Result<()> {
        let at = format!("2027-01-01T00:{minute:02}:00Z");
        let run = format!("run-{prompt}");
        self.t3.execute(
            "INSERT INTO orchestration_v2_projection_runs VALUES(?1,?2,1,?3,?4,?4)",
            params![run, thread, status, at],
        )?;
        for (role, body) in [
            ("user", prompt.to_owned()),
            ("assistant", format!("{prompt}!")),
        ] {
            self.t3.execute(
                "INSERT INTO orchestration_v2_projection_messages VALUES(?,?,?,?,json_object('text',?),0,?)",
                params![format!("{role}-{prompt}"), thread, run, role, body, at],
            )?;
        }
        self.t3.execute(
            "UPDATE orchestration_v2_projection_threads SET updated_at=? WHERE thread_id=?",
            [&at, thread],
        )?;
        Ok(())
    }

    /// The agent's own session, which every thread that ran has there.
    fn session(&self, thread: &str) -> Result<()> {
        self.t3.execute(
            "INSERT INTO orchestration_v2_projection_provider_threads
             VALUES(?1,'native-'||?1,'claudeAgent','idle','2027-01-01T00:00:00Z','{}')",
            [thread],
        )?;
        Ok(())
    }

    fn waits(&self) -> Result<bool> {
        Ok(self.store.t3_waiting(self.at_once)?.0)
    }

    /// As if everything in the thread was said so many seconds earlier.
    fn earlier(&self, thread: i64, seconds: i64) -> Result<()> {
        self.store.write(|db| {
            db.execute(
                "UPDATE message_times SET at=at-?2
                 WHERE message IN (SELECT id FROM messages WHERE thread=?1)",
                [thread, seconds],
            )?;
            Ok(())
        })
    }

    fn next(&self) -> Result<Option<Parcel>> {
        self.store
            .t3_parcel(&self.home, &BTreeSet::new(), self.at_once)
    }

    /// What the import does: the same source makes one thread, once.
    fn import(&self, parcel: &Parcel) -> Result<()> {
        let project = match &parcel.place {
            Place::Known(id) => id.clone(),
            Place::New { root, title } => {
                self.t3.execute(
                    "INSERT INTO projection_projects VALUES('made',?,?,NULL)",
                    [title, root],
                )?;
                "made".into()
            }
        };
        let asked = parcel.arguments(&project);
        let messages = list(&asked);
        let last = messages.last().and_then(|m| part(m, "/createdAt"));
        let made = self.t3.execute(
            "INSERT INTO orchestration_v2_projection_threads SELECT ?1,?2,?3,?4,0,NULL,NULL,'{}',?5
             WHERE NOT EXISTS(SELECT 1 FROM orchestration_v2_projection_threads WHERE thread_id=?1)",
            params![
                parcel.there,
                project,
                part(&asked, "/title"),
                part(&asked, "/modelSelection/instanceId"),
                last
            ],
        )?;
        for (n, one) in messages.iter().enumerate().filter(|_| made > 0) {
            self.t3.execute(
                "INSERT INTO orchestration_v2_projection_messages VALUES(?,?,NULL,?,?,0,?)",
                params![
                    format!("{}:{n:06}", parcel.there),
                    parcel.there,
                    part(one, "/role"),
                    one.to_string(),
                    part(one, "/createdAt")
                ],
            )?;
        }
        Ok(())
    }

    fn put_away(&self) -> Result<Vec<String>> {
        let old = self.store.t3_outdated(&self.home)?;
        for key in &old {
            self.t3.execute(
                "UPDATE orchestration_v2_projection_threads
                 SET archived_at='now',updated_at='2027-01-02T00:00:00Z' WHERE thread_id=?",
                [key],
            )?;
            self.store.t3_archived(key)?;
        }
        Ok(old)
    }

    /// One whole round, as the app does it. Returns the threads it sent.
    fn round(&self) -> Result<Vec<String>> {
        self.store.catch_up(&self.home)?;
        let mut sent = Vec::new();
        for _ in 0..16 {
            let Some(parcel) = self.next()? else { break };
            self.import(&parcel)?;
            self.store.t3_landed(&parcel, &parcel.there)?;
            sent.push(parcel.there);
        }
        self.put_away()?;
        Ok(sent)
    }

    fn bodies(&self, thread: i64) -> Result<Vec<String>> {
        let all = self.store.messages(thread)?;
        Ok(all.into_iter().map(|m| m.body).collect())
    }

    /// What T3 Code shows: the messages of every thread that is not put away.
    fn shown(&self) -> Result<Vec<Vec<String>>> {
        let mut read = self.t3.prepare(
            "SELECT thread_id FROM orchestration_v2_projection_threads
             WHERE archived_at IS NULL AND deleted_at IS NULL ORDER BY rowid",
        )?;
        let keys: Vec<String> = read
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut all = Vec::new();
        for key in keys {
            let mut read = self.t3.prepare(
                "SELECT json_extract(payload_json,'$.text') FROM orchestration_v2_projection_messages
                 WHERE thread_id=? ORDER BY created_at,rowid",
            )?;
            all.push(
                read.query_map([key], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?,
            );
        }
        Ok(all)
    }

    fn threads(&self) -> Result<usize> {
        Ok(self.store.snapshot()?.threads.len())
    }
}

#[test]
fn a_thread_goes_over_and_both_sides_go_on_with_it() -> Result<()> {
    let both = Both::new()?;
    let id = both.thread()?;
    both.here(id, "one")?;
    let sent = both.round()?;
    assert_eq!(sent.len(), 1);
    assert_eq!(both.shown()?, [["one", "one!"]]);
    assert!(both.round()?.is_empty() && !both.waits()?);

    // It goes on there, and comes back into the same thread.
    both.there(&sent.concat(), "two", (1, "completed"))?;
    both.session(&sent.concat())?;
    assert!(both.round()?.is_empty(), "the copy already has that turn");
    assert_eq!(both.bodies(id)?, ["one", "one!", "two", "two!"]);
    assert_eq!(
        (both.threads()?, both.store.snapshot()?.projects.len()),
        (1, 2)
    );

    // Then here, and the fuller copy takes the place of the first.
    both.here(id, "three")?;
    let next = both.round()?;
    assert_eq!(next.len(), 1);
    let all = ["one", "one!", "two", "two!", "three", "three!"];
    assert_eq!(both.shown()?, [all]);
    assert_eq!(both.bodies(id)?, all);
    assert!(both.round()?.is_empty() && !both.waits()?);
    assert_eq!(both.threads()?, 1);
    Ok(())
}

#[test]
fn when_both_changed_theirs_comes_first_and_both_get_all() -> Result<()> {
    let both = Both::new()?;
    let id = both.thread()?;
    both.here(id, "one")?;
    let first = both.round()?;
    both.here(id, "mine")?;
    both.there(&first.concat(), "theirs", (1, "running"))?;
    assert!(both.round()?.is_empty(), "an agent is at work there");
    both.t3
        .execute_batch("UPDATE orchestration_v2_projection_runs SET status='completed'")?;
    assert_eq!(both.round()?.len(), 1);
    let all = ["one", "one!", "mine", "mine!", "theirs", "theirs!"];
    assert_eq!(both.bodies(id)?, all);
    assert_eq!(both.shown()?, [all]);

    // Somebody goes on with the copy that was put away.
    both.there(&first.concat(), "late", (2, "completed"))?;
    both.t3.execute(
        "UPDATE orchestration_v2_projection_threads SET archived_at=NULL,updated_at='2027-01-03' WHERE thread_id=?",
        [&first.concat()],
    )?;
    assert_eq!(both.round()?.len(), 1);
    let all = [
        "one", "one!", "mine", "mine!", "theirs", "theirs!", "late", "late!",
    ];
    assert_eq!(both.bodies(id)?, all);
    assert_eq!(both.shown()?, [all]);
    assert!(both.round()?.is_empty() && both.threads()? == 1);
    Ok(())
}

#[test]
fn a_thread_of_t3_code_that_went_on_here_is_replaced_whole() -> Result<()> {
    let both = Both::new()?;
    both.t3.execute(
        "INSERT INTO projection_projects VALUES('p','Theirs',?,NULL)",
        [text(&both.home.join("site"))],
    )?;
    both.t3.execute_batch(
        "INSERT INTO orchestration_v2_projection_threads
         VALUES('orig','p','Their title','claudeAgent',1,NULL,NULL,'{}','2026-12-01')",
    )?;
    both.there("orig", "one", (1, "completed"))?;
    both.store.catch_up(&both.home)?;
    let id = both.store.snapshot()?.threads.first().map_or(0, |t| t.id);
    assert_eq!(both.bodies(id)?, ["one", "one!"]);
    assert!(!both.waits()?, "nothing was said here");

    both.here(id, "two")?;
    both.there("orig", "three", (2, "completed"))?;
    let parcel = both.next()?;
    let parcel = parcel.as_ref();
    assert_eq!(parcel.map(|p| &p.place), Some(&Place::Known("p".into())));
    // Until the fuller copy is there, the original stays.
    assert_eq!(both.put_away()?, Vec::<String>::new());
    assert_eq!(both.round()?.len(), 1);
    let all = ["one", "one!", "two", "two!", "three", "three!"];
    assert_eq!(both.shown()?, [all]);
    assert_eq!(both.bodies(id)?, all);
    assert!(both.round()?.is_empty() && both.threads()? == 1);
    Ok(())
}

#[test]
fn stopping_between_any_two_steps_changes_nothing() -> Result<()> {
    for stop in 0..4 {
        let both = Both::new()?;
        let id = both.thread()?;
        both.here(id, "one")?;
        both.round()?;
        both.here(id, "two")?;
        // The first try gets this far and the app is gone.
        if let Some(parcel) = both.next()? {
            if stop > 0 {
                both.import(&parcel)?;
            }
            if stop > 1 {
                both.store.t3_landed(&parcel, &parcel.there)?;
            }
            if stop > 2 {
                both.store.t3_outdated(&both.home)?;
            }
            // What arrived is found before this app heard that it did.
            if stop == 1 {
                both.there(&parcel.there, "more", (1, "completed"))?;
            }
        }
        both.round()?;
        both.round()?;
        let mut all = vec!["one", "one!", "two", "two!"];
        if stop == 1 {
            all.extend(["more", "more!"]);
        }
        assert_eq!(both.shown()?, [all.clone()], "stopped after {stop}");
        assert_eq!(both.bodies(id)?, all);
        assert!(!both.waits()? && both.threads()? == 1);
    }
    Ok(())
}

#[test]
fn what_changed_while_a_parcel_was_on_its_way_goes_next() -> Result<()> {
    let both = Both::new()?;
    let id = both.thread()?;
    both.here(id, "one")?;
    let parcel = both.next()?;
    both.here(id, "two")?;
    if let Some(parcel) = &parcel {
        both.import(parcel)?;
        both.store.t3_landed(parcel, &parcel.there)?;
    }
    assert!(both.waits()?);
    both.round()?;
    assert_eq!(both.shown()?, [["one", "one!", "two", "two!"]]);
    Ok(())
}

#[test]
fn some_threads_never_leave() -> Result<()> {
    let both = Both::new()?;
    let blank = both.thread()?;
    let copy = both.thread()?;
    let parent = both.thread()?;
    let running = both.thread()?;
    let archived = both.thread()?;
    let side = both.store.thread(2, "Claude", Some(blank))?;
    for id in [copy, side, running, archived] {
        both.here(id, "words")?;
    }
    both.store.write(|db| {
        db.execute("UPDATE threads SET source='away:x:1' WHERE id=?", [copy])?;
        db.execute("UPDATE threads SET status='running' WHERE id=?", [running])?;
        db.execute(
            "INSERT INTO thread_state(thread,archived) VALUES(?,1)",
            [archived],
        )?;
        // Only brought here, never written in.
        db.execute(
            "INSERT INTO messages(thread,role,body,source) VALUES(?,'user','old','claude:1')",
            [parent],
        )?;
        Ok(())
    })?;
    assert!(!both.waits()? && both.next()?.is_none());
    both.store
        .write(|db| Ok(db.execute("UPDATE threads SET status='idle' WHERE id=?", [running])?))?;
    assert_eq!(both.next()?.map(|p| p.thread), Some(running));
    both.store.follow(false, &[])?;
    assert!(both.next()?.is_none(), "following is off");
    Ok(())
}

#[test]
fn a_thread_deleted_here_does_not_come_back_as_its_copy() -> Result<()> {
    let both = Both::new()?;
    let id = both.thread()?;
    both.here(id, "one")?;
    let first = both.round()?;
    both.here(id, "two")?;
    let second = both.round()?;
    both.store.delete_thread(id)?;
    both.there(&second.concat(), "more", (3, "completed"))?;
    both.there(&first.concat(), "stray", (4, "completed"))?;
    both.round()?;
    assert_eq!(both.threads()?, 0);
    Ok(())
}

#[test]
fn a_whole_import_knows_the_copies() -> Result<()> {
    let both = Both::new()?;
    let id = both.thread()?;
    both.here(id, "one")?;
    let sent = both.round()?;
    both.there(&sent.concat(), "two", (1, "completed"))?;
    both.session(&sent.concat())?;
    let path = both.home.join(".t3/userdata/statev2.sqlite");
    let source = Connection::open(&path)?;
    assert!(!both.store.has_all(&source)?, "a turn is only there");
    both.store.take_over(&path, &[], &|_| ())?;
    assert!(both.store.has_all(&Connection::open(&path)?)?);
    assert_eq!(both.bodies(id)?, ["one", "one!", "two", "two!"]);
    both.store.migrate_t3(&path, true)?;
    assert_eq!((both.threads()?, both.bodies(id)?.len()), (1, 4));
    Ok(())
}

#[test]
fn long_threads_and_messages_say_what_stayed_here() -> Result<()> {
    let both = Both::new()?;
    let id = both.thread()?;
    both.store.write(|db| {
        for n in 0..=MOST {
            db.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?,'user',?)",
                params![id, format!("m{n}")],
            )?;
        }
        Ok(())
    })?;
    let messages = |both: &Both| -> Result<Vec<Value>> {
        let asked = both.next()?.map(|p| p.arguments("p"));
        Ok(asked.map_or_else(Vec::new, |a| list(&a)))
    };
    let sent = messages(&both)?;
    assert_eq!(sent.len(), MOST);
    let texts: Vec<_> = sent.iter().filter_map(|m| part(m, "/text")).collect();
    let line = "2 earlier messages of this thread are in BooCode.";
    assert!(texts.starts_with(&[line, "m2"]) && texts.ends_with(&["m2000"]));
    let mut times: Vec<_> = sent.iter().filter_map(|m| part(m, "/createdAt")).collect();
    let before = times.clone();
    times.sort_unstable();
    times.dedup();
    assert_eq!(times, before, "each has its own time, in order");

    let long = worded(&"\u{1f600}".repeat(LONGEST), Some("a.png"));
    assert!(long.encode_utf16().count() <= LONGEST && long.ends_with("is in BooCode."));
    assert_eq!(
        worded("", Some("a.png, b.txt")),
        "Files in BooCode: a.png, b.txt"
    );

    let other = both.thread()?;
    both.store.write(|db| {
        for _ in 0..=BYTES / LONGEST {
            db.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?,'user',?)",
                params![other, "x".repeat(LONGEST)],
            )?;
        }
        Ok(())
    })?;
    let sent = messages(&both)?;
    let size: usize = sent
        .iter()
        .filter_map(|m| part(m, "/text"))
        .map(str::len)
        .sum();
    assert!(size <= BYTES + 200, "{size}");
    assert_eq!(
        sent.first().and_then(|m| part(m, "/role")),
        Some("assistant")
    );
    Ok(())
}

#[test]
fn a_thread_runs_on_what_t3_code_calls_the_same() -> Result<()> {
    let both = Both::new()?;
    let site = text(&both.home.join("site"));
    let project = both.store.project("Site", &[site])?;
    let id = both.store.thread(project, "Echo", None)?;
    both.here(id, "one")?;
    let asked = both.next()?.map(|p| (p.place.clone(), p.arguments("x")));
    let (place, asked) = asked.unwrap_or((Place::Known(String::new()), Value::Null));
    assert_eq!(
        part(&asked, "/modelSelection/instanceId"),
        Some("claudeAgent")
    );
    assert_eq!(part(&asked, "/projectId"), Some("x"));
    assert!(matches!(place, Place::New { title, .. } if title == "Site"));
    Ok(())
}

#[test]
fn a_thread_has_the_name_t3_code_gives_it() {
    // As the real server named it for this very source.
    assert_eq!(
        imported("boocode-test", "boocode:7", "a"),
        "thread:import:61e8ea3532476fca96f97cab20c61dfa"
    );
}

#[test]
fn a_lively_thread_waits_until_it_is_quiet() -> Result<()> {
    let mut both = Both::new()?;
    both.at_once = false;
    let id = both.thread()?;
    both.here(id, "one")?;
    let left = |both: &Both| -> Result<u64> {
        Ok(both.store.t3_waiting(false)?.1.map_or(0, |d| d.as_secs()))
    };
    assert!((178..=180).contains(&left(&both)?) && !both.waits()?);
    assert_eq!(both.round()?, Vec::<String>::new());
    both.earlier(id, 100)?;
    both.here(id, "two")?;
    assert!(left(&both)? >= 178, "the newest message counts");
    both.earlier(id, 100)?;
    assert!((78..=80).contains(&left(&both)?));
    assert_eq!(both.round()?, Vec::<String>::new());
    both.earlier(id, 80)?;
    assert_eq!((both.waits()?, left(&both)?), (true, 0));
    assert_eq!(both.round()?.len(), 1, "two turns, one thread");
    assert_eq!(both.shown()?, [["one", "one!", "two", "two!"]]);

    // The person does not want to wait.
    both.here(id, "three")?;
    assert_eq!(both.round()?, Vec::<String>::new());
    assert_eq!(both.store.t3_waiting(true)?, (true, None));
    both.at_once = true;
    assert_eq!(both.round()?.len(), 1);

    // Without a time that makes sense there is nothing to wait for.
    both.at_once = false;
    both.here(id, "four")?;
    both.earlier(id, -9_000)?;
    assert_eq!(both.round()?.len(), 1);
    both.here(id, "five")?;
    both.store
        .write(|db| Ok(db.execute("DELETE FROM message_times", [])?))?;
    assert_eq!(both.round()?.len(), 1);
    Ok(())
}

#[test]
fn what_is_said_there_while_a_thread_waits_joins_it() -> Result<()> {
    let mut both = Both::new()?;
    let id = both.thread()?;
    both.here(id, "one")?;
    let first = both.round()?.concat();
    both.at_once = false;
    both.here(id, "mine")?;
    assert_eq!(both.round()?, Vec::<String>::new());

    // An agent starts on the older copy, which is still the one in sight.
    both.there(&first, "theirs", (1, "running"))?;
    both.earlier(id, 200)?;
    assert!(both.round()?.is_empty(), "an agent is at work there");
    assert_eq!(both.shown()?.len(), 1);
    both.t3.execute_batch(
        "UPDATE orchestration_v2_projection_runs SET status='completed';
         UPDATE orchestration_v2_projection_threads SET updated_at='2027-01-01T00:02:00Z'",
    )?;
    both.store.catch_up(&both.home)?;
    let all = ["one", "one!", "mine", "mine!", "theirs", "theirs!"];
    assert_eq!(both.bodies(id)?, all);
    both.earlier(id, 200)?;
    assert_eq!(both.round()?.len(), 1);
    assert_eq!(both.shown()?, [all]);
    assert_eq!(both.bodies(id)?, all);
    assert!(both.round()?.is_empty() && !both.waits()?);
    Ok(())
}
