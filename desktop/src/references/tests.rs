//! The A1 sidebar check in the running app: copy a reference for a thread with a
//! linked pull request and for one without, paste each back into the composer, and
//! read what the clipboard held and what the composer shows.

use super::*;
use crate::check::{click, open};
use anyhow::{Context, Result, ensure};
use omarchycode::Store;
use rune::{Key, KeyEvent, Mods, Runtime, clipboard::MemoryClipboard};
use tempfile::TempDir;

const PULL: &str = "https://github.com/o/r/pull/42";
const LINKED: &str = "Fix the login form";
const PLAIN: &str = "Write the release notes";

struct Desk {
    rt: Runtime<Studio>,
    board: MemoryClipboard,
    linked: i64,
    plain: i64,
    workspace: u128,
}

fn desk(dir: &TempDir) -> Result<Desk> {
    let profiles = r#"[{"name":"Echo","command":"cat","args":[]}]"#;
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
    let workspace = store.workspace_id()?;
    let mut rt = open(dir, (1420., 900.))?;
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    rt.frame(0.);
    Ok(Desk {
        rt,
        board,
        linked,
        plain,
        workspace,
    })
}

fn clipboard(board: &MemoryClipboard) -> String {
    board
        .text()
        .map(|t| t.as_str().to_owned())
        .unwrap_or_default()
}

fn key(rt: &mut Runtime<Studio>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
}

/// Pastes what the clipboard holds into the composer of pane 1 with Ctrl+V. The clipboard
/// answers after the key's frame and the paste lands in the next one.
fn paste_back(rt: &mut Runtime<Studio>) -> Result<()> {
    rt.update(|s, _| s.active.draft = TextEdit::default());
    click(rt, "pane-1/prompt")?;
    key(rt, Key::Command('v'), Mods::CMD);
    rt.frame(0.);
    Ok(())
}

/// Ctrl Shift C as the window's key handler receives it: Rune lowercases the letter.
fn copy_shortcut(rt: &mut Runtime<Studio>) -> bool {
    let event = KeyEvent {
        key: Key::Command('c'),
        mods: Mods {
            shift: true,
            ..Mods::CMD
        },
    };
    let mut handled = false;
    rt.update(|s, tx| handled = s.key(&event, tx));
    rt.frame(0.);
    handled
}

fn right_click(rt: &mut Runtime<Studio>, id: &str) -> Result<()> {
    rt.settle_all();
    rt.frame(0.);
    let (x, y) = rt
        .find(id)
        .with_context(|| format!("no element for {id}"))?;
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.);
    Ok(())
}

fn chips(rt: &Runtime<Studio>) -> Vec<(String, String)> {
    let draft = &rt.state.active.draft;
    draft
        .pills()
        .map(|(range, id)| {
            let label = draft.text.get(range).unwrap_or_default().to_owned();
            (label, id.to_owned())
        })
        .collect()
}

#[test]
fn copy_reference_and_paste_back_for_linked_and_unlinked_threads() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let Desk {
        mut rt,
        board,
        linked,
        plain,
        workspace,
    } = desk(&dir)?;
    ensure!(rt.find("thread-menu").is_none());
    click(&mut rt, &format!("thread-more-{linked}"))?;
    ensure!(rt.state.references.menu == Some(linked));
    ensure!(rt.find("thread-menu-link").is_some());
    click(&mut rt, "thread-menu-reference")?;
    ensure!(clipboard(&board) == PULL, "copied {:?}", clipboard(&board));
    ensure!(rt.state.note.as_deref() == Some("PR link copied"));
    ensure!(
        rt.find("thread-menu").is_none(),
        "the menu closes after a copy"
    );
    paste_back(&mut rt)?;
    ensure!(
        rt.state.active.draft.text == PULL,
        "{:?}",
        rt.state.active.draft.text
    );
    ensure!(chips(&rt).is_empty(), "a pull request stays a link");

    right_click(&mut rt, &format!("thread-{plain}"))?;
    ensure!(rt.state.references.menu == Some(plain));
    click(&mut rt, "thread-menu-reference")?;
    let link = format!("p3code://thread/{workspace:032x}/{plain}");
    ensure!(clipboard(&board) == link, "copied {:?}", clipboard(&board));
    ensure!(rt.state.note.as_deref() == Some("Thread copied"));
    paste_back(&mut rt)?;
    ensure!(
        chips(&rt) == [(PLAIN.to_owned(), link.clone())],
        "chips {:?}, text {:?}",
        chips(&rt),
        rt.state.active.draft.text
    );
    ensure!(rt.state.active.composed()? == format!("[{PLAIN}]({link})"));
    Ok(())
}

#[test]
fn a_chip_survives_a_restart_and_backspace_removes_it_whole() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let Desk {
        mut rt,
        board,
        plain,
        workspace,
        ..
    } = desk(&dir)?;
    let link = format!("p3code://thread/{workspace:032x}/{plain}");
    board.set_text(&format!("See {link} first"));
    paste_back(&mut rt)?;
    ensure!(rt.state.active.draft.text == format!("See {PLAIN} first"));
    let saved = markdown(&rt.state.active.draft);
    ensure!(saved == format!("See [{PLAIN}]({link}) first"), "{saved}");
    let again = restore(&saved, Some(workspace));
    ensure!(again.text == rt.state.active.draft.text);
    ensure!(
        again
            .pills()
            .map(|(_, id)| id.to_owned())
            .eq([link.clone()])
    );
    let elsewhere = restore(&saved, Some(workspace ^ 1));
    ensure!(elsewhere.text == saved && elsewhere.pills().next().is_none());

    rt.update(|s, _| {
        let end = s.active.draft.text.len();
        s.active.draft.set_caret(end - " first".len());
    });
    key(&mut rt, Key::Backspace, Mods::NONE);
    ensure!(
        rt.state.active.draft.text == "See  first" && chips(&rt).is_empty(),
        "{:?}",
        rt.state.active.draft.text
    );
    Ok(())
}

#[test]
fn copy_link_shortcut_and_links_from_elsewhere() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let Desk {
        mut rt,
        board,
        linked,
        plain,
        workspace,
    } = desk(&dir)?;
    click(&mut rt, &format!("thread-more-{linked}"))?;
    click(&mut rt, "thread-menu-link")?;
    let link = format!("p3code://thread/{workspace:032x}/{linked}");
    ensure!(
        clipboard(&board) == link,
        "Copy link copies the thread, not its PR"
    );

    click(&mut rt, &format!("thread-{linked}"))?;
    board.set_text("");
    ensure!(copy_shortcut(&mut rt), "Ctrl Shift C is a shortcut");
    ensure!(
        clipboard(&board) == PULL,
        "Ctrl Shift C copied {:?}",
        clipboard(&board)
    );

    let foreign = format!("p3code://thread/{:032x}/{plain}", workspace ^ 1);
    board.set_text(&foreign);
    paste_back(&mut rt)?;
    ensure!(rt.state.active.draft.text == foreign && chips(&rt).is_empty());
    rt.update(|s, tx| s.open_link(&foreign, tx));
    ensure!(
        rt.state.note.as_deref() == Some("This thread belongs to another BooCode workspace"),
        "{:?}",
        rt.state.note
    );
    rt.update(|s, tx| s.open_link(&format!("p3code://thread/{workspace:032x}/{plain}"), tx));
    ensure!(rt.state.active.target.thread == Some(plain));

    // `p3code open LINK` starts the window with the thread it names.
    rt.update(|s, tx| {
        s.pending.open = Some(linked);
        s.poll(0., tx);
    });
    ensure!(rt.state.active.target.thread == Some(linked) && rt.state.pending.open.is_none());
    Ok(())
}
