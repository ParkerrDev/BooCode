use super::{Profile, Store, builtins};
use crate::{Error, Result, check};
use serde_json::Value;
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)?
        .as_str()
        .map(str::trim)
        .filter(|v| !v.is_empty())
}

/// The folder with an account's login, inside the home folder.
pub(crate) fn login_folder(home: &Path, config: &Value) -> Result<PathBuf> {
    let raw = text(config, "shadowHomePath")
        .or_else(|| text(config, "homePath"))
        .unwrap_or("~/.codex");
    let dir = raw
        .strip_prefix("~/")
        .map_or_else(|| PathBuf::from(raw), |suffix| home.join(suffix));
    check(
        dir.is_absolute() && dir.is_dir(),
        "This T3 Code account's folder is unavailable",
    )?;
    let canonical = dir.canonicalize()?;
    check(
        canonical.starts_with(home) && canonical != home,
        "Choose an account folder inside your home directory",
    )?;
    Ok(canonical)
}

impl Store {
    pub(crate) fn codex_cache(&self, profile: &Profile) -> Option<PathBuf> {
        (profile.command == "codex")
            .then(|| self.usage_cache(profile))
            .flatten()
    }

    /// Link the effective account directories only. Never import commands or login data.
    /// # Errors
    /// Rejects ambiguous names, missing directories and invalid configuration.
    pub fn import_codex(&self) -> Result<Vec<String>> {
        let home = std::env::var_os("HOME").ok_or_else(|| Error::Invalid("Set HOME".into()))?;
        self.link_codex(&Path::new(&home).canonicalize()?, None)
    }

    /// All of them, or those with these identifiers.
    pub(crate) fn link_codex(&self, home: &Path, only: Option<&[&str]>) -> Result<Vec<String>> {
        let path = home.join(".t3/userdata/settings.json");
        let meta = path.symlink_metadata()?;
        check(
            meta.is_file() && meta.len() <= 4_194_304,
            "Invalid T3 settings",
        )?;
        let value: Value = serde_json::from_reader(File::open(path)?.take(4_194_305))?;
        let instances = value
            .get("providerInstances")
            .and_then(Value::as_object)
            .filter(|rows| rows.len() <= 256)
            .ok_or_else(|| Error::Invalid("No T3 provider list".into()))?;
        let base = builtins()
            .into_iter()
            .find(|p| p.command == "codex")
            .ok_or_else(|| Error::Invalid("Codex unavailable".into()))?;
        self.update_profiles(|profiles| {
            let mut linked = Vec::new();
            for (id, row) in instances {
                if text(row, "driver") != Some("codex")
                    || only.is_some_and(|ids| !ids.contains(&id.as_str()))
                    || row.get("enabled") != Some(&Value::Bool(true))
                {
                    continue;
                }
                let config = row.get("config").unwrap_or(&Value::Null);
                if text(config, "setupMode").is_some_and(|m| m != "existing") {
                    continue;
                }
                // One missing folder must not keep the others out.
                let Ok(path) = login_folder(home, config) else {
                    continue;
                };
                if let Some(existing) = profiles
                    .iter()
                    .find(|p| p.command == "codex" && p.home.as_ref() == Some(&path))
                {
                    if !linked.contains(&existing.name) {
                        linked.push(existing.name.clone());
                    }
                    continue;
                }
                let mut next = base.clone();
                next.home = Some(path);
                next.usage_file = self.codex_cache(&next);
                if id == "codex"
                    && let Some(original) = profiles.iter_mut().find(|p| **p == base)
                {
                    original.clone_from(&next);
                } else {
                    next.name = text(row, "displayName").unwrap_or(id).into();
                    profiles.push(next.clone());
                }
                linked.push(next.name);
            }
            check(!linked.is_empty(), "No enabled local Codex accounts in T3")?;
            Ok(linked)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn import_prefers_the_overlay_and_never_executes_imported_settings() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let home = root.path().canonicalize()?;
        let store = Store::at(home.join("app"))?;
        for folder in [".codex", "other", ".t3/userdata"] {
            std::fs::create_dir_all(home.join(folder))?;
        }
        let path = home.join(".t3/userdata/settings.json");
        std::fs::write(
            &path,
            r#"{"providerInstances":{
          "codex":{"driver":"codex","enabled":true,"config":{"homePath":"~/.codex"}},
          "second":{"driver":"codex","enabled":true,"displayName":"OpenAI (work)",
             "config":{"binaryPath":"unknown","shadowHomePath":"~/other","homePath":"~/.codex"}},
          "off":{"driver":"codex","enabled":false}}}"#,
        )?;
        assert_eq!(store.link_codex(&home, None)?, ["Codex", "OpenAI (work)"]);
        let saved = store.configured()?;
        store.link_codex(&home, None)?;
        assert_eq!(saved, store.configured()?);
        let work = store.profile("OpenAI (work)")?;
        assert_eq!(work.home, Some(home.join("other")));
        assert_eq!(work.command, "codex");
        assert_ne!(work.usage_file, store.profile("Codex")?.usage_file);
        std::fs::write(
            path,
            r#"{"providerInstances":{"bad":{"driver":"codex","enabled":true,"config":{"homePath":"/"}}}}"#,
        )?;
        assert!(store.link_codex(&home, None).is_err());
        assert_eq!(saved, store.configured()?);
        Ok(())
    }
}
