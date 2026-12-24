//! The A1 sidebar check in the terminal: copy a reference from the Conversations list for a
//! thread with a linked pull request and for one without, then paste each into the draft.

use super::*;
use anyhow::ensure;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use omarchycode::Store;
use std::sync::mpsc::sync_channel;
use tempfile::TempDir;

const PULL: &str = "https://github.com/o/r/pull/42";
const LINKED: &str = "Fix the login form";
const PLAIN: &str = "Write the release notes";

struct Fixture {
    _dir: TempDir,
    desk: Desk,
    linked: i64,
    plain: i64,
    workspace: u128,
}

fn fixture() -> Result<Fixture> {
    let dir = tempfile::tempdir()?;
    let profiles = r#"[{"name":"Echo","command":"cat"}]"#;
    std::fs::write(dir.path().join("providers.json"), profiles)?;
    let store = Store::at(dir.path())?;
    let project = store.snapshot()?.projects.first().context("project")?.id;
    let linked = store.thread(project, "Echo", None)?;
    let plain = store.thread(project, "Echo", None)?;
    let db = rusqlite::Connection::open(dir.path().join("state.db"))?;
    for (id, title) in [(linked, LINKED), (plain, PLAIN)] {
        db.execute(
            "UPDATE threads SET title=?2 WHERE id=?1",
            rusqlite::params![id, title],
        )?;
    }
    db.execute(
        "INSERT INTO github_links(thread,url,title) VALUES(?1,?2,'Fix login')",
        rusqlite::params![linked, PULL],
    )?;
    let (tx, _rx) = sync_channel(8);
    let mut desk = Desk::new(&store, tx)?;
    desk.create(false)?;
    Ok(Fixture {
        workspace: store.workspace_id()?,
        _dir: dir,
        desk,
        linked,
        plain,
    })
}

/// A key press as `Desk::input` hands it on once it has the terminal's size, which a test
/// has no terminal to give.
fn press(desk: &mut Desk, code: KeyCode, modifiers: KeyModifiers) -> Result<()> {
    desk.notice.clear();
    desk.handle(KeyEvent::new(code, modifiers))
}

/// Opens the Conversations list filtered to `title` and presses Ctrl+`key`.
fn copy_from_list(desk: &mut Desk, title: &str, key: char) -> Result<()> {
    desk.open_picker('t')?;
    desk.paste(title)?;
    press(desk, KeyCode::Char(key), KeyModifiers::CONTROL)
}

/// What the terminal receives for the pending copy: OSC 52 with the text in base64.
fn written(desk: &mut Desk) -> Result<String> {
    let mut out = Vec::new();
    desk.flush_clipboard(&mut out)?;
    Ok(String::from_utf8(out)?)
}

fn draft(desk: &Desk) -> Result<&str> {
    Ok(&desk.panes.get(desk.active).context("pane")?.draft)
}

#[test]
fn copy_reference_and_paste_back_in_the_terminal() -> Result<()> {
    // `_dir` keeps the workspace on disk until the test ends.
    let Fixture {
        _dir,
        mut desk,
        plain,
        workspace,
        ..
    } = fixture()?;
    desk.open_picker('t')?;
    let picker = desk.picker.as_ref().context("list")?;
    ensure!(
        picker
            .hint()
            .contains("Ctrl+R copy reference   Ctrl+L copy link")
    );
    ensure!(
        picker
            .items
            .iter()
            .any(|i| i.label.ends_with("Fix the login form   PR #42"))
    );
    desk.picker = None;

    copy_from_list(&mut desk, "login", 'r')?;
    ensure!(
        desk.clipboard.as_deref() == Some(PULL),
        "{:?}",
        desk.clipboard
    );
    ensure!(desk.notice == " PR link copied" && desk.picker.is_none());
    let pasted = desk.clipboard.clone().unwrap_or_default();
    ensure!(written(&mut desk)? == "\x1b]52;c;aHR0cHM6Ly9naXRodWIuY29tL28vci9wdWxsLzQy\x1b\\");
    ensure!(desk.clipboard.is_none(), "a copy is written once");
    desk.paste(&pasted)?;
    ensure!(draft(&desk)? == PULL, "a pull request stays a link");

    let link = format!("p3code://thread/{workspace:032x}/{plain}");
    copy_from_list(&mut desk, "release", 'r')?;
    ensure!(desk.clipboard.as_deref() == Some(link.as_str()));
    ensure!(desk.notice == " Thread copied");
    let pasted = format!(" and {}", desk.clipboard.take().unwrap_or_default());
    desk.paste(&pasted)?;
    let named = format!("{PULL} and [{PLAIN}]({link})");
    ensure!(draft(&desk)? == named, "{:?}", draft(&desk));
    Ok(())
}

#[test]
fn copy_link_takes_the_thread_and_foreign_links_stay_text() -> Result<()> {
    let Fixture {
        _dir,
        mut desk,
        linked,
        plain,
        workspace,
    } = fixture()?;
    copy_from_list(&mut desk, "login", 'l')?;
    let link = format!("p3code://thread/{workspace:032x}/{linked}");
    ensure!(
        desk.clipboard.as_deref() == Some(link.as_str()),
        "Copy link ignores the PR"
    );
    ensure!(desk.notice == " Thread copied");
    ensure!(written(&mut desk)?.starts_with("\x1b]52;c;"));

    let foreign = format!("p3code://thread/{:032x}/{plain}", workspace ^ 1);
    let gone = format!(
        "p3code://thread/{workspace:032x}/{}",
        plain.saturating_add(9)
    );
    let text = format!("{foreign} {gone} [Named]({link})");
    desk.paste(&text)?;
    ensure!(draft(&desk)? == text, "{:?}", draft(&desk));

    desk.open_picker('t')?;
    desk.paste("no such thread")?;
    let err = press(&mut desk, KeyCode::Char('r'), KeyModifiers::CONTROL).err();
    ensure!(err.map(|e| e.to_string()).as_deref() == Some("No match"));
    ensure!(desk.picker.is_some() && desk.clipboard.is_none());
    Ok(())
}
