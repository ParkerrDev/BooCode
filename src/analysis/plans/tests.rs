use super::*;
use anyhow::Context;
use serde_json::{Value, json};
use std::fs;

fn prepared(home: &Path, second: bool) -> anyhow::Result<Store> {
    fs::create_dir_all(home.join(".t3/userdata"))?;
    fs::create_dir_all(home.join("one/sessions"))?;
    let mut profiles = vec![json!({"name":"One","command":"codex","home":home.join("one")})];
    if second {
        fs::create_dir(home.join("two"))?;
        std::os::unix::fs::symlink(home.join("one/sessions"), home.join("two/sessions"))?;
        profiles.push(json!({"name":"Two","command":"codex","home":home.join("two")}));
    }
    fs::write(home.join("providers.json"), serde_json::to_vec(&profiles)?)?;
    Ok(Store::at(home)?)
}

fn sample(home: &Path) -> anyhow::Result<Value> {
    let path = home.join("one/sessions").canonicalize()?;
    Ok(json!({
        "contractVersion":6, "readAt":"2024-03-01T01:02:03Z",
        "sinceDay":"2024-02-01", "untilDay":"2024-02-29","timeZone":"UTC",
        "sources":[{"fingerprint":{"provider":"codex","resolvedHomePath":path},
            "status":"ok","malformedRecords":0,"refreshing":false}],
        "buckets":[{"provider":"codex","sourcePath":path,"day":"2024-02-15",
            "totals":{"uncachedInputTokens":10,"cachedInputTokens":40,
                "cacheCreationTokens":5,"outputTokens":60,"reasoningTokens":25},
            "costUsd":27.5,"cacheSavingsUsd":10,"costSource":"modelPriced","unpricedRecords":0}]
    }))
}

fn save(home: &Path, list: Vec<Value>) -> anyhow::Result<()> {
    let entries = list
        .into_iter()
        .map(|summary| json!({"summary":summary}))
        .collect::<Vec<_>>();
    let cache = json!({"version":1,"contractVersion":6,"entries":entries});
    fs::write(
        home.join(".t3/userdata/usage-summary-cache-v1.json"),
        serde_json::to_vec(&cache)?,
    )?;
    Ok(())
}

#[test]
fn most_recent_whole_report_uses_actual_token_categories_and_monthly_fee() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let home = dir.path();
    let store = prepared(home, false)?;
    let current = sample(home)?;
    let mut old = current.clone();
    *old.get_mut("readAt").context("time")? = json!("2024-03-01T00:01:01Z");
    let mut filtered = current.clone();
    *filtered.get_mut("readAt").context("time")? = json!("2024-03-01T01:02:20Z");
    filtered
        .as_object_mut()
        .context("row")?
        .insert("modelFilter".into(), json!({"include":[]}));
    save(home, vec![current, filtered, old])?;
    let report = store.plan_report(home)?;
    let account = report.accounts.get("One").context("account")?;
    assert_eq!(report.retrieved.as_deref(), Some("2024-03-01T01:02:03Z"));
    assert_eq!((account.input_tokens, account.output_tokens), (55, 60));
    assert_eq!(account.api_usd, Some(27.5));
    assert_eq!(account.net_usd(), None);
    store.set_plan_fee("One", account, "$29.9")?;
    assert!(store.set_plan_fee("One", account, "0").is_err());
    let report = Store::at(home)?.plan_report(home)?;
    let paid = report.accounts.get("One").context("stored fee")?;
    assert_eq!(paid.monthly_cents, Some(2990));
    assert!((paid.net_usd().context("net")? + 2.4).abs() < 0.00001);
    store.set_plan_fee("One", paid, "")?;
    assert!(
        store
            .plan_report(home)?
            .accounts
            .get("One")
            .context("cleared")?
            .net_usd()
            .is_none()
    );
    Ok(())
}

#[test]
fn fees_are_exact_and_bound_to_configuration_across_unequal_months() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let home = dir.path();
    let store = prepared(home, false)?;
    let mut row = sample(home)?;
    *row.get_mut("sinceDay").context("start")? = json!("2024-01-31");
    save(home, vec![row])?;
    let mut report = store.plan_report(home)?;
    let initial = report.accounts.remove("One").context("plan")?;
    for invalid in ["-1", "1,25", "1.234", "1e2", "NaN", "$", "9999999"] {
        assert!(
            store.set_plan_fee("One", &initial, invalid).is_err(),
            "{invalid}"
        );
    }
    store.set_plan_fee("One", &initial, "31")?;
    let paid = store
        .plan_report(home)?
        .accounts
        .remove("One")
        .context("paid")?;
    assert!((paid.period_fee_usd().context("proration")? - 32.).abs() < 0.00001);
    fs::write(
        home.join("providers.json"),
        serde_json::to_vec(&json!([
            {"name":"One","command":"codex","args":["--new"],"home":home.join("one")}
        ]))?,
    )?;
    assert!(store.set_plan_fee("One", &paid, "0").is_err());
    let changed = store
        .plan_report(home)?
        .accounts
        .remove("One")
        .context("changed")?;
    assert_eq!(changed.monthly_cents, None);
    store.set_plan_fee("One", &changed, "0")?;
    let free = store
        .plan_report(home)?
        .accounts
        .remove("One")
        .context("free")?;
    assert_eq!(free.net_usd(), Some(27.5));
    Ok(())
}

#[test]
fn shared_roots_never_charge_a_single_profile_even_if_other_is_disabled() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let home = dir.path();
    let store = prepared(home, true)?;
    save(home, vec![sample(home)?])?;
    for disabled in [false, true] {
        store.set_enabled("Two", !disabled)?;
        let report = store.plan_report(home)?;
        assert!(report.accounts.contains_key("One"));
        for plan in report.accounts.values() {
            assert_eq!(plan.warning, Some("Shared T3 folder"));
            assert_eq!(plan.api_usd, None);
        }
    }
    Ok(())
}

#[test]
fn missing_stale_malformed_and_unpriced_reports_do_not_become_zeros() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let home = dir.path();
    let store = prepared(home, false)?;
    assert!(store.plan_report(home)?.warning.is_some());
    for (path, value) in [
        ("/sources/0/status", json!("partial")),
        ("/sources/0/refreshing", json!(true)),
        ("/buckets/0/unpricedRecords", json!(1)),
        ("/buckets/0/sourcePath", json!("/another")),
        ("/buckets/0/costSource", json!("providerReported")),
        ("/buckets/0/totals/cachedInputTokens", json!(u64::MAX)),
        ("/untilDay", json!("2024-02-31")),
    ] {
        let mut row = sample(home)?;
        *row.pointer_mut(path).context("sample")? = value;
        save(home, vec![row])?;
        let report = store.plan_report(home)?;
        let plan = report.accounts.get("One").context("plan")?;
        assert!(report.warning.is_some() || plan.warning.is_some(), "{path}");
        assert_eq!(plan.api_usd, None);
    }
    Ok(())
}
