use crate::{
    check::{click, wait_until},
    goals::tests::desk,
};
use anyhow::Result;
use omarchycode::{
    Store,
    interface::Preset,
    lab::{Lab, Trick},
};

fn stop(effort: &str) -> Preset {
    Preset {
        provider: "Agent".into(),
        model: "made/one".into(),
        effort: Some(effort.into()),
    }
}

#[test]
fn auto_follows_the_prompt_and_keeps_the_model_for_an_answer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, _) = desk(&dir)?;
    wait_until(&mut rt, |s| s.worker.is_some() && s.data.interface.is_ok())?;
    rt.settle_all();
    // A busy store refuses the switch at once and says so. Press it again then.
    for _ in 0..50 {
        if rt.state.prefs.auto {
            break;
        }
        rt.update(|s, tx| s.act(crate::Action::Auto, tx));
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(rt.state.prefs.auto, "{:?}", rt.state.note);
    let picked = |rt: &mut rune::Runtime<crate::Studio>, prompt: &str| {
        rt.update(|s, _| {
            s.auto
                .set_stops(vec![stop("low"), stop("high"), stop("max")]);
            s.active.draft = rune::TextEdit::new(prompt.to_owned());
        });
        let s = &rt.state;
        s.auto_pick(&s.active).and_then(|(_, p)| p.effort.clone())
    };
    assert_eq!(picked(&mut rt, "Fix the typo").as_deref(), Some("low"));
    let hard = "Investigate the leak, redesign the cache, migrate every caller and audit it";
    assert_eq!(picked(&mut rt, hard).as_deref(), Some("max"));
    assert_eq!(picked(&mut rt, "yes"), None);
    assert_eq!(picked(&mut rt, ""), None);
    rt.update(|s, _| s.leave_auto());
    assert_eq!(picked(&mut rt, hard), None);
    Ok(())
}

#[test]
fn the_experimental_panel_writes_its_switches() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, _) = desk(&dir)?;
    let store = Store::at(dir.path())?;
    crate::check::beside(&mut rt, crate::side::Tab::Lab);
    assert!(!store.lab()?.on);
    click(&mut rt, "lab-on")?;
    wait_until(&mut rt, |s| s.data.lab.on)?;
    rt.frame(0.);
    click(&mut rt, "lab-brief")?;
    wait_until(&mut rt, |s| s.data.lab.has(Trick::Brief))?;
    rt.frame(0.);
    click(&mut rt, "lab-budget-more")?;
    wait_until(&mut rt, |s| s.data.lab.budget > Lab::default().budget)?;
    rt.frame(0.);
    click(&mut rt, "lab-history-none")?;
    wait_until(&mut rt, |s| {
        s.data.lab.history == omarchycode::lab::History::None
    })?;
    assert_eq!(store.lab()?, rt.state.data.lab);
    Ok(())
}

#[test]
fn code_copies_itself_and_ctrl_tab_goes_through_the_threads() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut rt, first) = desk(&dir)?;
    let store = Store::at(dir.path())?;
    crate::goals::tests::say(dir.path(), "Here:\n\n```rust\nlet one = 1;\n```")?;
    click(&mut rt, "pane-1/prompt")?;
    rt.paste("Show it");
    click(&mut rt, "pane-1/send")?;
    wait_until(&mut rt, |s| {
        s.jobs.is_empty()
            && s.data
                .histories
                .get(&first)
                .is_some_and(|h| h.messages.len() == 2)
    })?;
    rt.frame(0.);
    click(&mut rt, "copy-code-0")?;
    assert!(rt.state.pending.code.is_some());
    let second = store.thread(1, "Agent", None)?;
    let body = "Another";
    store.run(
        second,
        body,
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )?;
    rt.update(|s, _| s.reload());
    wait_until(&mut rt, |s| s.thread(second).is_some())?;
    rt.update(|s, tx| {
        if let Some(go) = s.neighbour(true) {
            s.act(go, tx);
        }
    });
    assert_eq!(rt.state.active.target.thread, Some(second));
    rt.update(|s, tx| {
        if let Some(go) = s.neighbour(false) {
            s.act(go, tx);
        }
    });
    assert_eq!(rt.state.active.target.thread, Some(first));
    Ok(())
}
