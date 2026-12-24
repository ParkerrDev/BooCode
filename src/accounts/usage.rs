mod banked;
mod codex;
mod panel;
use super::Profile;
use crate::{Error, Provider, ProviderLimit, Result};
pub use codex::{UsageAccount, UsageWindow};
use serde_json::Value;
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};

type Report<T> = std::result::Result<T, &'static str>;

pub(super) fn usage_file(profile: &Profile) -> Option<PathBuf> {
    if let Some(path) = &profile.usage_file {
        return Some(path.clone());
    }
    if (profile.home.is_some() && profile.usage_account.is_none())
        || !profile
            .command
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return None;
    }
    let state = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(
        state
            .join("omarchy/agents/usage")
            .join(format!("{}.json", profile.command)),
    )
}
struct Reading {
    data: Value,
    until: u64,
    now: u64,
}

fn report(path: &Path) -> Report<(Value, u64)> {
    use std::time::UNIX_EPOCH;
    if !fs::metadata(path).map_err(|_| "No reading")?.is_file() {
        return Err("Invalid reading");
    }
    let file = fs::File::open(path).map_err(|_| "No reading")?;
    let meta = file.metadata().map_err(|_| "Unavailable")?;
    if !meta.is_file() || meta.len() > 262_144 {
        return Err("Invalid reading");
    }
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .ok_or("Unavailable")?
        .as_secs();
    let data: Value = serde_json::from_reader(file.take(262_144)).map_err(|_| "Invalid reading")?;
    if !data.is_object() {
        return Err("Invalid reading");
    }
    Ok((data, modified))
}

pub(super) fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.trim() == id && !id.chars().any(char::is_control)
}

fn accounts(data: &Value) -> Report<&[Value]> {
    let Some(value) = data.get("accounts") else {
        return Ok(&[]);
    };
    let list = value
        .as_array()
        .filter(|a| a.len() <= 64)
        .ok_or("Invalid reading")?;
    let mut ids = std::collections::HashSet::new();
    for entry in list {
        let id = entry
            .get("id")
            .and_then(Value::as_str)
            .ok_or("Invalid reading")?;
        if !valid_id(id) || !ids.insert(id) {
            return Err("Invalid reading");
        }
    }
    Ok(list)
}

impl Profile {
    /// List the IDs offered by this profile's local usage collector.
    /// # Errors
    /// Rejects missing, malformed or ambiguous account records.
    pub fn usage_accounts(&self) -> Result<Vec<String>> {
        let path = usage_file(self).ok_or_else(|| Error::Invalid("Unsupported".into()))?;
        let (data, _) = report(&path).map_err(|msg| Error::Invalid(msg.into()))?;
        let entries = accounts(&data).map_err(|msg| Error::Invalid(msg.into()))?;
        Ok(entries
            .iter()
            .filter_map(|row| row.get("id")?.as_str().map(str::to_owned))
            .collect())
    }
}

fn subscription(mut data: Value, profile: &Profile) -> Report<Value> {
    let entries = accounts(&data)?;
    let picked = if let Some(id) = profile.usage_account.as_deref() {
        entries
            .iter()
            .position(|row| row.get("id").and_then(Value::as_str) == Some(id))
            .ok_or("Account unavailable")?
    } else if entries.is_empty() {
        return Ok(data);
    } else if profile.home.is_some() {
        return Err("Select an account");
    } else {
        let mut active = entries
            .iter()
            .enumerate()
            .filter(|(_, row)| row.get("active") == Some(&Value::Bool(true)));
        let (index, _) = active.next().ok_or("Account unavailable")?;
        if active.next().is_some() {
            return Err("Invalid reading");
        }
        index
    };
    data.get_mut("accounts")
        .and_then(|list| list.get_mut(picked))
        .map(Value::take)
        .ok_or("Invalid reading")
}

fn selected(path: &Path, profile: &Profile) -> Report<(Value, u64)> {
    let (raw, modified) = report(path)?;
    if raw.get("offline") == Some(&Value::Bool(true)) {
        return Err("Offline");
    }
    if profile.usage_account.is_none() && raw.get("ready") == Some(&Value::Bool(false)) {
        return Err("Not connected");
    }
    Ok((subscription(raw, profile)?, modified))
}

fn usage(data: Value, modified: u64) -> Report<Reading> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "Unavailable")?
        .as_secs();
    if data.get("offline") == Some(&Value::Bool(true)) {
        return Err("Offline");
    }
    if data.get("ready") == Some(&Value::Bool(false)) {
        return Err("Not connected");
    }
    let stamp = data
        .get("limitsFetchedAt")
        .or_else(|| data.get("fetchedAt"))
        .and_then(Value::as_u64)
        .filter(|v| *v > 0)
        .map_or(modified, |v| v / 1000);
    let until = stamp.min(modified).saturating_add(3600);
    if data.get("stale") == Some(&Value::Bool(true))
        || data.get("limitsStale") == Some(&Value::Bool(true))
        || until <= now
        || stamp > now.saturating_add(60)
        || modified > now.saturating_add(60)
    {
        return Err("Stale");
    }
    Ok(Reading { data, until, now })
}

impl Reading {
    fn expired(&mut self, value: Option<&str>) -> bool {
        let Some(stamp) = value.and_then(|s| {
            time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339).ok()
        }) else {
            return false;
        };
        let end = u64::try_from(stamp.unix_timestamp()).unwrap_or_default();
        if end <= self.now {
            return true;
        }
        self.until = self.until.min(end);
        false
    }
}
/// The parts of a collector's record this app draws. The account's address and
/// everything about past sessions stay out of the saved copy.
pub(super) fn display_fields(data: &Value) -> Value {
    let keys = [
        "ready",
        "offline",
        "tierLabel",
        "limits",
        "limitsStale",
        "limitsFetchedAt",
        "resetCredits",
    ];
    Value::Object(
        keys.into_iter()
            .filter_map(|key| Some((key.to_owned(), data.get(key)?.clone())))
            .collect(),
    )
}
fn field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)?
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 64 && !s.chars().any(char::is_control))
}
pub(super) fn summary(profile: Profile) -> Provider {
    let reading = usage_file(&profile)
        .ok_or("Unsupported")
        .and_then(|p| selected(&p, &profile));
    summarize(profile.name, reading)
}

fn summarize(name: String, input: Report<(Value, u64)>) -> Provider {
    let reading = input.and_then(|(data, modified)| usage(data, modified));
    match reading {
        Ok(report) => report.summary(name),
        Err(status) => Provider {
            limits: Vec::new(),
            name,
            usage_status: status.into(),
            peak: None,
            usage: None,
            reset: None,
            valid_until: None,
        },
    }
}

impl Reading {
    fn add_credits(
        &mut self,
        data: &Value,
        windows: &mut Vec<ProviderLimit>,
        resets: &mut Vec<String>,
    ) -> bool {
        if let Some(credits) = data.get("resetCredits")
            && let Some(n) = credits.get("available").and_then(Value::as_u64)
        {
            let expires = field(credits, "nextExpiresAt");
            if self.expired(expires) {
                return true;
            }
            resets.insert(0, format!("Free resets: {n}"));
            windows.push(ProviderLimit {
                label: if n == 1 {
                    "1 free reset".into()
                } else {
                    format!("{n} free resets")
                },
                credit: true,
                used: None,
                resets_at: expires.map(str::to_owned),
            });
            if let Some(at) = expires {
                resets.push(format!("Next expiry {at}"));
            }
        }
        false
    }
    fn summary(mut self, name: String) -> Provider {
        let data = std::mem::take(&mut self.data);
        let mut usage = Vec::new();
        let mut peak: Option<f64> = None;
        let mut resets = Vec::new();
        let mut windows = Vec::new();
        let mut stale = false;
        if let Some(limits) = data.get("limits").and_then(Value::as_array) {
            for limit in limits.iter().take(12) {
                let label = field(limit, "label").unwrap_or("Limit");
                let reset = field(limit, "resetsAt");
                if self.expired(reset) {
                    stale = true;
                    continue;
                }
                let used = limit
                    .get("percent")
                    .and_then(Value::as_f64)
                    .filter(|v| (0.0..=1.0).contains(v))
                    .map(|v| (v * 100.).round());
                if used.is_some() || reset.is_some() {
                    windows.push(ProviderLimit {
                        label: label.into(),
                        credit: false,
                        used,
                        resets_at: reset.map(str::to_string),
                    });
                }
                if let Some(used) = used {
                    peak = Some(peak.unwrap_or_default().max(used));
                    usage.push(format!("{label} {used:.0}% used, {:.0}% left", 100. - used));
                }
                if let Some(at) = reset {
                    resets.push(format!("{label} {at}"));
                }
            }
        }
        stale |= self.add_credits(&data, &mut windows, &mut resets);
        let status = if !usage.is_empty() {
            "Current"
        } else if stale {
            "Stale"
        } else {
            "No limits reported"
        };
        Provider {
            name,
            limits: windows,
            peak,
            usage_status: status.into(),
            valid_until: (peak.is_some() || !resets.is_empty()).then_some(self.until),
            usage: (!usage.is_empty()).then(|| usage.join(" · ")),
            reset: (!resets.is_empty()).then(|| resets.join(" · ")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Reading;

    #[test]
    fn desktop_limits_keep_resets_with_the_right_window_and_drop_expired_rows() {
        let report = Reading {
            now: 100,
            until: 300,
            data: serde_json::json!({
                "limits":[
                    {"label":"old","percent":1,"resetsAt":"1970-01-01T00:00:59Z"},
                    {"label":"daily","percent":0.27,"resetsAt":"1970-01-01T00:03:30Z"},
                    {"label":"weekly","percent":0.42}
                ],
                "resetCredits":{"available":1,"nextExpiresAt":"1970-01-01T00:02:00Z"}
            }),
        }
        .summary("test".into());
        let labels = report
            .limits
            .iter()
            .map(|r| r.label.as_str())
            .collect::<Vec<_>>();
        assert_eq!(labels, ["daily", "weekly", "1 free reset"]);
        assert_eq!(report.valid_until, Some(120));
        assert!(
            report
                .limits
                .first()
                .is_some_and(|row| row.resets_at.as_deref() == Some("1970-01-01T00:03:30Z"))
        );
        assert!(
            report
                .limits
                .last()
                .is_some_and(|row| row.credit && row.used.is_none())
        );
    }
}
