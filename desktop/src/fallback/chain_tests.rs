use crate::{
    Studio,
    check::{click, open, wait_until},
    samples::sample_usage_state,
};
use anyhow::{Context, Result};
use omarchycode::{fallback::Mode, ladder::Strategy};
use rune::Runtime;

fn chain() -> Result<(tempfile::TempDir, Runtime<Studio>)> {
    let dir = tempfile::tempdir()?;
    let mut rt = open(&dir, (1420., 900.))?;
    rt.update(|s, tx| {
        s.setup(std::sync::Arc::new(|| {}));
        sample_usage_state(s);
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "pane-1/fallback")?;
    Ok((dir, rt))
}

fn pools(s: &Studio) -> Vec<String> {
    s.links().into_iter().map(|l| l.pool).collect()
}

#[test]
fn the_chain_opens_from_the_composer_and_switches_what_it_favors() -> Result<()> {
    let (_dir, mut rt) = chain()?;
    assert_eq!(rt.state.panel, Some(crate::Panel::Fallback));
    assert!(rt.find("fallback-panel").is_some());
    click(&mut rt, "fallback-strategy-smartest")?;
    assert_eq!(rt.state.strategy(), Strategy::Smartest);
    click(&mut rt, "chain-off")?;
    wait_until(&mut rt, |s| {
        s.data.fallback.settings.mode == Mode::Off && !s.busy()
    })?;
    assert!(rt.find("fallback-chain").is_none());
    click(&mut rt, "chain-automatic")?;
    wait_until(&mut rt, |s| {
        s.data.fallback.settings.mode == Mode::Automatic && !s.busy()
    })?;
    assert!(rt.find("fallback-chain").is_some());
    Ok(())
}

#[test]
fn dragging_a_provider_makes_the_order_the_users_own() -> Result<()> {
    let (_dir, mut rt) = chain()?;
    let before = pools(&rt.state);
    assert!(before.len() >= 3, "{before:?}");
    let (x, y) = rt.find("link-2-grip").context("grip")?;
    rt.pointer_down(x, y);
    rt.pointer_move(x, y - 30.);
    rt.pointer_move(x, y - 56.);
    rt.frame(0.);
    assert_eq!(pools(&rt.state), before, "nothing is saved while it moves");
    rt.pointer_up(x, y - 56.);
    wait_until(&mut rt, |s| {
        s.data.fallback.settings.mode == Mode::Manual && !s.busy()
    })?;
    let after = pools(&rt.state);
    assert_eq!(after.first(), before.first(), "the one in use stays first");
    assert_eq!(after.get(1), before.get(2));
    assert_eq!(after.get(2), before.get(1));
    Ok(())
}

/// The catalog is read again while a provider is held, which ranks them anew.
#[test]
fn a_reading_during_a_drag_does_not_change_what_is_dragged() -> Result<()> {
    let (_dir, mut rt) = chain()?;
    let before = pools(&rt.state);
    let (x, y) = rt.find("link-2-grip").context("grip")?;
    rt.pointer_down(x, y);
    rt.pointer_move(x, y - 30.);
    rt.pointer_move(x, y - 56.);
    rt.frame(0.);
    rt.state.selector.available.clear();
    rt.state.selector.defaults.clear();
    assert_eq!(pools(&rt.state), before, "the rows stay while one is held");
    rt.pointer_up(x, y - 56.);
    wait_until(&mut rt, |s| {
        s.data.fallback.settings.mode == Mode::Manual && !s.busy()
    })?;
    let after = pools(&rt.state);
    assert_eq!(after.get(1), before.get(2));
    assert_eq!(after.get(2), before.get(1));
    Ok(())
}

#[test]
fn a_provider_can_be_left_out_and_taken_back() -> Result<()> {
    let (_dir, mut rt) = chain()?;
    let pool = pools(&rt.state).get(1).cloned().context("a fallback")?;
    let key = format!("skip-{pool}");
    click(&mut rt, &key)?;
    wait_until(&mut rt, |s| s.skipped(&pool) && !s.busy())?;
    assert!(!rt.state.next_names().iter().flatten().any(|n| {
        let of = rt.state.pool_of(n);
        of.as_deref() == Some(pool.as_str())
    }));
    click(&mut rt, &key)?;
    wait_until(&mut rt, |s| !s.skipped(&pool) && !s.busy())
}
