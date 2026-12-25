use super::{
    KEPT, moves,
    reset::{bring_back, put_aside},
};
use crate::{
    Client, Profile, Source, Store,
    seat::{Place, Unsent},
    session::Session,
};
use anyhow::{Context, Result};
use rusqlite::Connection;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
};

/// A workspace with something of everything a reset puts aside.
fn lived_in() -> Result<(tempfile::TempDir, PathBuf)> {
    let dir = tempfile::tempdir()?;
    let app = dir.path().canonicalize()?.join("app");
    fs::create_dir(dir.path().join("notes"))?;
    let store = Store::at(&app)?;
    store.add_profile(Profile {
        name: "Mine".into(),
        command: "mine".into(),
        args: vec!["run".into()],
        home: None,
        usage_file: None,
        usage_account: None,
    })?;
    thread(&store, &dir.path().join("notes"))?;
    fs::write(app.join("install.json"), "{}")?;
    fs::write(app.join("preferences.json"), r#"{"zoom":95}"#)?;
    fs::write(app.join("phone.json"), "phone")?;
    fs::write(app.join("sync-id"), [7; 16])?;
    fs::create_dir(app.join("devices"))?;
    fs::write(app.join("devices/1.json"), "a computer")?;
    fs::create_dir(app.join("skills"))?;
    paired(&app)?;
    Session::reserve(&store, Client::Desktop)?.save(&serde_json::json!({"sidebar":false}))?;
    Ok((dir, app))
}

fn thread(store: &Store, folder: &Path) -> Result<i64> {
    let folder = folder.to_str().context("path")?.to_owned();
    let project = store.project("Notes", &[folder])?;
    let profiles = store.profiles()?;
    let name = &profiles.last().context("profile")?.name;
    Ok(store.thread(project, name, None)?)
}

fn paired(app: &Path) -> Result<()> {
    Connection::open(app.join("pairing.db"))?.execute_batch(
        "CREATE TABLE IF NOT EXISTS devices(id INTEGER PRIMARY KEY); INSERT INTO devices DEFAULT VALUES;",
    )?;
    Ok(())
}

/// Every file and what is in it, without the backups and `SQLite`'s own
/// passing ones.
fn all(app: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut found = BTreeMap::new();
    for entry in walkdir::WalkDir::new(app).into_iter().take(4096) {
        let entry = entry?;
        let path = entry.path().strip_prefix(app)?.to_owned();
        let name = entry.file_name().to_string_lossy();
        let passing = name.ends_with("-wal") || name.ends_with("-shm");
        if entry.file_type().is_file() && !path.starts_with("backups") && !passing {
            found.insert(path, fs::read(entry.path())?);
        }
    }
    Ok(found)
}

fn names(folder: &Path) -> Result<Vec<String>> {
    let entries = fs::read_dir(folder)?.collect::<std::io::Result<Vec<_>>>()?;
    let mut names: Vec<_> = entries
        .iter()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    Ok(names)
}

fn why<T>(done: crate::Result<T>) -> Result<String> {
    Ok(done.err().context("it was refused")?.to_string())
}

#[test]
fn a_reset_and_its_undo_bring_every_file_back_as_it_was() -> Result<()> {
    let (_dir, app) = lived_in()?;
    let before = all(&app)?;
    let kept = put_aside(&app)?.context("kept")?;
    assert_eq!(names(&app)?, ["backups", "install.json", "skills"]);
    assert_eq!(all(&kept)?.len().saturating_add(1), before.len());
    assert!(why(put_aside(&app))?.contains("already"));

    let store = Store::at(&app)?;
    assert!(store.snapshot()?.threads.is_empty() && store.untouched());
    let names_now: Vec<_> = store.profiles()?.into_iter().map(|p| p.name).collect();
    assert!(!names_now.contains(&"Mine".to_owned()));
    let earlier = store.earlier();
    assert_eq!(earlier.len(), 1);
    let one = earlier.first().context("setup")?;
    assert!(one.threads == 1 && one.bytes > 0);
    let now = i64::try_from(std::time::UNIX_EPOCH.elapsed()?.as_secs())?;
    assert!((now.saturating_sub(120)..=now).contains(&one.at));
    drop(store);

    bring_back(&app, Some(one.moment))?;
    assert_eq!(all(&app)?, before);
    assert_eq!(names(&app.join("backups"))?, ["unused"]);
    let store = Store::at(&app)?;
    assert!(store.snapshot()?.threads.len() == 1 && store.earlier().is_empty());
    Ok(())
}

#[test]
fn resets_in_a_row_keep_every_setup_and_no_empty_ones() -> Result<()> {
    let (dir, app) = lived_in()?;
    let first = all(&app)?;
    put_aside(&app)?;
    for _ in 0..5 {
        // Looked at and left as it was.
        drop(Store::at(&app)?);
        assert_eq!(put_aside(&app)?, None);
    }
    assert_eq!(Store::at(&app)?.earlier().len(), 1);
    let mut last = Vec::new();
    for n in 0..3 {
        let folder = dir.path().join(format!("try-{n}"));
        fs::create_dir(&folder)?;
        thread(&Store::at(&app)?, &folder)?;
        last = fs::read(app.join("state.db"))?;
        put_aside(&app)?;
    }
    let earlier = Store::at(&app)?.earlier();
    assert_eq!(earlier.len(), 4);
    assert!(earlier.is_sorted_by(|a, b| a.moment > b.moment));
    // The latest, then the very first past the ones between.
    bring_back(&app, None)?;
    assert_eq!(fs::read(app.join("state.db"))?.len(), last.len());
    put_aside(&app)?;
    let oldest = earlier.last().context("first")?.moment;
    bring_back(&app, Some(oldest))?;
    assert_eq!(all(&app)?, first);
    assert_eq!(Store::at(&app)?.earlier().len(), 3);
    Ok(())
}

#[test]
fn a_full_shelf_is_said_and_nothing_goes() -> Result<()> {
    let (_dir, app) = lived_in()?;
    for n in 0..KEPT {
        let folder = app.join(format!("backups/setup-20260101-{n:06}"));
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("state.db"), "")?;
    }
    let before = all(&app)?;
    assert!(why(put_aside(&app))?.contains("20 earlier setups"));
    assert_eq!(all(&app)?, before);
    assert_eq!(names(&app.join("backups"))?.len(), KEPT);
    Ok(())
}

#[test]
fn undo_is_not_offered_once_something_new_is_here() -> Result<()> {
    type Change = fn(&Path) -> Result<()>;
    let changes: [(&str, Change); 7] = [
        ("a thread", |app| {
            let store = Store::at(app)?;
            let project = store.snapshot()?.projects.first().context("project")?.id;
            store.thread(project, "Claude", None)?;
            Ok(())
        }),
        ("a paired phone", paired),
        ("a table nobody told this about", |app| {
            let sql = "CREATE TABLE later(n); INSERT INTO later VALUES(1)";
            Ok(Connection::open(app.join("state.db"))?.execute_batch(sql)?)
        }),
        ("a setting", |app| {
            Ok(fs::write(app.join("preferences.json"), "{}")?)
        }),
        ("an extension", |app| {
            Ok(fs::create_dir_all(app.join("extensions/one"))?)
        }),
        ("unsent words", |app| {
            let window = r#"{"open":[{"draft":"not sent"}]}"#;
            Ok(fs::write(app.join("desktop-1.json"), window)?)
        }),
        ("unsent words of a terminal", |app| {
            let draft = Unsent {
                draft: "not sent".into(),
                ..Unsent::default()
            };
            Ok(Store::at(app)?.hand_over(1, &draft)?)
        }),
    ];
    for (what, change) in changes {
        let (_dir, app) = lived_in()?;
        put_aside(&app)?;
        let store = Store::at(&app)?;
        assert!(store.untouched());
        assert!(why(bring_back(&app, Some(1)))?.contains("no such"));
        change(&app)?;
        assert!(!store.untouched(), "{what}");
        let before = all(&app)?;
        assert!(why(bring_back(&app, None))?.contains("something new"));
        assert!(all(&app)?.keys().eq(before.keys()));
        assert_eq!(store.earlier().len(), 1);
    }
    Ok(())
}

#[test]
fn nothing_moves_while_a_window_or_an_agent_is_at_work() -> Result<()> {
    let (_dir, app) = lived_in()?;
    let store = Store::at(&app)?;
    let window = Session::reserve(&store, Client::Desktop)?;
    assert!(why(put_aside(&app))?.contains("Close BooCode"));
    drop(window);
    let terminal = store.sit(Place::Thread(1))?.context("a free seat")?;
    assert!(why(put_aside(&app))?.contains("open in a terminal"));
    drop(terminal);
    let turn = store.lock(1)?;
    assert!(why(put_aside(&app))?.contains("agent is still working"));
    drop(turn);
    let port = crate::lock::Lock::acquire(File::create(app.join("ports.lock"))?)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    assert!(why(put_aside(&app))?.contains("agent is still working"));
    drop(port);
    // Another program that has the threads open.
    let open = store.db()?;
    let _: i64 = open.query_row("SELECT count(*) FROM threads", [], |r| r.get(0))?;
    assert!(why(put_aside(&app))?.contains("still uses"));
    drop(open);
    assert_eq!(store.snapshot()?.threads.len(), 1);
    assert!(!app.join("backups").exists());
    put_aside(&app)?;
    Ok(())
}

/// The state a kill leaves after `done` of the moves.
fn cut(app: &Path, list: &moves::Moves, done: usize) -> Result<()> {
    fs::write(app.join(moves::LIST), serde_json::to_vec(list)?)?;
    for (from, to) in list.iter().take(done) {
        fs::rename(app.join(from), app.join(to))?;
    }
    Ok(())
}

#[test]
fn a_reset_cut_short_anywhere_is_finished_at_the_next_start() -> Result<()> {
    for done in 0..64 {
        let (_dir, app) = lived_in()?;
        let before = all(&app)?;
        let target = Path::new("backups/setup-20261201-120000");
        fs::create_dir_all(app.join(target))?;
        let list: moves::Moves = names(&app)?
            .into_iter()
            .filter(|n| !["backups", "install.json", "skills"].contains(&n.as_str()))
            .map(|n| (n.clone().into(), target.join(n)))
            .collect();
        if done > list.len() {
            return Ok(());
        }
        cut(&app, &list, done)?;
        let store = Store::at(&app)?;
        assert!(store.snapshot()?.threads.is_empty() && !app.join(moves::LIST).exists());
        assert_eq!(store.earlier().len(), 1);
        drop(store);

        // The way back, cut at the same place.
        let unused = Path::new("backups/unused");
        fs::create_dir_all(app.join(unused))?;
        let mut back: moves::Moves = names(&app)?
            .into_iter()
            .filter(|n| !["backups", "install.json", "skills"].contains(&n.as_str()))
            .map(|n| (n.clone().into(), unused.join(n)))
            .collect();
        back.extend(list.into_iter().map(|(home, aside)| (aside, home)));
        cut(&app, &back, done.min(back.len()))?;
        assert!(moves::finish(&app)?);
        assert_eq!(all(&app)?, before, "cut after {done}");
    }
    anyhow::bail!("there were more parts than places tried")
}

#[test]
fn a_part_that_cannot_move_puts_the_others_back() -> Result<()> {
    let (_dir, app) = lived_in()?;
    let before = all(&app)?;
    let list = [("state.db", "backups/a"), ("providers.json", "missing/b")]
        .map(|(from, to)| (from.into(), to.into()));
    fs::create_dir(app.join("backups"))?;
    fs::create_dir(app.join("missing"))?;
    fs::write(app.join("missing/b"), "")?;
    // A folder cannot take the place of the list's second file.
    let mut list = Vec::from(list);
    list.push(("preferences.json".into(), "missing/b/c".into()));
    assert!(moves::run(&app, &list).is_err());
    fs::remove_dir_all(app.join("missing"))?;
    assert_eq!(all(&app)?, before);
    Ok(())
}

#[test]
fn a_list_that_leads_outside_is_not_followed() -> Result<()> {
    let (dir, app) = lived_in()?;
    fs::write(app.join(moves::LIST), r#"[["state.db","../taken"]]"#)?;
    assert!(why(moves::finish(&app))?.contains("damaged"));
    assert!(app.join("state.db").is_file() && !dir.path().join("taken").exists());
    // Someone else is at it: wait for them.
    let held = crate::lock::Lock::acquire(File::open(app.join(moves::LIST))?)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    assert!(why(Store::at(&app).map(|_| ()))?.contains("being reset"));
    drop(held);
    Ok(())
}

/// A conversation the person had with each agent in a terminal.
fn chat(home: &Path, source: Source) -> Result<()> {
    let place = source.location(home);
    if source == Source::OpenCode {
        fs::create_dir_all(place.parent().context("folder")?)?;
        Connection::open(&place)?.execute_batch(
            "CREATE TABLE session(id,parent_id,directory,title,time_created);
             INSERT INTO session VALUES('one',NULL,'/tmp','Fix the footer',1),('kid','one','/tmp','x',2);",
        )?;
        return Ok(());
    }
    let words = |kind: &str| serde_json::json!({"role":kind,"content":"Fix the header"});
    let lines = if source == Source::Codex {
        vec![
            serde_json::json!({"type":"session_meta","payload":{"id":"one","cwd":"/tmp","source":"cli"}}),
            serde_json::json!({"type":"response_item","payload":{"type":"message","role":"user",
                "content":[{"type":"input_text","text":"Fix the header"}]}}),
        ]
    } else {
        vec![
            serde_json::json!({"type":"user","uuid":"a","sessionId":"one","cwd":"/tmp",
            "entrypoint":"cli","message":words("user")}),
        ]
    };
    let lines: Vec<_> = lines.iter().map(ToString::to_string).collect();
    fs::create_dir_all(place.join("site"))?;
    fs::write(place.join("site/one.jsonl"), lines.join("\n"))?;
    Ok(())
}

#[test]
fn after_a_reset_what_each_app_left_is_found_again() -> Result<()> {
    let chats = [Source::Claude, Source::Codex, Source::OpenCode];
    let all = (true, chats.to_vec());
    let mut homes = vec![(true, vec![]), (false, vec![]), all];
    homes.extend(chats.map(|one| (false, vec![one])));
    for (t3, chats) in homes {
        let (_dir, home) = if t3 {
            super::tests::home()?
        } else {
            let dir = tempfile::tempdir()?;
            let home = dir.path().canonicalize()?;
            (dir, home)
        };
        for source in &chats {
            chat(&home, *source)?;
        }
        let (_app, app) = lived_in()?;
        for _ in 0..2 {
            put_aside(&app)?;
            let found = Store::at(&app)?.setup_look(&home)?;
            assert_eq!(found.t3.map(|t| t.threads), t3.then_some(1));
            let wanted: Vec<_> = chats.iter().map(|source| (*source, 1)).collect();
            assert_eq!(found.chats, wanted);
        }
    }
    Ok(())
}
