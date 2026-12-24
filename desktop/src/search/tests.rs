use crate::{
    Action,
    check::click,
    tests::{pump_until, workspace},
};
use anyhow::{Context, Result};
use omarchycode::drafts::DraftOp;

#[test]
fn prompts_are_found_while_typing_and_the_popup_is_small_when_empty() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    let store = rt.state.store.clone().context("store")?;
    click(&mut rt, "pane-1/prompts")?;
    rt.frame(0.);
    assert!(rt.state.catalog_height() < 180., "empty but tall");
    assert!(rt.find("search").is_none(), "a second way to search");
    store.import_prompts(&["Fix the parser".into(), "Write the docs".into()])?;
    rt.paste("parsre");
    pump_until(&mut rt, |s| s.matches.is_some())?;
    rt.frame(0.);
    assert_eq!(rt.state.shown_prompts(), ["Fix the parser"]);
    rt.key(rune::KeyEvent {
        key: rune::Key::Enter,
        mods: rune::Mods::NONE,
    });
    rt.frame(0.);
    assert_eq!(rt.state.active.draft.text, "Fix the parser");
    assert!(rt.state.panel.is_none());
    Ok(())
}

#[test]
fn an_emptied_search_shows_every_thread_again() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, tx| {
        s.setup(std::sync::Arc::new(|| {}));
        s.act(Action::Thread(crate::threads::Input::Search), tx);
    });
    rt.frame(0.);
    rt.paste("nothing like this");
    pump_until(&mut rt, |s| s.finding.found.is_some())?;
    assert_eq!(rt.state.finding.found.as_deref(), Some(&[][..]));
    assert!(rt.state.panel.is_none(), "searching opened a popup");
    click(&mut rt, "find-clear")?;
    assert!(rt.state.finding.found.is_none() && rt.state.finding.edit.text.is_empty());
    Ok(())
}

#[test]
fn the_stash_opens_into_a_view_that_can_be_searched() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    pump_until(&mut rt, crate::Studio::shelf_ready)?;
    let store = rt.state.store.clone().context("store")?;
    let project = rt.state.active.target.project;
    for body in ["Tune the parser\nand its errors", "Paint the shed"] {
        store.manage_drafts(project, DraftOp::Save { body: body.into() })?;
    }
    rt.update(|s, tx| s.draft_input(crate::drafts::Input::Load(0), tx));
    pump_until(&mut rt, crate::Studio::shelf_ready)?;
    rt.frame(0.);
    click(&mut rt, "pane-1/stashed")?;
    click(&mut rt, "stash-expand")?;
    pump_until(&mut rt, crate::Studio::shelf_ready)?;
    rt.frame(0.);
    assert!(rt.find("stash-open-0").is_some() && rt.find("stash-open-1").is_some());
    rt.paste("erors tune");
    rt.frame(0.);
    assert!(rt.find("stash-open-0").is_none(), "newest does not match");
    click(&mut rt, "stash-open-1")?;
    pump_until(&mut rt, crate::Studio::shelf_ready)?;
    assert!(rt.state.active.draft.text.starts_with("Tune the parser"));
    assert!(rt.state.panel.is_none());
    Ok(())
}
