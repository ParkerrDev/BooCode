use super::{field, report, selected, usage, usage_file};
use crate::{MULTI_ACCOUNT, Profile, Result, Store};
use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;

/// One quota window of a linked `ChatGPT` account, as the usage page draws it.
#[derive(Default, Clone, Debug, PartialEq, Serialize)]
pub struct UsageWindow {
    pub label: String,
    pub used: f64,
    pub resets_at: Option<String>,
    pub minutes: Option<u64>,
}

/// An account with its last reading. Holds no tokens, ids or paths.
#[derive(Default, Clone, Debug, PartialEq, Serialize)]
pub struct UsageAccount {
    pub name: String,
    /// The provider's command, such as `claude`.
    pub command: String,
    /// Signed in with a login folder of its own, not the command line's.
    pub added: bool,
    pub enabled: bool,
    pub signed_in: bool,
    pub plan: Option<String>,
    pub status: String,
    pub windows: Vec<UsageWindow>,
    pub credits: Option<u64>,
    pub credit_expires: Option<String>,
}

fn plan(raw: &str) -> String {
    match raw {
        "prolite" => "Pro Lite".into(),
        "pro" => "Pro".into(),
        "plus" => "Plus".into(),
        "free" => "Free".into(),
        "team" => "Team".into(),
        "business" => "Business".into(),
        "enterprise" => "Enterprise".into(),
        "edu" => "Edu".into(),
        other => other.replace('_', " "),
    }
}

fn windows(data: &Value) -> Vec<UsageWindow> {
    let Some(rows) = data.get("limits").and_then(Value::as_array) else {
        return Vec::new();
    };
    rows.iter()
        .take(8)
        .filter_map(|row| {
            let used = row
                .get("percent")
                .and_then(Value::as_f64)
                .filter(|v| (0.0..=1.0).contains(v))?;
            Some(UsageWindow {
                label: field(row, "label").unwrap_or("Limit").into(),
                used: (used * 100.).round(),
                resets_at: field(row, "resetsAt").map(str::to_owned),
                minutes: row
                    .get("minutes")
                    .and_then(Value::as_u64)
                    .filter(|m| (1..=525_600).contains(m)),
            })
        })
        .collect()
}

/// Where each command keeps a login inside the folder it was given.
fn login_file(command: &str) -> &'static str {
    match command {
        "claude" => ".credentials.json",
        "opencode" => "opencode/auth.json",
        "agy" => ".gemini/antigravity-cli/antigravity-oauth-token",
        _ => "auth.json",
    }
}

fn account(profile: &Profile, enabled: bool) -> UsageAccount {
    let signed_in = profile
        .home
        .as_ref()
        .is_none_or(|home| home.join(login_file(&profile.command)).is_file());
    let mut view = UsageAccount {
        name: profile.name.clone(),
        command: profile.command.clone(),
        added: profile.home.is_some(),
        enabled,
        signed_in,
        plan: None,
        status: if signed_in {
            "No reading"
        } else {
            "Signed out"
        }
        .into(),
        windows: Vec::new(),
        credits: None,
        credit_expires: None,
    };
    let banked = super::banked::read(profile, OffsetDateTime::now_utc().unix_timestamp());
    if let Some((left, expires)) = banked.filter(|_| signed_in) {
        view.credits = Some(left);
        view.credit_expires = expires;
    }
    let Some(path) = usage_file(profile) else {
        return view;
    };
    let raw = if profile.home.is_some() {
        report(&path)
    } else {
        selected(&path, profile)
    };
    let reading = raw.and_then(|(data, modified)| usage(data, modified));
    match reading {
        Ok(mut reading) => {
            let data = std::mem::take(&mut reading.data);
            view.plan = field(&data, "tierLabel").map(plan);
            view.windows = windows(&data)
                .into_iter()
                .filter(|w| !reading.expired(w.resets_at.as_deref()))
                .collect();
            let credits = data.get("resetCredits");
            if let Some(credits) = credits {
                view.credits = credits.get("available").and_then(Value::as_u64);
                view.credit_expires = field(credits, "nextExpiresAt").map(str::to_owned);
            }
            if signed_in {
                view.status = "Current".into();
            }
        }
        Err(status) if signed_in => status.clone_into(&mut view.status),
        Err(_) => {}
    }
    view
}

impl Store {
    /// Every linked `ChatGPT` account with its last reading, hidden ones included.
    /// # Errors
    /// Returns configuration errors.
    pub fn codex_usage(&self) -> Result<Vec<UsageAccount>> {
        let enabled: Vec<String> = self.profiles()?.into_iter().map(|p| p.name).collect();
        Ok(self
            .configured()?
            .iter()
            .filter(|p| p.command == "codex" && p.home.is_some())
            .take(32)
            .map(|p| account(p, enabled.contains(&p.name)))
            .collect())
    }

    /// The accounts of every other provider that can hold more than one, the
    /// command line's own first and those turned off included.
    /// # Errors
    /// Returns configuration errors.
    pub fn other_usage(&self) -> Result<Vec<UsageAccount>> {
        let enabled: Vec<String> = self.profiles()?.into_iter().map(|p| p.name).collect();
        let all = self.configured()?;
        let mut list = Vec::new();
        for command in MULTI_ACCOUNT.into_iter().filter(|c| *c != "codex") {
            let of = |added: bool| {
                all.iter()
                    .filter(move |p| p.command == command && p.home.is_some() == added)
                    .take(32)
            };
            list.extend(
                of(false)
                    .chain(of(true))
                    .map(|p| account(p, enabled.contains(&p.name))),
            );
        }
        Ok(list)
    }

    /// A linked `ChatGPT` account by name, whether or not the picker shows it.
    /// # Errors
    /// Rejects names that are not linked `ChatGPT` accounts.
    pub(crate) fn linked_codex(&self, name: &str) -> Result<Profile> {
        self.configured()?
            .into_iter()
            .find(|p| p.name == name && p.command == "codex" && p.home.is_some())
            .ok_or_else(|| crate::Error::Invalid(format!("No linked ChatGPT account named {name}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_keep_only_valid_percentages_and_known_lengths() {
        let data = serde_json::json!({"limits":[
            {"label":"5h","percent":0.25,"minutes":300,"resetsAt":"2030-01-01T00:00:00Z"},
            {"label":"Weekly","percent":1.0,"minutes":10080},
            {"label":"Bad","percent":3.0},
            {"label":"Odd","percent":0.5,"minutes":0}
        ]});
        let rows = windows(&data);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows.first().map(|w| w.used), Some(25.));
        assert_eq!(rows.get(1).and_then(|w| w.minutes), Some(10080));
        assert_eq!(rows.get(2).and_then(|w| w.minutes), None);
        assert_eq!(plan("prolite"), "Pro Lite");
    }
}
