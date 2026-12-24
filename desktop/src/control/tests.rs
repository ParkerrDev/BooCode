use super::*;
use crate::check::open;
use anyhow::{Context, Result};
use omarchycode::{Store, mcp::PAGES};

#[test]
fn every_page_an_agent_can_name_opens() {
    for name in PAGES {
        let own = matches!(name, "new_thread" | "activity");
        assert!(own || place(name).is_some(), "{name}");
    }
}

#[test]
fn asked_threads_stand_beside_the_draft_in_use() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let project = store.project("One", &[dir.path().display().to_string()])?;
    let first = store.thread(project, "Codex", None)?;
    let second = store.thread(project, "Codex", None)?;
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, tx| {
        s.active.draft = rune::TextEdit::new("half a thought");
        let show = Show {
            threads: vec![first, second],
            ..Show::default()
        };
        s.show_asked(&show, tx);
        tx.settle();
    });
    rt.frame(0.);
    assert_eq!(rt.state.active.draft.text, "half a thought");
    let mut shown = rt.state.ids();
    shown.sort_unstable();
    assert_eq!(shown, [first, second]);
    rt.update(|s, tx| {
        let show = Show {
            page: Some("settings:two_factor".into()),
            ..Show::default()
        };
        s.show_asked(&show, tx);
        tx.settle();
    });
    assert_eq!(rt.state.panel, Some(Panel::Settings));
    assert_eq!(rt.state.section, Page::TwoFactor);
    Ok(())
}

#[test]
fn a_thread_moved_by_an_agent_is_moved_in_its_pane() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let folder = [dir.path().display().to_string()];
    let project = store.project("One", &folder)?;
    let thread = store.thread(project, "Codex", None)?;
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, _| {
        s.show_beside(&[thread]);
        let threads = &mut s.data.overview.threads;
        for t in threads.iter_mut().filter(|t| t.id == thread) {
            t.project = 77;
        }
        s.sync_projects();
    });
    let pane = rt.state.panes().find(|p| p.target.thread == Some(thread));
    assert_eq!(pane.context("pane")?.target.project, 77);
    Ok(())
}
