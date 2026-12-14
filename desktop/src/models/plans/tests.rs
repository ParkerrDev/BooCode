use crate::{
    Store,
    check::{click, open},
    tests::pump_until,
};
use anyhow::{Context, Result};
use std::sync::Arc;

#[test]
fn fee_editor_preserves_the_prompt_and_ranks_after_subsidies() -> Result<()> {
    let dir = tempfile::tempdir()?;
    crate::samples::plan_cache(dir.path())?;
    let store = Store::at(dir.path())?;
    let mut rt = open(&dir, (1120., 760.))?;
    rt.update(|s, _| s.setup(Arc::new(|| {})));
    rt.paste("Unsent question");
    rt.frame(0.);
    click(&mut rt, "models")?;
    click(&mut rt, "model-plans")?;
    pump_until(&mut rt, |s| !s.selector.plans.loading)?;
    click(&mut rt, "plans-usage")?;
    click(&mut rt, "plans-net")?;
    for (account, amount) in [("Large", "30.50"), ("Small", "3.50")] {
        click(&mut rt, &format!("plan-fee-{account}"))?;
        click(&mut rt, "plan-amount")?;
        rt.paste(amount);
        rt.frame(0.);
        click(&mut rt, "plan-save")?;
        pump_until(&mut rt, |s| !s.selector.plans.loading)?;
        assert!(rt.state.selector.plans.error.is_none());
    }
    rt.update(|_, tx| tx.settle());
    rt.frame(1.);
    let small = rt.find("plan-fee-Small").context("first")?.1;
    let large = rt.find("plan-fee-Large").context("second")?.1;
    assert!(small < large);
    let report = Store::at(dir.path())?.plan_report(dir.path())?;
    let plan = report.accounts.get("Small").context("stored fee")?;
    assert!((plan.net_usd().context("price")? - 16.5).abs() < 0.0001);
    click(&mut rt, "show-models")?;
    assert_eq!(rt.state.active.draft.text, "Unsent question");
    assert!(store.snapshot()?.threads.is_empty());
    Ok(())
}
