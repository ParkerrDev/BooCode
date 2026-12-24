use super::*;

const DEVICE: &str = "0123456789abcdef0123456789abcdef";

fn store(dir: &tempfile::TempDir) -> Result<Store> {
    fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Echo","command":"cat","args":[]}]"#,
    )?;
    Store::at(dir.path())
}

fn at() -> Origin {
    Origin {
        device: DEVICE.into(),
        thread: 7,
    }
}

fn line(id: i64, role: &str, body: &str) -> Line {
    Line {
        id,
        role: role.into(),
        body: body.into(),
    }
}

fn bodies(store: &Store, thread: i64) -> Result<Vec<String>> {
    Ok(store
        .messages(thread)?
        .into_iter()
        .map(|m| m.body)
        .collect())
}

#[test]
fn a_copy_follows_the_other_computer_and_stays_out_of_every_list() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let before = store.snapshot()?;
    let guest = Guest {
        title: "Fix the lamp".into(),
        project: "Lighthouse".into(),
        provider: "Echo".into(),
        loose: false,
    };
    let id = store.open_copy(&at(), &guest)?;
    let first = [line(3, "user", "Hello"), line(4, "assistant", "Hi")];
    assert_eq!(store.update_copy(id, &first, true)?, 2);
    assert_eq!(store.update_copy(id, &first, true)?, 0);
    let next = [line(4, "assistant", "Hi there"), line(9, "user", "More")];
    assert_eq!(store.update_copy(id, &next, false)?, 2);
    assert_eq!(bodies(&store, id)?, ["Hello", "Hi there", "More"]);
    assert_eq!(store.copied_to(id)?, Some(9));
    // One that went there goes here too, but only where the page reaches.
    assert_eq!(store.update_copy(id, &[line(9, "user", "More")], false)?, 0);
    assert_eq!(
        store.update_copy(id, &[line(4, "assistant", "Hi there")], false)?,
        1
    );
    assert_eq!(bodies(&store, id)?, ["Hello", "Hi there"]);
    let now = store.snapshot()?;
    assert_eq!(now.projects.len(), before.projects.len());
    assert!(now.threads.is_empty() && store.find_threads("lamp")?.is_empty());
    let copies = store.copies()?;
    assert_eq!(copies.threads.get(&id), Some(&at()));
    assert!(copies.projects.iter().any(|p| p.name == "Lighthouse"));
    assert!(copies.loose.is_empty());
    assert_eq!(store.open_copy(&at(), &guest)?, id, "it was copied twice");
    Ok(())
}

#[test]
fn a_copy_never_runs_here_and_opens_again_after_a_delete() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let guest = Guest {
        title: "Plan the trip".into(),
        project: "No project".into(),
        provider: "Echo".into(),
        loose: true,
    };
    let id = store.open_copy(&at(), &guest)?;
    let stop = std::sync::atomic::AtomicBool::new(false);
    let sent = store.run_for((id, None), ("Hello", &[], &[]), &stop, (|_| (), |_| ()));
    assert!(matches!(sent, Err(e) if e.to_string().contains("another computer")));
    assert!(store.messages(id)?.is_empty());
    assert_eq!(store.copies()?.loose.len(), 1);
    assert!(store.rename_thread(id, "Mine").is_err());
    let own = store.thread(1, "Echo", None)?;
    assert!(store.update_copy(own, &[], true).is_err());
    store.delete_thread(id)?;
    assert!(store.open_copy(&at(), &guest).is_ok());
    let wrong = Origin {
        device: "laptop:1".into(),
        thread: 1,
    };
    assert!(store.open_copy(&wrong, &guest).is_err());
    Ok(())
}

fn lamp() -> Guest {
    Guest {
        title: "Fix the lamp".into(),
        project: "Lighthouse".into(),
        provider: "Echo".into(),
        loose: false,
    }
}

const TALK: &str = "Please repaint the harbour wall";

/// A copy with one question and its answer.
fn talk(store: &Store) -> Result<i64> {
    let id = store.open_copy(&at(), &lamp())?;
    let lines = [line(3, "user", TALK), line(4, "assistant", "Done")];
    store.update_copy(id, &lines, true)?;
    Ok(id)
}

#[test]
fn what_was_said_on_another_computer_is_no_prompt_of_this_one() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let id = talk(&store)?;
    store.update_copy(id, &[line(3, "user", "Repaint the harbour tower")], true)?;
    assert_eq!(store.prompts("")?, [""; 0]);
    Ok(())
}

/// The database of a version that remembered prompts of copies.
#[test]
fn a_workspace_that_remembered_copies_opens_and_forgets_only_those() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let id = talk(&store)?;
    let file = "Read this\n\n_Attached: notes.txt_";
    store.update_copy(id, &[line(9, "user", file)], false)?;
    store.import_prompts(&["Written here".into(), TALK.into()])?;
    drop(store);
    let path = dir.path().join("state.db");
    let db = Connection::open(&path)?;
    let old = include_str!("../catalog.sql").replace(COPIES, "");
    let (_, triggers) = old.split_once("CREATE TRIGGER").unwrap_or_default();
    db.execute_batch(&format!(
        "DROP TRIGGER remember; DROP TRIGGER remember_edit; CREATE TRIGGER{triggers}
         INSERT INTO prompts(body) SELECT body FROM messages WHERE source GLOB 'away:*:9';"
    ))?;
    drop(db);
    for _ in 0..2 {
        let store = Store::at(dir.path())?;
        let mut kept = store.prompts("")?;
        kept.sort();
        // The second may have come by a sync, so it stays.
        assert_eq!(kept, [TALK, "Written here"]);
        store.update_copy(id, &[line(11, "user", "Not mine")], false)?;
        assert_eq!(store.prompts("")?.len(), 2);
    }
    Ok(())
}

const COPIES: &str = " AND coalesce(NEW.source,'') NOT GLOB 'away:*'";

#[test]
fn copies_are_not_organized() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let copy = talk(&store)?;
    assert_eq!(store.organize_preview(false)?, []);
    let own = store.thread(1, "Echo", None)?;
    let stop = std::sync::atomic::AtomicBool::new(false);
    store.run(own, "Sort the shed", &stop, |_| ())?;
    let plan = store.organize_preview(false)?;
    assert!(plan.iter().all(|p| p.id == own) && plan.len() == 1);
    assert_ne!(own, copy);
    Ok(())
}

#[test]
fn a_copy_does_not_stand_in_for_a_project_of_this_computer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let folder = dir.path().to_string_lossy().into_owned();
    let own = store.project("Lighthouse", &[folder])?;
    let key = blake3::hash(b"Lighthouse").to_hex().to_string();
    store.save_draft(own, "A saved draft")?;
    talk(&store)?;
    let other = Guest {
        project: "Only there".into(),
        ..lamp()
    };
    let far = Origin { thread: 8, ..at() };
    store.open_copy(&far, &other)?;
    // Drafts still go by the one project of this name that is here.
    let names = store.draft_projects()?;
    assert!(names.contains(&key) && names.len() == store.snapshot()?.projects.len());
    assert_eq!(store.draft_changes(&[key], 0)?.len(), 1);
    store.remove_project(own)?;
    let last = store.remove_project(1);
    assert!(last.is_err_and(|e| e.to_string().contains("at least one")));
    Ok(())
}

#[test]
fn a_copy_is_neither_forked_nor_edited_here() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let id = talk(&store)?;
    let first = store.messages(id)?.first().map_or(0, |m| m.id);
    assert!(store.branch(first, None, None, false).is_err());
    assert!(store.snapshot_branch(id, None).is_err());
    assert!(store.edit(first, "Something else").is_err());
    assert!(store.snapshot()?.threads.is_empty());
    Ok(())
}

#[test]
fn a_long_copy_keeps_its_newest_messages() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let id = store.open_copy(&at(), &lamp())?;
    let most = i64::try_from(MOST).unwrap_or_default();
    let end = most.saturating_add(10);
    let many: Vec<Line> = (1..=end).map(|n| line(n, "user", "x")).collect();
    assert_eq!(store.update_copy(id, &many, true)?, MOST);
    assert_eq!(store.copied_to(id)?, Some(end));
    Ok(())
}

#[test]
fn a_sent_message_is_found_in_the_copy_only_when_it_is_newer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let id = talk(&store)?;
    assert!(store.arrived(id, 2, TALK)? && !store.arrived(id, 3, TALK)?);
    let file = format!("{TALK}{FILES}notes.txt_");
    store.update_copy(id, &[line(9, "user", &file)], false)?;
    assert!(store.arrived(id, 4, TALK)? && !store.arrived(id, 4, "Please")?);
    Ok(())
}

#[test]
fn copies_go_one_at_a_time_or_with_their_computer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = store(&dir)?;
    let own = store.thread(1, "Echo", None)?;
    assert!(store.remove_copy(own).is_err());
    let id = talk(&store)?;
    store.remove_copy(id)?;
    let left = store.copies()?;
    assert!(left.threads.is_empty() && left.projects.is_empty());
    talk(&store)?;
    let other = Origin {
        device: "f".repeat(32),
        thread: 7,
    };
    let kept = store.open_copy(&other, &lamp())?;
    assert_eq!(store.remove_copies(DEVICE)?, 1);
    let left = store.copies()?;
    assert_eq!(
        left.threads.into_iter().collect::<Vec<_>>(),
        [(kept, other)]
    );
    assert_eq!(left.projects.len(), 1);
    assert_eq!(store.snapshot()?.threads.len(), 1);
    Ok(())
}
