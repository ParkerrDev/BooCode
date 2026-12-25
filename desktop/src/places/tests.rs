use crate::{Studio, check::click, tests::workspace};
use anyhow::{Context, Result};
use rune::Runtime;

fn numbers(rt: &Runtime<Studio>) -> Vec<u8> {
    rt.state.panes().map(|p| p.number).collect()
}

#[test]
fn a_closed_pane_leaves_no_gap_in_the_numbers() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 3)?;
    click(&mut rt, "pane-2/close")?;
    assert_eq!(numbers(&rt), [1, 3]);
    assert_eq!(rt.state.place(3), 2, "the third is now the second");
    assert_eq!(rt.state.pane_at(2), Some(3));
    crate::check::act(&mut rt, crate::Action::Split);
    assert_eq!(numbers(&rt), [1, 3, 2], "a new pane comes last");
    assert_eq!(rt.state.place(2), 3);
    Ok(())
}

#[test]
fn a_pane_dropped_on_another_trades_places_and_numbers() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 2)?;
    let (x, y) = rt.find("pane-1/title").context("no title")?;
    let (tx, ty) = rt.find("pane-2/title").context("no second title")?;
    rt.pointer_down(x, y);
    rt.pointer_move(x + 20., y + 5.);
    rt.frame(0.);
    rt.pointer_move(tx, ty + 90.);
    rt.frame(0.);
    assert!(rt.find("pane-2/landing").is_some(), "nothing shows where");
    rt.pointer_up(tx, ty + 90.);
    rt.frame(0.);
    assert_eq!(numbers(&rt), [2, 1]);
    assert_eq!((rt.state.place(1), rt.state.active.number), (2, 1));
    assert!(rt.find("pane-2/landing").is_none());
    Ok(())
}

#[test]
fn panes_hold_threads_of_different_projects_and_say_so() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let store = omarchycode::Store::at(dir.path())?;
    let folder = dir.path().join("Rocket");
    std::fs::create_dir(&folder)?;
    let rocket = store.project("Rocket", &[folder.to_string_lossy().into_owned()])?;
    let now = store.snapshot()?;
    rt.update(|s, _| s.data.overview.projects = now.projects);
    crate::check::act(&mut rt, crate::Action::Split);
    let first = rt.state.pane(1).context("first")?.target.project;
    click(&mut rt, "pane-2/project-pick")?;
    click(&mut rt, &format!("project-pick-{rocket}"))?;
    let second = rt.state.pane(2).context("second")?.target.project;
    assert_eq!((first == rocket, second), (false, rocket));
    assert!(rt.find("pane-1/project").is_some());
    assert!(rt.find("pane-2/project").is_some());
    Ok(())
}
