//! Usage resets Claude Code knows about. It writes down its last look at the
//! account's limits, and the resets that came with it. Reading that asks
//! nobody anything. Only Claude Code itself can use one.
use crate::{Profile, quota::time_until};
use serde::Deserialize;
use serde_json::Value;
use std::{fs::File, io::Read, path::PathBuf};

const LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Deserialize)]
struct Grant {
    #[serde(default)]
    resets_left: u64,
    ends_at: Option<String>,
    #[serde(default)]
    paused: bool,
}

/// How many resets are left, and when the first of them expires.
pub type Banked = (u64, Option<String>);

fn file(profile: &Profile) -> Option<PathBuf> {
    let folder = match &profile.home {
        Some(home) => home.clone(),
        None => std::env::var_os("HOME").map(PathBuf::from)?,
    };
    Some(folder.join(".claude.json"))
}

pub fn read(profile: &Profile, now: i64) -> Option<Banked> {
    if profile.command != "claude" {
        return None;
    }
    let mut raw = Vec::new();
    let file = File::open(file(profile)?).ok()?;
    file.take(LIMIT).read_to_end(&mut raw).ok()?;
    count(&serde_json::from_slice(&raw).ok()?, now)
}

fn count(saved: &Value, now: i64) -> Option<Banked> {
    let told = saved.pointer("/cachedUsageUtilization/utilization/cedar_ember")?;
    let grants = told.get("grants")?.as_array()?;
    let mut left = 0_u64;
    let mut first: Option<(i64, String)> = None;
    for grant in grants.iter().take(32) {
        let Ok(grant) = Grant::deserialize(grant) else {
            continue;
        };
        let ends = grant
            .ends_at
            .and_then(|at| Some((time_until(&at, now)?, at)));
        let Some(ends) = ends.filter(|_| !grant.paused && grant.resets_left > 0) else {
            continue;
        };
        left = left.saturating_add(grant.resets_left);
        first = Some(first.map_or_else(|| ends.clone(), |at| at.min(ends.clone())));
    }
    Some((left, first.map(|(_, at)| at)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_resets_that_can_still_be_used_count() {
        let saved = |grants: Value| {
            json!({"cachedUsageUtilization":{"fetchedAtMs":1,
                "utilization":{"cedar_ember":grants}}})
        };
        let grant = |left: u64, ends: &str, paused: bool| json!({"id":"a","label":"Reset","resets_left":left,"ends_at":ends,"paused":paused});
        let all = json!({"eligible":true,"grants":[
            grant(1, "2030-03-01T00:00:00Z", false),
            grant(2, "2030-02-01T00:00:00Z", false),
            grant(1, "2030-02-01T00:00:00Z", true),
            grant(0, "2030-02-01T00:00:00Z", false),
            grant(5, "2020-02-01T00:00:00Z", false),
            {"unknown":true},
        ]});
        assert_eq!(
            count(&saved(all), 1_800_000_000),
            Some((3, Some("2030-02-01T00:00:00Z".into())))
        );
        assert_eq!(count(&saved(json!({"grants":[]})), 0), Some((0, None)));
        assert_eq!(count(&saved(Value::Null), 0), None);
        assert_eq!(count(&json!({}), 0), None);
    }
}
