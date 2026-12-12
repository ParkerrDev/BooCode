use super::{Action, Store, Studio};
use anyhow::{Context, Result};
use rune::{Env, Runtime};
use tempfile::TempDir;

fn workspace(dir: &TempDir, threads: usize) -> Result<Runtime<Studio>> {
    let profiles = r#"[{"name":"Echo","command":"cat","args":[]},{"name":"Count","command":"wc","args":["-w"]}]"#;
    std::fs::write(dir.path().join("providers.json"), profiles)?;
    let store = Store::at(dir.path())?;
    let project = store
        .snapshot()?
        .projects
        .first()
        .context("no default project")?
        .id;
    let ids = (0..threads)
        .map(|_| store.thread(project, "Echo", None))
        .collect::<omarchycode::Result<Vec<_>>>()?;
    store.save_layout(&ids)?;
    let state = Studio::open(Ok(store), String::new());
    let mut rt = Runtime::new(state, Studio::view, (1420., 900.), Env::new(true, 1.));
    rt.frame(0.);
    Ok(rt)
}

fn click(rt: &mut Runtime<Studio>, id: &str) -> Result<()> {
    let (x, y) = rt
        .find(id)
        .with_context(|| format!("no element for {id}"))?;
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    Ok(())
}

#[test]
fn delegated_draft_takes_keyboard_focus_without_overwriting_parent() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.paste("Parent follow-up");
    rt.frame(0.);
    let parent = rt.state.active.target.thread;
    click(&mut rt, "delegate")?;
    click(&mut rt, "choose-Count")?;
    rt.paste("Delegated draft");
    rt.frame(0.);
    assert_eq!(rt.state.active.target.parent, parent);
    assert_eq!(rt.state.active.provider, "Count");
    assert_eq!(rt.state.active.draft.text, "Delegated draft");
    assert_eq!(
        rt.state.pane(1).context("parent")?.draft.text,
        "Parent follow-up"
    );
    Ok(())
}

#[test]
fn pane_split_focus_maximize_and_restore_keep_individual_drafts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 0)?;
    for number in 1..=4 {
        if number > 1 {
            click(&mut rt, "split")?;
        }
        rt.paste(format!("agent {number}"));
        rt.frame(0.);
    }
    click(&mut rt, "pane-2/maximize")?;
    assert_eq!(rt.state.active.number, 2);
    assert!(rt.state.expanded);
    assert!(rt.find("pane-4/prompt").is_none());
    click(&mut rt, "pane-2/maximize")?;
    assert!(!rt.state.expanded);
    for number in 1..=4 {
        click(&mut rt, &format!("pane-{number}/prompt"))?;
        assert_eq!(rt.state.active.draft.text, format!("agent {number}"));
    }
    click(&mut rt, "pane-1/close")?;
    assert_eq!(rt.state.others.len(), 3);
    assert!(
        rt.state
            .note
            .as_deref()
            .is_some_and(|s| s.contains("unsent"))
    );
    Ok(())
}

#[test]
fn saved_layout_reopens_in_order_and_selecting_an_open_thread_only_focuses_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 4)?;
    let saved = rt.state.store.as_ref().context("missing store")?.layout()?;
    assert_eq!(rt.state.ids(), saved);
    let last = rt.state.pane(4).context("missing fourth pane")?.target;
    rt.update(|studio, tx| studio.act(Action::Select(last), tx));
    rt.frame(0.);
    assert_eq!(rt.state.active.number, 4);
    assert_eq!(rt.state.ids(), saved);
    Ok(())
}

#[test]
fn reviewing_changes_keeps_the_pending_prompt_separate() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    rt.paste("Check diagnostics");
    rt.frame(0.);
    click(&mut rt, "changes")?;
    rt.paste("parallel");
    rt.frame(0.);
    assert_eq!(rt.state.field.text, "parallel");
    click(&mut rt, "close-panel")?;
    assert_eq!(rt.state.active.draft.text, "Check diagnostics");
    Ok(())
}
