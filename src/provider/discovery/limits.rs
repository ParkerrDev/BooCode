use super::{Client, Duration, invalid, timeout};
use crate::{Result, Store, check};
use serde_json::{Value, json};
use std::io::Write;

fn stamp(raw: &Value) -> Option<String> {
    time::OffsetDateTime::from_unix_timestamp(raw.as_i64()?)
        .ok()?
        .format(&time::format_description::well_known::Rfc3339)
        .ok()
}

fn reading(response: &Value) -> Result<Value> {
    let limits = response
        .get("rateLimits")
        .filter(|l| l.is_object())
        .ok_or_else(|| invalid("No Codex rate limits reported"))?;
    let mut windows = vec![];
    for (key, default) in [("primary", "Session"), ("secondary", "Weekly")] {
        let Some(window) = limits.get(key).filter(|v| v.is_object()) else {
            continue;
        };
        let Some(percent) = window
            .get("usedPercent")
            .and_then(Value::as_f64)
            .filter(|n| (0.0..=100.).contains(n))
        else {
            continue;
        };
        let label = match window.get("windowDurationMins").and_then(Value::as_u64) {
            Some(300) => "5h".into(),
            Some(10080) => "Weekly".into(),
            Some(n) if n > 0 => format!("{n} min"),
            _ => default.to_owned(),
        };
        let reset = window.get("resetsAt").and_then(stamp);
        let minutes = window
            .get("windowDurationMins")
            .and_then(Value::as_u64)
            .filter(|m| (1..=525_600).contains(m));
        windows
            .push(json!({"label":label,"percent":percent/100.,"resetsAt":reset,"minutes":minutes}));
    }
    let tier = limits
        .get("planType")
        .and_then(Value::as_str)
        .filter(|s| s.len() <= 48 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    let credits = response
        .pointer("/rateLimitResetCredits/availableCount")
        .and_then(Value::as_u64);
    check(
        !windows.is_empty() || credits.is_some(),
        "Codex reported no usable quota windows",
    )?;
    let expires = next_expiry(response);
    Ok(json!({"tierLabel":tier,"limits":windows,
        "resetCredits":{"available":credits,"nextExpiresAt":expires}}))
}

/// The soonest expiry among available credits. Credit ids never leave this function.
fn next_expiry(response: &Value) -> Option<String> {
    response
        .pointer("/rateLimitResetCredits/credits")?
        .as_array()?
        .iter()
        .take(128)
        .filter(|c| c.get("status").and_then(Value::as_str) == Some("available"))
        .filter_map(|c| c.get("expiresAt").and_then(Value::as_i64))
        .min()
        .and_then(|at| stamp(&json!(at)))
}

impl Store {
    /// Refresh one linked Codex profile. Save only the display fields of the quota response.
    /// # Errors
    /// Fails for external collectors, an unbound account or an unavailable provider.
    pub fn refresh_codex_usage(&self, name: &str) -> Result<String> {
        let profile = self.linked_codex(name)?;
        let file = self
            .codex_cache(&profile)
            .ok_or_else(|| invalid("Choose a linked Codex account"))?;
        check(
            profile.usage_file.as_ref() == Some(&file),
            "This account uses a separate usage collector",
        )?;
        let data = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(async {
                timeout(Duration::from_secs(20), async {
                    let mut client = Client::start(&profile).await?;
                    let reply = client
                        .request(2, "account/rateLimits/read", json!({}))
                        .await;
                    client.close().await;
                    reading(&reply?)
                })
                .await
                .map_err(|_| invalid("Timed out checking Codex usage"))?
            })?;
        let mut temp = tempfile::NamedTempFile::new_in(self.directory())?;
        temp.write_all(&serde_json::to_vec(&data)?)?;
        temp.persist(file).map_err(|e| e.error)?;
        Ok(name.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_quota_fields_are_cached() -> Result<()> {
        let data = reading(
            &json!({"rateLimits":{"primary":{"usedPercent":42,"windowDurationMins":300,
            "resetsAt":1_800_000_000},"secondary":{"usedPercent":112},"planType":"pro"},
            "rateLimitResetCredits":{"availableCount":2,"credits":[{"id":"private"}]}}),
        )?;
        assert_eq!(data.pointer("/limits/0/percent"), Some(&json!(0.42)));
        assert_eq!(
            data.pointer("/limits/0/resetsAt"),
            Some(&json!("2027-01-15T08:00:00Z"))
        );
        assert!(data.pointer("/limits/1").is_none());
        assert!(!data.to_string().contains("private"));
        Ok(())
    }
}
