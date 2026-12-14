mod t3;
use crate::{Error, Profile, Result, Store, check};
use rusqlite::{OptionalExtension, params};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Default)]
pub struct PlanReport {
    pub accounts: BTreeMap<String, PlanUsage>,
    pub period: Option<String>,
    pub retrieved: Option<String>,
    pub warning: Option<String>,
}

#[derive(Clone, Default)]
pub struct PlanUsage {
    pub tier: Option<String>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub api_usd: Option<f64>,
    pub warning: Option<&'static str>,
    pub monthly_cents: Option<u32>,
    months: f64,
    identity: String,
}

impl PlanUsage {
    #[must_use]
    pub fn period_fee_usd(&self) -> Option<f64> {
        (self.months > 0.).then_some(f64::from(self.monthly_cents?) * self.months / 100.)
    }

    #[must_use]
    pub fn net_usd(&self) -> Option<f64> {
        Some(self.api_usd? - self.period_fee_usd()?)
    }
}

fn tiers(store: &Store) -> Result<BTreeMap<String, String>> {
    Ok(store
        .usage_panel()?
        .get("profiles")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .take(64)
        .filter_map(|p| {
            Some((
                p.get("name")?.as_str()?.to_owned(),
                p.get("tier")?.as_str()?.to_owned(),
            ))
        })
        .collect())
}

fn identity(profile: &Profile, tier: Option<&str>) -> Result<String> {
    let bytes = serde_json::to_vec(&(profile, tier))?;
    Ok(blake3::hash(&bytes).to_hex().to_string())
}

impl Store {
    /// Use only the local, aggregated T3 usage cache for historical comparisons.
    /// # Errors
    /// Returns configuration and local database errors. Missing summary data
    /// remains separate so the other tabs can still compare models.
    pub fn plan_report(&self, home: &Path) -> Result<PlanReport> {
        let profiles = self.profiles()?;
        let mut tiers = tiers(self)?;
        let db = self.db()?;
        let mut read = db.prepare("SELECT cents FROM plan_fees WHERE identity=?")?;
        let mut report = PlanReport::default();
        for p in profiles.iter().take(64) {
            let tier = tiers.remove(&p.name);
            let identity = identity(p, tier.as_deref())?;
            let monthly_cents = read.query_row([&identity], |row| row.get(0)).optional()?;
            report.accounts.insert(
                p.name.clone(),
                PlanUsage {
                    tier,
                    monthly_cents,
                    identity,
                    ..PlanUsage::default()
                },
            );
        }
        let configured = self.configured()?;
        if let Err(error) = t3::load(&mut report, &configured, home) {
            report.warning = Some(error.to_owned());
        }
        Ok(report)
    }

    /// Store the recurring amount paid after discounts. An empty field clears it.
    /// # Errors
    /// Rejects malformed amounts and stale edits after plan or profile changes.
    pub fn set_plan_fee(&self, name: &str, before: &PlanUsage, amount: &str) -> Result<()> {
        let cents = parse_fee(amount)?;
        let profile = self.profile(name)?;
        let current = identity(&profile, tiers(self)?.get(name).map(String::as_str))?;
        check(
            current == before.identity,
            "The plan changed. Reopen Plans.",
        )?;
        self.write(|db| {
            let old: Option<u32> = db.query_row(
                "SELECT cents FROM plan_fees WHERE identity=?", [&current], |r| r.get(0)
            ).optional()?;
            check(old == before.monthly_cents, "The fee changed. Reopen Plans.")?;
            if let Some(value) = cents {
                db.execute(
                    "INSERT INTO plan_fees VALUES(?,?) ON CONFLICT(identity) DO UPDATE SET cents=excluded.cents",
                    params![current,value],
                )?;
            } else {
                db.execute("DELETE FROM plan_fees WHERE identity=?", [current])?;
            }
            Ok(())
        })
    }
}

fn parse_fee(amount: &str) -> Result<Option<u32>> {
    let amount = amount.trim();
    if amount.is_empty() {
        return Ok(None);
    }
    let value = amount.strip_prefix('$').unwrap_or(amount);
    let (units, fraction) = value.split_once('.').unwrap_or((value, ""));
    let invalid = || Error::Invalid("Enter a monthly USD amount, such as 19.99.".into());
    if units.is_empty()
        || units.len() > 6
        || fraction.len() > 2
        || !units
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return Err(invalid());
    }
    format!("{units}{fraction:0<2}")
        .parse::<u32>()
        .map(Some)
        .map_err(|_| invalid())
}

#[cfg(test)]
mod tests;
