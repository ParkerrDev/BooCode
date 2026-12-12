use super::{Store, Studio, worker::Data};
use anyhow::{Context, Result, ensure};
use rune::{Env, Runtime};
use tempfile::TempDir;

pub fn open(dir: &TempDir, size: (f32, f32)) -> Result<Runtime<Studio>> {
    let store = Store::at(dir.path())?;
    let state = Studio::open(Ok(store.clone()), String::new());
    let data = Data::read(&store, &state.ids())?;
    let mut rt = Runtime::new(state, Studio::view, size, Env::new(true, 1.));
    rt.frame(0.);
    rt.update(move |studio, tx| {
        studio.data = data;
        tx.settle();
    });
    rt.frame(0.);
    Ok(rt)
}

pub fn click(rt: &mut Runtime<Studio>, id: &str) -> Result<()> {
    let (x, y) = rt
        .find(id)
        .with_context(|| format!("no element for {id}"))?;
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    Ok(())
}

pub fn check_ui() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let ids = (0..4)
        .map(|_| store.thread(1, "Codex", None))
        .collect::<omarchycode::Result<Vec<_>>>()?;
    store.save_layout(&ids)?;
    let mut rt = open(&dir, (1420., 900.))?;
    click(&mut rt, "pane-2/prompt")?;
    rt.paste("Review draft");
    rt.frame(0.);
    click(&mut rt, "pane-2/maximize")?;
    ensure!(
        rt.find("pane-4/prompt").is_none(),
        "Zoom did not hide peers"
    );
    click(&mut rt, "pane-2/maximize")?;
    ensure!(
        rt.find("pane-4/prompt").is_some() && rt.state.active.draft.text == "Review draft",
        "Restore lost a pane or draft"
    );
    click(&mut rt, "models")?;
    ensure!(rt.find("set-model").is_some(), "Model control is missing");
    Ok(())
}
