//! What is written is never lost.
use super::*;
use omarchycode::seat::Place;

fn block(path: &Path) -> Result<()> {
    std::fs::remove_file(path)?;
    Ok(std::fs::create_dir(path)?)
}

/// The file a window keeps, in the way of which something stands.
#[test]
fn a_draft_that_cannot_be_saved_is_not_sent() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    let file = dir.path().join("terminal-1.json");
    rig.letters("wrong")?;
    // Its place in the window changes, so the file has to be written.
    rig.app.view.wish.columns = 60;
    block(&file)?;
    let error = rig.press(KeyCode::Enter, NONE).err().context("Sent it")?;
    assert!(error.to_string().starts_with("Not sent."), "{error}");
    assert_eq!(rig.draft(), "wrong");
    std::fs::remove_dir(&file)?;
    assert_eq!(calls(dir.path()).len(), 0);
    rig.letters("!")?;
    rig.quit()?;
    let rig = Rig::open(dir.path(), "")?;
    assert_eq!(rig.draft(), "wrong!");
    Ok(())
}

#[test]
fn a_window_that_dies_leaves_its_draft() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.letters("half a thought")?;
    rig.until("it is saved", |app| app.drafts.wait().is_none())?;
    drop(rig);
    let rig = Rig::open(dir.path(), "")?;
    assert_eq!(rig.draft(), "half a thought");
    Ok(())
}

#[test]
fn the_desktop_finds_the_draft_and_the_terminal_finds_it_again() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.letters("from here")?;
    rig.app.save()?;
    let desktop = Store::at(dir.path())?;
    let draft = desktop.unsent(1)?.context("Nothing is shared")?;
    assert_eq!(draft.draft, "from here");
    assert!(desktop.sit(Place::Thread(1))?.is_none(), "it is taken");
    rig.quit()?;
    let seat = desktop
        .sit(Place::Thread(1))?
        .context("It is still taken")?;
    let mut draft = desktop.unsent(1)?.context("It is gone")?;
    draft.draft.push_str(", and there");
    seat.save(&draft)?;
    drop(seat);
    let rig = Rig::open(dir.path(), "1")?;
    assert_eq!(rig.draft(), "from here, and there");
    Ok(())
}

/// Two windows of the terminal on one thread keep a draft each.
#[test]
fn a_second_window_has_its_own_draft() -> Result<()> {
    let dir = folder()?;
    let mut one = Rig::open(dir.path(), "")?;
    one.letters("first window")?;
    one.app.save()?;
    let mut two = Rig::open(dir.path(), "1")?;
    assert_eq!(two.draft(), "");
    two.letters("second window")?;
    two.app.save()?;
    one.app.save()?;
    let shared = Store::at(dir.path())?
        .unsent(1)?
        .context("Nothing is shared")?;
    assert_eq!(shared.draft, "first window");
    two.quit()?;
    one.quit()
}

#[test]
fn a_reference_is_copied_and_pasted_with_its_name() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.app.store.rename_thread(1, "Tidy the parser")?;
    rig.app.act(Act::Reference {
        thread: 1,
        link: true,
    })?;
    let link = rig.app.clipboard.clone().context("Nothing copied")?;
    assert!(
        link.starts_with("p3code://thread/") && link.ends_with("/1"),
        "{link}"
    );
    rig.app.input(Input::Paste(link.clone()))?;
    assert_eq!(rig.draft(), format!("[Tidy the parser]({link})"));
    rig.press(KeyCode::Char('u'), CTRL)?;
    let foreign = "p3code://thread/00000000000000000000000000000000/1";
    rig.app.input(Input::Paste(foreign.into()))?;
    assert_eq!(rig.draft(), foreign);
    rig.quit()
}

#[test]
fn files_go_with_the_message_as_they_were() -> Result<()> {
    let dir = folder()?;
    let file = dir.path().join("note.md");
    std::fs::write(&file, "before")?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.app
        .act(Act::Attach(file.to_string_lossy().into_owned()))?;
    rig.sees("note.md")?;
    rig.quit()?;
    std::fs::remove_file(&file)?;
    let mut rig = Rig::open(dir.path(), "")?;
    assert_eq!(rig.slot()?.files.len(), 1);
    rig.press(KeyCode::Enter, NONE)?;
    rig.idle()?;
    assert_eq!(calls(dir.path()).len(), 1);
    rig.quit()
}

#[test]
fn an_edit_changes_the_message_and_gives_the_draft_back() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.write("hello")?;
    rig.idle()?;
    rig.sees("finished hello")?;
    rig.letters("my draft")?;
    let store = Store::at(dir.path())?;
    let (said, _) = store.desktop_page(1, None)?;
    let first = said.first().context("No message")?.id;
    rig.app.act(Act::Revise(first))?;
    assert_eq!(rig.draft(), "hello");
    rig.letters(" again")?;
    // A crash now would lose the edit and not the draft.
    let (slot, pane) = rig.app.active()?;
    assert_eq!(slot.unsent(pane).draft, "my draft");
    rig.press(KeyCode::Enter, NONE)?;
    assert_eq!(rig.draft(), "my draft");
    rig.sees("hello again")?;
    assert_eq!(calls(dir.path()).len(), 1, "an edit sends nothing");
    rig.app.act(Act::Undo(first))?;
    rig.until("it is as before", |app| {
        messages(&app.store, 1).is_ok_and(|m| m.first().is_some_and(|m| m.1 == "hello"))
    })?;
    rig.app.open_sheet(Over::Palette)?;
    rig.app.act(Act::Rewind)?;
    assert_eq!(rig.slot()?.id(), 2, "a new thread goes on");
    assert_eq!(messages(&store, 1)?.len(), 2, "the old one keeps its turn");
    rig.quit()
}

/// There is no desktop app beside the tests.
#[test]
fn a_thread_the_desktop_cannot_take_stays_with_its_draft() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.letters("still here")?;
    let failed = rig.app.act(Act::ToDesktop(1)).err();
    let failed = failed.context("It opened something")?.to_string();
    assert!(failed.contains("not installed"), "{failed}");
    assert_eq!(rig.draft(), "still here");
    assert!(rig.slot()?.seat.is_some(), "it let go");
    rig.letters(", still")?;
    rig.app.save()?;
    let kept = Store::at(dir.path())?.unsent(1)?.context("It is gone")?;
    assert_eq!(kept.draft, "still here, still");
    rig.quit()
}

#[test]
fn the_desktop_gets_a_thread_it_asks_for_unless_its_agent_runs_here() -> Result<()> {
    let dir = folder()?;
    let mut rig = Rig::open(dir.path(), "")?;
    rig.write("hold one")?;
    rig.sees("holding hold one")?;
    let provider = "West".to_owned();
    rig.app.act(Act::Start {
        provider,
        delegate: false,
    })?;
    let second = rig.slot()?.id();
    rig.app.act(Act::NextPane)?;
    assert_eq!(rig.slot()?.id(), 1);
    let desktop = Store::at(dir.path())?;
    rig.letters("draft of the first")?;
    desktop.want(1)?;
    rig.until("the terminal says no", |_| {
        desktop.refused(1).unwrap_or_default()
    })?;
    assert_eq!(rig.draft(), "draft of the first");
    std::fs::write(dir.path().join("go"), "")?;
    rig.idle()?;
    desktop.want(1)?;
    rig.until("the thread is let go", |app| {
        app.all().all(|(slot, _)| slot.id() != 1)
    })?;
    let (_seat, unsent) = desktop.pick_up(1)?.context("It is still taken")?;
    assert_eq!(unsent.draft, "draft of the first");
    assert_eq!(rig.slot()?.id(), second);
    rig.quit()
}

/// A pull request is what a thread with one is known by.
#[test]
fn a_reference_is_the_pull_request_and_a_link_is_the_thread() -> Result<()> {
    const PULL: &str = "https://github.com/o/r/pull/42";
    let dir = folder()?;
    let store = Store::at(dir.path())?;
    let project = store.snapshot()?.projects.first().context("project")?.id;
    let linked = store.thread(project, "East", None)?;
    let plain = store.thread(project, "East", None)?;
    store.rename_thread(linked, "Fix the login form")?;
    store.rename_thread(plain, "Write the release notes")?;
    let db = rusqlite::Connection::open(dir.path().join("state.db"))?;
    db.execute(
        "INSERT INTO github_links(thread,url,title) VALUES(?1,?2,'Fix login')",
        rusqlite::params![linked, PULL],
    )?;
    let mut rig = Rig::open(dir.path(), &format!("{plain}"))?;
    let copy = |rig: &mut Rig, thread, link| {
        rig.app.act(Act::Reference { thread, link })?;
        rig.app.clipboard.take().context("Nothing copied")
    };
    let pull = copy(&mut rig, linked, false)?;
    assert_eq!(pull, PULL);
    rig.app.input(Input::Paste(pull))?;
    assert_eq!(rig.draft(), PULL, "a pull request stays a link");
    let here = store.workspace_id()?;
    let link = format!("p3code://thread/{here:032x}/{plain}");
    assert_eq!(copy(&mut rig, plain, false)?, link);
    rig.app.input(Input::Paste(format!(" and {link}")))?;
    let named = format!("{PULL} and [Write the release notes]({link})");
    assert_eq!(rig.draft(), named);
    rig.press(KeyCode::Char('u'), CTRL)?;

    let link = copy(&mut rig, linked, true)?;
    assert_eq!(link, format!("p3code://thread/{here:032x}/{linked}"));
    let foreign = format!("p3code://thread/{:032x}/{plain}", here ^ 1);
    let gone = format!("p3code://thread/{here:032x}/{}", plain.saturating_add(9));
    let text = format!("{foreign} {gone} [Named]({link})");
    rig.app.input(Input::Paste(text.clone()))?;
    assert_eq!(rig.draft(), text);

    // The same from the list, and nothing for words that match nothing.
    rig.sees("Fix the login form")?;
    rig.press(KeyCode::Char('k'), CTRL)?;
    rig.letters("login")?;
    rig.press(KeyCode::Char('x'), ALT)?;
    assert_eq!(rig.app.clipboard.take(), Some(link));
    rig.press(KeyCode::Esc, NONE)?;
    rig.press(KeyCode::Char('k'), CTRL)?;
    rig.letters("no such thread")?;
    rig.press(KeyCode::Char('x'), ALT)?;
    assert_eq!(rig.app.clipboard, None);
    rig.press(KeyCode::Esc, NONE)?;
    rig.press(KeyCode::Char('u'), CTRL)?;
    rig.quit()
}
