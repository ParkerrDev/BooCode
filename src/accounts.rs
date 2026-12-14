use crate::lock::Lock;
use crate::{Error, Provider, Result, Store, check};
use serde::{Deserialize, Serialize};
mod t3;
mod usage;
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
};
pub use usage::{UsageAccount, UsageWindow};
use usage::{summary, usage_file};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_account: Option<String>,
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
        ("Brainshell", "bs", vec!["--ask", "--quiet"]),
        ("ChatGPT", "tasto", vec!["tool", "chat", "ask"]),
    ]
    .into_iter()
    .map(|(name, cmd, args)| Profile {
        name: name.into(),
        command: cmd.into(),
        args: args.into_iter().map(String::from).collect(),
        home: None,
        usage_file: None,
        usage_account: None,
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

    /// Read local profiles, including disabled accounts, for the settings editor.
    /// # Errors
    /// Returns configuration or validation errors.
    pub fn configured(&self) -> Result<Vec<Profile>> {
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
        self.save_profile(None, profile)
    }

    /// Add a built-in account with its own private provider configuration directory.
    /// # Errors
    /// Rejects unsupported providers, duplicate names or a failed configuration write.
    pub fn create_account(&self, provider: &str, name: &str) -> Result<Profile> {
        let mut profile = builtins()
            .into_iter()
            .find(|p| p.name == provider && matches!(p.command.as_str(), "codex" | "claude"))
            .ok_or_else(|| Error::Invalid("Choose Codex or Claude".into()))?;
        let dir = tempfile::Builder::new()
            .prefix("account-")
            .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .tempdir_in(self.directory())?;
        profile.name = name.trim().into();
        profile.home = Some(dir.path().canonicalize()?);
        profile.usage_file = self.codex_cache(&profile);
        self.add_profile(profile.clone())?;
        let _ = dir.keep();
        Ok(profile)
    }
    /// Update a profile only if the existing definition matches the open form.
    /// # Errors
    /// Rejects stale edits, renamed accounts, duplicates and invalid definitions.
    pub fn save_profile(&self, previous: Option<&Profile>, profile: Profile) -> Result<()> {
        self.update_profiles(|list| {
            if let Some(before) = previous {
                check(
                    profile.name == before.name,
                    "Create a separate profile to change its name",
                )?;
                let entry = list.iter_mut().find(|p| *p == before).ok_or_else(|| {
                    Error::Invalid(
                        "Provider changed. Reopen settings to see the latest values.".into(),
                    )
                })?;
                *entry = profile;
            } else {
                list.push(profile);
            }
            Ok(())
        })
    }

    fn update_profiles<T>(&self, update: impl FnOnce(&mut Vec<Profile>) -> Result<T>) -> Result<T> {
        let path = self.directory().join("providers.json");
        let guard = fs::File::create(self.directory().join("providers.lock"))?;
        let _guard = Lock::acquire(guard).map_err(|e| Error::Invalid(e.to_string()))?;
        let mut list = self.configured()?;
        let result = update(&mut list)?;
        validate(&list)?;
        let mut tmp = tempfile::NamedTempFile::new_in(self.directory())?;
        let data = serde_json::to_vec_pretty(&list)?;
        check(data.len() <= 1_048_576, "Profiles exceed 1 MiB")?;
        tmp.write_all(&data)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path).map_err(|e| e.error)?;
        Ok(result)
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
            valid_name(&p.name) && names.insert(p.name.to_lowercase()),
            "Use a unique provider name of up to 48 characters",
        )?;
        check(
            !p.command.trim().is_empty()
                && p.command.len() <= 4096
                && !p.command.contains('\0')
                && p.args.len() <= 64
                && p.args.iter().all(|a| a.len() <= 4096 && !a.contains('\0')),
            "Check the provider command and arguments",
        )?;
        check(
            p.usage_file.as_ref().is_none_or(|path| path.is_absolute()),
            "Use an absolute usage file path",
        )?;
        check(
            p.usage_account.as_deref().is_none_or(usage::valid_id),
            "Use the exact collector account ID, up to 128 characters",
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
impl Profile {
    /// Run the exact configured command with a fixed sample in a temporary directory.
    /// # Errors
    /// Reports invalid configuration, failed execution, timeout and missing responses.
    pub fn test(&self) -> Result<()> {
        validate(std::slice::from_ref(self))?;
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let path = root
            .to_str()
            .ok_or_else(|| Error::Invalid("Temporary path needs UTF-8".into()))?;
        let req = crate::run::Request {
            link_pulls: false,
            lean: false,
            delegated: false,
            profile: self.clone(),
            roots: vec![path.to_owned()],
            text: "Reply with OK. Do not run tools or modify files.".into(),
            thread: 0,
            watch: None,
            files: None,
        };
        crate::provider::execute(&req, &std::sync::atomic::AtomicBool::new(false), |_| {})
            .map(|_| ())
    }
}

pub(crate) fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= 48
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || " ._()-".contains(c))
}
