use crate::lock::Lock;
use crate::{Error, Provider, Result, Store, check};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub home: Option<PathBuf>,
    #[serde(default)]
    pub usage_file: Option<PathBuf>,
}

fn builtins() -> Vec<Profile> {
    [
        (
            "Codex",
            "codex",
            vec![
                "exec",
                "--skip-git-repo-check",
                "--sandbox",
                "workspace-write",
                "-",
            ],
        ),
        ("Claude", "claude", vec!["-p"]),
        ("OpenCode", "opencode", vec!["run"]),
        ("Brainshell", "bs", vec!["--ask"]),
        ("ChatGPT", "omarchycode", vec!["tool", "chat", "ask"]),
    ]
    .into_iter()
    .map(|(name, cmd, args)| Profile {
        name: name.into(),
        command: cmd.into(),
        args: args.into_iter().map(String::from).collect(),
        home: None,
        usage_file: None,
    })
    .collect()
}

impl Store {
    /// Load the enabled local adapters.
    /// # Errors
    /// Rejects invalid profiles and ambiguous names.
    pub fn profiles(&self) -> Result<Vec<Profile>> {
        let mut profiles = self.configured()?;
        let db = self.db()?;
        let mut stmt = db.prepare("SELECT name FROM disabled LIMIT 4096")?;
        let disabled = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<std::collections::HashSet<String>>>()?;
        profiles.retain(|profile| !disabled.contains(&profile.name));
        Ok(profiles)
    }

    /// Set availability without discarding account configuration or history.
    /// # Errors
    /// Refuses unknown adapters and disabling the last provider.
    pub fn set_enabled(&self, name: &str, enabled: bool) -> Result<()> {
        self.write(|db| {
            check(
                self.configured()?.iter().any(|p| p.name == name),
                "Unknown provider",
            )?;
            if enabled {
                db.execute("DELETE FROM disabled WHERE name=?", [name])?;
            } else {
                check(
                    self.profiles()?.iter().any(|p| p.name != name),
                    "Leave at least one provider enabled",
                )?;
                db.execute("INSERT OR IGNORE INTO disabled(name) VALUES(?)", [name])?;
            }
            Ok(())
        })?;
        fs::write(self.directory().join("provider-change"), name)?;
        Ok(())
    }

    /// Local, non-secret paths for the shell plugin's change notifications.
    /// # Errors
    /// Fails if the provider configuration cannot be read.
    pub fn watched_files(&self) -> Result<Vec<PathBuf>> {
        let mut paths = vec![
            self.directory().join("providers.json"),
            self.directory().join("provider-change"),
        ];
        paths.extend(
            self.profiles()?
                .iter()
                .filter_map(usage_file)
                .filter(|p| p.is_absolute()),
        );
        paths.sort();
        paths.dedup();
        Ok(paths)
    }

    fn configured(&self) -> Result<Vec<Profile>> {
        let path = self.directory().join("providers.json");
        if !path.try_exists()? {
            return Ok(builtins());
        }
        let list: Vec<Profile> = serde_json::from_reader(fs::File::open(path)?.take(1_048_577))?;
        validate(&list)?;
        Ok(list)
    }
    /// Save a local provider profile, preserving all others.
    /// # Errors
    /// Fails for duplicate names, invalid profiles or filesystem errors.
    pub fn add_profile(&self, profile: Profile) -> Result<()> {
        let path = self.directory().join("providers.json");
        let guard = fs::File::create(self.directory().join("providers.lock"))?;
        let _guard = Lock::acquire(guard).map_err(|e| Error::Invalid(e.to_string()))?;
        let mut list = self.configured()?;
        list.push(profile);
        validate(&list)?;
        let mut tmp = tempfile::NamedTempFile::new_in(self.directory())?;
        let data = serde_json::to_vec_pretty(&list)?;
        check(data.len() <= 1_048_576, "Profiles exceed 1 MiB")?;
        tmp.write_all(&data)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
    pub(crate) fn profile(&self, name: &str) -> Result<Profile> {
        self.profiles()?
            .into_iter()
            .find(|p| p.name == name)
            .ok_or_else(|| Error::Invalid(format!("No enabled profile named {name}")))
    }
    /// Load reported usage only for enabled profiles.
    /// # Errors
    /// Returns configuration errors.
    pub fn providers(&self) -> Result<Vec<Provider>> {
        Ok(self.profiles()?.into_iter().map(summary).collect())
    }
}
fn validate(list: &[Profile]) -> Result<()> {
    check((1..=64).contains(&list.len()), "Use 1 to 64 providers")?;
    let mut names = std::collections::HashSet::new();
    for p in list {
        check(
            !p.name.trim().is_empty()
                && p.name.len() <= 48
                && p.name
                    .chars()
                    .all(|c| c.is_alphanumeric() || " ._-".contains(c))
                && names.insert(p.name.to_lowercase()),
            "Use a unique provider name of up to 48 characters",
        )?;
        check(
            !p.command.trim().is_empty()
                && p.command.len() <= 4096
                && p.args.len() <= 64
                && p.args.iter().all(|a| a.len() <= 4096),
            "Check the provider command and arguments",
        )?;
        if let Some(home) = &p.home {
            check(
                home.is_absolute() && matches!(p.command.as_str(), "claude" | "codex" | "grok"),
                "Use an absolute account home for Codex, Claude or Grok",
            )?;
        }
    }
    Ok(())
}
fn usage_file(profile: &Profile) -> Option<PathBuf> {
    if let Some(path) = &profile.usage_file {
        return Some(path.clone());
    }
    if profile.home.is_some()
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
fn usage(path: &Path) -> Option<Value> {
    let file = fs::File::open(path).ok()?;
    if file
        .metadata()
        .ok()?
        .modified()
        .ok()?
        .elapsed()
        .ok()?
        .as_secs()
        > 3600
    {
        return None;
    }
    let data: Value = serde_json::from_reader(file.take(262_144)).ok()?;
    if data.get("ready") == Some(&Value::Bool(false))
        || data.get("limitsStale") == Some(&Value::Bool(true))
    {
        return None;
    }
    Some(data)
}
fn field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)?
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 64 && !s.chars().any(char::is_control))
}
fn summary(profile: Profile) -> Provider {
    let data = usage_file(&profile)
        .and_then(|p| usage(&p))
        .unwrap_or_default();
    let mut usage = Vec::new();
    let mut peak: Option<f64> = None;
    let mut resets = Vec::new();
    if let Some(limits) = data.get("limits").and_then(Value::as_array) {
        for limit in limits.iter().take(12) {
            let label = field(limit, "label").unwrap_or("Limit");
            if let Some(percent) = limit
                .get("percent")
                .and_then(Value::as_f64)
                .filter(|p| (0.0..=1.0).contains(p))
            {
                peak = Some(peak.unwrap_or_default().max((percent * 100.0).round()));
                usage.push(format!("{label} {:.0}% used", percent * 100.0));
            }
            if let Some(at) = field(limit, "resetsAt") {
                resets.push(format!("{label} {at}"));
            }
        }
    }
    if let Some(credits) = data.get("resetCredits")
        && let Some(n) = credits.get("available").and_then(Value::as_u64)
    {
        resets.insert(0, format!("Free resets: {n}"));
        if let Some(at) = field(credits, "nextExpiresAt") {
            resets.push(format!("Next expiry {at}"));
        }
    }
    Provider {
        peak,
        name: profile.name,
        usage: (!usage.is_empty()).then(|| usage.join(" · ")),
        reset: (!resets.is_empty()).then(|| resets.join(" · ")),
    }
}
