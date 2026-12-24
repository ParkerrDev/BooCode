//! A second sign-in for a provider: each added account keeps its login in its
//! own folder, and every command run for it is pointed there.
use super::{Profile, Store, builtins};
use crate::{Error, Result, check};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

/// The providers whose command line can hold more than one account.
pub const MULTI_ACCOUNT: [&str; 5] = ["codex", "claude", "agy", "opencode", "grok"];

/// Keys that would sign every account in as the same one.
const SHARED_KEYS: [&str; 10] = [
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "XAI_API_KEY",
    "CODEX_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "OPENCODE_API_KEY",
    "GEMINI_HOME",
];

/// What stays shared with the user's own home when Antigravity gets a private
/// one. It reads its login under `HOME` and nowhere else, so an agent would
/// otherwise lose the user's git, ssh and tool settings.
const SHARED_ENTRIES: [&str; 16] = [
    ".gitconfig",
    ".git-credentials",
    ".ssh",
    ".gnupg",
    ".config",
    ".local",
    ".cache",
    ".cargo",
    ".rustup",
    ".npmrc",
    ".npm",
    ".bun",
    ".nvm",
    ".profile",
    ".bashrc",
    ".zshrc",
];
/// Instructions and tools the user set up for Antigravity itself.
const SHARED_RULES: [&str; 3] = [
    ".gemini/GEMINI.md",
    ".gemini/AGENTS.md",
    ".gemini/config/mcp_config.json",
];

fn user_home() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| Error::Invalid("Set HOME".into()))
}

/// Points at the user's own files from a private home. What is there stays.
fn share(real: &Path, home: &Path) -> Result<()> {
    for entry in SHARED_ENTRIES.iter().chain(&SHARED_RULES) {
        let (from, to) = (real.join(entry), home.join(entry));
        if !from.exists() || to.symlink_metadata().is_ok() {
            continue;
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::os::unix::fs::symlink(from, to)?;
    }
    Ok(())
}

impl Profile {
    /// The variables that point this account's command at its own login.
    pub(crate) fn account_variables(&self) -> Result<Vec<(&'static str, OsString)>> {
        let Some(home) = &self.home else {
            return Ok(Vec::new());
        };
        check(home.is_dir(), "The account directory is unavailable")?;
        let dir = home.clone().into_os_string();
        Ok(match self.command.as_str() {
            "codex" => vec![("CODEX_HOME", dir)],
            "claude" => vec![("CLAUDE_CONFIG_DIR", dir)],
            "grok" => vec![("GROK_HOME", dir)],
            "opencode" => vec![("XDG_DATA_HOME", dir)],
            "agy" => {
                share(&user_home()?, home)?;
                vec![
                    ("HOME", dir),
                    // Otherwise every account shares one entry in the keyring.
                    ("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1".into()),
                    ("AGY_CLI_DISABLE_AUTO_UPDATE", "true".into()),
                ]
            }
            _ => {
                return Err(Error::Invalid(
                    "This provider keeps a single account".into(),
                ));
            }
        })
    }

    /// The keys to leave out so an added account cannot run as another one.
    pub(crate) fn hidden_variables(&self) -> &'static [&'static str] {
        if self.home.is_some() {
            &SHARED_KEYS
        } else {
            &[]
        }
    }

    /// The provider's own sign-in, for a terminal: what it asks is answered there.
    #[must_use]
    pub fn terminal_login(&self) -> Option<&'static [&'static str]> {
        match self.command.as_str() {
            "opencode" => Some(&["opencode", "auth", "login"]),
            "grok" => Some(&["grok", "login"]),
            "agy" => Some(&["agy", "login"]),
            _ => None,
        }
    }

    /// Open the provider's sign-in in a terminal window and wait until it closes.
    /// # Errors
    /// Fails when there is no terminal launcher or this provider signs in elsewhere.
    pub fn sign_in_terminal(&self) -> Result<()> {
        let words = self
            .terminal_login()
            .ok_or_else(|| Error::Invalid("This provider signs in from the app".into()))?;
        self.in_terminal(words)
    }

    /// Claude Code's own reset menu in a terminal window. It lists what the
    /// account can reset and asks before it uses anything.
    /// # Errors
    /// Fails for other providers, and when there is no terminal launcher.
    pub fn reset_terminal(&self) -> Result<()> {
        check(
            self.command == "claude",
            "Only Claude Code resets its usage in a terminal",
        )?;
        self.in_terminal(&["claude", "/limit-reset"])
    }

    /// Runs a command as this account in a terminal window until it closes.
    fn in_terminal(&self, words: &[&str]) -> Result<()> {
        let mut cmd = Command::new("xdg-terminal-exec");
        for key in self.hidden_variables() {
            cmd.env_remove(key);
        }
        let mut env = vec!["env".to_owned()];
        for key in self.hidden_variables() {
            env.extend(["-u".to_owned(), (*key).to_owned()]);
        }
        for (key, value) in self.account_variables()? {
            let value = value
                .into_string()
                .map_err(|_| Error::Invalid("The account folder needs a UTF-8 path".into()))?;
            env.push(format!("{key}={value}"));
        }
        let status = cmd
            .args(env)
            .args(words)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|_| {
                Error::Invalid(format!(
                    "No terminal to open. Run {} yourself.",
                    words.join(" ")
                ))
            })?;
        check(status.success(), "The terminal window closed early")
    }
}

/// How each provider runs when no profile of its kind exists to copy.
fn template(command: &str) -> Option<Vec<&'static str>> {
    match command {
        "agy" => Some(vec!["--disable-slash-commands"]),
        "grok" => Some(vec!["--prompt-file", "/dev/stdin"]),
        _ => None,
    }
}

impl Store {
    /// Where an added account keeps its last usage reading.
    pub(crate) fn usage_cache(&self, profile: &Profile) -> Option<PathBuf> {
        let path = profile.home.as_ref()?;
        let id = blake3::hash(path.as_os_str().as_encoded_bytes()).to_hex();
        MULTI_ACCOUNT.contains(&profile.command.as_str()).then(|| {
            self.directory()
                .join(format!("{}-{id}.json", profile.command))
        })
    }

    fn account_template(&self, command: &str) -> Result<Profile> {
        check(
            MULTI_ACCOUNT.contains(&command),
            "This provider keeps a single account",
        )?;
        if let Some(base) = builtins().into_iter().find(|p| p.command == command) {
            return Ok(base);
        }
        // Follow how the user already runs it, unless that pins one model.
        let ours = self.configured()?.into_iter().find(|p| {
            p.command == command && p.home.is_none() && !p.args.iter().any(|a| a == "--model")
        });
        if let Some(mut base) = ours {
            base.usage_account = None;
            return Ok(base);
        }
        let args = template(command)
            .ok_or_else(|| Error::Invalid("This provider keeps a single account".into()))?;
        Ok(Profile {
            name: String::new(),
            command: command.into(),
            args: args.into_iter().map(String::from).collect(),
            home: None,
            usage_file: None,
            usage_account: None,
        })
    }

    /// Add an account for a provider, with its own private login folder.
    /// # Errors
    /// Rejects unsupported providers, duplicate names or a failed configuration write.
    pub fn create_account(&self, command: &str, name: &str) -> Result<Profile> {
        let mut profile = self.account_template(command)?;
        let dir = tempfile::Builder::new()
            .prefix("account-")
            .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .tempdir_in(self.directory())?;
        profile.name = name.trim().into();
        profile.home = Some(dir.path().canonicalize()?);
        profile.usage_file = self.usage_cache(&profile);
        self.add_profile(profile.clone())?;
        let _ = dir.keep();
        Ok(profile)
    }

    /// Take an added account off this computer: its profile, its last reading
    /// and the login folder this app made for it.
    /// # Errors
    /// Refuses accounts this app did not create, or one that a thread still runs on.
    pub fn remove_account(&self, name: &str) -> Result<()> {
        let root = self.directory().canonicalize()?;
        let profile = self
            .configured()?
            .into_iter()
            .find(|p| p.name == name)
            .ok_or_else(|| Error::Invalid(format!("No profile named {name}")))?;
        let home = profile
            .home
            .clone()
            .filter(|h| {
                h.parent() == Some(root.as_path())
                    && h.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("account-"))
            })
            .ok_or_else(|| Error::Invalid("Only accounts added here can be removed".into()))?;
        let busy: bool = self.db()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM threads WHERE provider=? AND status='running')",
            [name],
            |r| r.get(0),
        )?;
        check(!busy, "Stop the agent on this account first")?;
        self.update_profiles(|list| {
            check(list.len() > 1, "Leave at least one provider")?;
            list.retain(|p| p != &profile);
            Ok(())
        })?;
        if let Some(file) = &profile.usage_file {
            std::fs::remove_file(file).ok();
        }
        // Links to the user's own files go, what they point at stays.
        std::fs::remove_dir_all(home)?;
        Ok(())
    }

    /// Read an added account's limits with Omarchy's collector and keep the
    /// reading. Says whether there is one for this provider on this computer.
    /// # Errors
    /// Reports a failed collector and a reading that cannot be saved.
    pub fn refresh_account_usage(&self, name: &str) -> Result<bool> {
        let profile = self
            .configured()?
            .into_iter()
            .find(|p| p.name == name && p.home.is_some())
            .ok_or_else(|| Error::Invalid(format!("No added account named {name}")))?;
        let Some(file) = self
            .usage_cache(&profile)
            .filter(|f| profile.usage_file.as_ref() == Some(f))
        else {
            return Ok(false);
        };
        let mut cmd =
            tokio::process::Command::new(format!("omarchy-agent-usage-{}", profile.command));
        for key in profile.hidden_variables() {
            cmd.env_remove(key);
        }
        cmd.envs(profile.account_variables()?);
        if profile.command == "agy" {
            // The collector would find the main account's login in the keyring.
            cmd.env("DBUS_SESSION_BUS_ADDRESS", "disabled:");
        }
        cmd.args(["--force", "--limits-only"]).current_dir("/");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let out = match runtime.block_on(crate::rpc::bounded(cmd, None, Duration::from_secs(25))) {
            Ok(out) => out,
            Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        };
        let data = super::usage::display_fields(&serde_json::from_str(&out)?);
        let mut temp = tempfile::NamedTempFile::new_in(self.directory())?;
        std::io::Write::write_all(&mut temp, &serde_json::to_vec(&data)?)?;
        temp.persist(file).map_err(|e| e.error)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_provider_gets_a_private_login_folder() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        for command in MULTI_ACCOUNT {
            let made = store.create_account(command, &format!("Second {command}"))?;
            let home = made.home.clone().unwrap_or_default();
            assert!(home.is_dir() && made.usage_file.is_some(), "{command}");
            let vars = made.account_variables()?;
            assert!(vars.iter().any(|(_, v)| v == home.as_os_str()), "{command}");
        }
        assert!(store.create_account("bs", "Another").is_err());
        store.remove_account("Second agy")?;
        assert!(!store.configured()?.iter().any(|p| p.name == "Second agy"));
        assert!(store.remove_account("Codex").is_err());
        Ok(())
    }

    #[test]
    fn a_private_home_links_to_the_users_files_and_removing_it_keeps_them() -> anyhow::Result<()> {
        let (real, home) = (tempfile::tempdir()?, tempfile::tempdir()?);
        std::fs::create_dir(real.path().join(".ssh"))?;
        std::fs::write(real.path().join(".ssh/config"), "x")?;
        share(real.path(), home.path())?;
        share(real.path(), home.path())?;
        assert!(home.path().join(".ssh/config").is_file());
        assert!(!home.path().join(".gemini").exists());
        std::fs::remove_dir_all(home.path())?;
        assert!(real.path().join(".ssh/config").is_file());
        Ok(())
    }
}
