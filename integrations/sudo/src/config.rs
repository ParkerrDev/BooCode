//! Paths, on-disk config, and install identity.
//!
//! Nothing secret lives in the config file. It records *which* keystore holds
//! the credential and under what label, plus the policy. The credential itself
//! is in the OS keystore or the encrypted vault; the fingerprint key is in its
//! own 0600 file so that reading the config does not let you verify guesses
//! against the audit log.

use crate::platform::Platform;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write as _};
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

pub const SERVICE: &str = "dev.elevate.credential";

/// BooCode's folder on macOS, under the home directory.
const MAC_DIR: &str = "Library/Application Support/elevate";

/// Nothing of ours that gets shredded is anywhere near this long. A file that
/// is has not been written by BooCode, and is unlinked without being
/// overwritten first.
const SHRED_MAX: usize = 1 << 20;

/// Why the config, or one of the private files beside it, could not be read
/// or written.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("BooCode has no saved sudo password yet. Run: boocode sudo setup")]
    NotSetUp,
    #[error("cannot read {}: {why}", .path.display())]
    Read { path: PathBuf, why: io::Error },
    #[error("{} is corrupt: {why}. Re-run: boocode sudo setup", .path.display())]
    Corrupt {
        path: PathBuf,
        why: serde_json::Error,
    },
    /// The config could not be written out as JSON.
    #[error("{0}")]
    Encode(serde_json::Error),
    #[error("no system entropy: {0}")]
    Entropy(getrandom::Error),
    #[error("cannot create {}: {why}", .path.display())]
    CreateDir { path: PathBuf, why: io::Error },
    #[error("cannot chmod {}: {why}", .path.display())]
    Chmod { path: PathBuf, why: io::Error },
    #[error("cannot write {}: {why}", .path.display())]
    Write { path: PathBuf, why: io::Error },
    #[error("cannot flush {}: {why}", .path.display())]
    Flush { path: PathBuf, why: io::Error },
    #[error("cannot remove {}: {why}", .path.display())]
    Remove { path: PathBuf, why: io::Error },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Backend {
    /// The macOS login Keychain, through the Security framework.
    Keychain,
    /// Omarchy's login keyring (gnome-keyring), over the Secret Service with
    /// `secret-tool`.
    Libsecret,
    /// Our own Argon2id + XChaCha20-Poly1305 file, for a session with no
    /// keyring to talk to (over SSH, say).
    Vault,
}

impl Backend {
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Backend::Keychain => "keychain",
            Backend::Libsecret => "libsecret",
            Backend::Vault => "vault",
        }
    }

    /// One line on what this backend actually protects against, for `doctor`
    /// and `status`. These are deliberately not flattering.
    #[must_use]
    pub fn protection_summary(&self) -> &'static str {
        match self {
            Backend::Keychain => {
                "Encrypted at rest by macOS, unlocked with your login. Safe against disk theft, \
                 backups, and anything that reads files. The item admits BooCode without asking; \
                 another program that asks for it makes macOS ask you first."
            }
            Backend::Libsecret => {
                "Encrypted at rest by your login keyring, unlocked at login. Safe against disk \
                 theft, backups, and anything that reads files. Not a barrier to code already \
                 running as you."
            }
            Backend::Vault => {
                "Encrypted at rest with a machine-bound Argon2id key. Safe against disk theft, \
                 backups, and file sync. A local attacker running as you can re-derive the key."
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub backend: Backend,
    /// Per-install random suffix on the keystore label. Not a security
    /// boundary: it just means the item is not sitting at a guessable
    /// well-known name for an opportunistic `secret-tool lookup`.
    pub account: String,
    /// Non-reversible identifier for the stored credential. Lets us notice
    /// that the credential rotated without ever comparing plaintext.
    pub fingerprint: String,
    #[serde(default)]
    pub policy: crate::policy::Policy,
    /// Bump when the on-disk layout changes.
    #[serde(default = "default_version")]
    pub version: u32,
}

fn default_version() -> u32 {
    1
}

impl Config {
    /// Read the configuration the last `boocode sudo setup` wrote.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::NotSetUp`] when there is no configuration, with
    /// [`Error::Read`] when it cannot be read, and with [`Error::Corrupt`]
    /// when it is not what BooCode wrote.
    pub fn load() -> Result<Self, Error> {
        let path = config_file();
        let raw = match fs::read(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Error::NotSetUp),
            Err(why) => return Err(Error::Read { path, why }),
        };
        serde_json::from_slice(&raw).map_err(|why| Error::Corrupt { path, why })
    }

    /// Write the configuration, readable by its owner alone.
    ///
    /// # Errors
    ///
    /// Fails when the directory cannot be made private or the file cannot be
    /// written.
    pub fn save(&self) -> Result<(), Error> {
        let path = config_file();
        ensure_private_dir(&config_dir())?;
        let body = serde_json::to_vec_pretty(self).map_err(Error::Encode)?;
        write_private(&path, &body)
    }
}

/// A path where this program keeps its own files.
///
/// In a test build a path outside the temporary directory is a test that
/// forgot to ask for a home of its own, and would be reading or writing the
/// real one. It stops there, loudly, instead.
#[cfg(test)]
fn contained(path: PathBuf) -> PathBuf {
    assert!(
        path.starts_with(std::env::temp_dir()),
        "a test reached for {}, which is outside the sandbox it should be in",
        path.display()
    );
    path
}

/// A path where this program keeps its own files.
#[cfg(not(test))]
fn contained(path: PathBuf) -> PathBuf {
    path
}

/// Where the configuration is: `$ELEVATE_HOME` when it is set, otherwise
/// the XDG folder on Linux and `~/Library/Application Support/elevate` on
/// macOS, where BooCode 0.1.0 kept it too.
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("ELEVATE_HOME") {
        return contained(PathBuf::from(dir));
    }
    if Platform::current() == Platform::Mac {
        return contained(home().join(MAC_DIR));
    }
    contained(
        std::env::var_os("XDG_CONFIG_HOME")
            .map_or_else(|| home().join(".config"), PathBuf::from)
            .join("elevate"),
    )
}

/// Where the state is (the audit log, the vault, the fingerprint key): the
/// configuration's folder under `$ELEVATE_HOME` and on macOS, the XDG state
/// folder otherwise.
pub fn state_dir() -> PathBuf {
    if std::env::var_os("ELEVATE_HOME").is_some() || Platform::current() == Platform::Mac {
        return config_dir();
    }
    contained(
        std::env::var_os("XDG_STATE_HOME")
            .map_or_else(|| home().join(".local/state"), PathBuf::from)
            .join("elevate"),
    )
}

#[must_use]
pub fn config_file() -> PathBuf {
    config_dir().join("config.json")
}

/// AEAD-sealed credential, used only when `Backend::Vault` is selected.
#[must_use]
pub fn vault_file() -> PathBuf {
    state_dir().join("vault.bin")
}

/// Random per-install salt for the vault KDF. Separate file so that a config
/// backup without it is useless.
#[must_use]
pub fn salt_file() -> PathBuf {
    state_dir().join("vault.salt")
}

/// HMAC key for credential fingerprints. Separate from the config so that
/// reading the audit log plus the config does not let you brute-force the
/// credential offline.
#[must_use]
pub fn fingerprint_key_file() -> PathBuf {
    state_dir().join("fp.key")
}

#[must_use]
pub fn audit_file() -> PathBuf {
    state_dir().join("audit.log")
}

pub fn home() -> PathBuf {
    contained(std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from))
}

/// Load (or lazily create) the fingerprint HMAC key.
///
/// # Errors
///
/// Fails when there is no system entropy for a new key, or the key cannot be
/// stored.
pub fn fingerprint_key() -> Result<Vec<u8>, Error> {
    let path = fingerprint_key_file();
    if let Ok(existing) = fs::read(&path) {
        if existing.len() == 32 {
            return Ok(existing);
        }
    }
    let mut key = vec![0u8; 32];
    getrandom::fill(&mut key).map_err(Error::Entropy)?;
    ensure_private_dir(&state_dir())?;
    write_private(&path, &key)?;
    Ok(key)
}

/// Create a directory that only the owner can enter.
///
/// # Errors
///
/// Fails when the directory cannot be created or its mode cannot be set.
pub fn ensure_private_dir(dir: &Path) -> Result<(), Error> {
    fs::create_dir_all(dir).map_err(|why| Error::CreateDir {
        path: dir.to_path_buf(),
        why,
    })?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(|why| Error::Chmod {
        path: dir.to_path_buf(),
        why,
    })
}

/// Write a file that only the owner can read.
///
/// Creates with 0600 from the outset rather than chmod-ing after the write,
/// so there is no window in which the contents are world-readable.
///
/// # Errors
///
/// Fails when the directory or the file cannot be created, made private,
/// written or flushed.
pub fn write_private(path: &Path, body: &[u8]) -> Result<(), Error> {
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|why| Error::Write {
            path: path.to_path_buf(),
            why,
        })?;
    // `.mode()` only applies at creation. If the file already existed with
    // looser permissions, opening it does not tighten them.
    f.set_permissions(fs::Permissions::from_mode(0o600))
        .map_err(|why| Error::Chmod {
            path: path.to_path_buf(),
            why,
        })?;
    f.write_all(body).map_err(|why| Error::Write {
        path: path.to_path_buf(),
        why,
    })?;
    f.sync_all().map_err(|why| Error::Flush {
        path: path.to_path_buf(),
        why,
    })
}

/// Overwrite a file's bytes before unlinking it.
///
/// On a copy-on-write or log-structured filesystem this does not guarantee the
/// old blocks are gone, which is exactly why the vault is encrypted rather
/// than relying on this. It still closes the easy case.
///
/// # Errors
///
/// Fails when the file exists and cannot be removed. Overwriting it first is
/// best effort and its failure is not one.
pub fn shred(path: &Path) -> Result<(), Error> {
    if !path.exists() {
        return Ok(());
    }
    if let Ok(meta) = fs::metadata(path) {
        let len = usize::try_from(meta.len()).unwrap_or(usize::MAX);
        if len > 0 && len < SHRED_MAX {
            if let Ok(mut f) = fs::OpenOptions::new().write(true).open(path) {
                // Best effort, on the way to removing the file whatever
                // happens here.
                let _ = f.write_all(&vec![0u8; len]);
                let _ = f.sync_all();
            }
        }
    }
    fs::remove_file(path).map_err(|why| Error::Remove {
        path: path.to_path_buf(),
        why,
    })
}

/// A short random token, used for the keystore account name.
///
/// # Errors
///
/// Fails when there is no system entropy.
pub fn random_token() -> Result<String, Error> {
    let mut raw = [0u8; 9];
    getrandom::fill(&mut raw).map_err(Error::Entropy)?;
    Ok(hex::encode(raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("elevate-config-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn mode_of(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o7777
    }

    #[test]
    fn private_files_are_the_owners_alone_even_when_they_were_not() {
        let dir = scratch("private");
        let file = dir.join("inner/secret.bin");
        write_private(&file, b"first").unwrap();
        assert_eq!(mode_of(&file), 0o600);
        assert_eq!(mode_of(&dir.join("inner")), 0o700);

        // Loosened behind our back, then written again: tightened again.
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        write_private(&file, b"second").unwrap();
        assert_eq!(mode_of(&file), 0o600);
        assert_eq!(fs::read(&file).unwrap(), b"second");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn shredding_removes_the_file_and_a_missing_one_is_no_error() {
        let dir = scratch("shred");
        let file = dir.join("vault.bin");
        write_private(&file, b"sealed bytes").unwrap();
        shred(&file).unwrap();
        assert!(!file.exists());
        shred(&file).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tokens_are_eighteen_hex_characters_and_differ() {
        let one = random_token().unwrap();
        let two = random_token().unwrap();
        assert_eq!(one.len(), 18);
        assert!(one.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(one, two);
    }

    #[test]
    fn the_words_for_a_keystore_are_the_ones_the_config_file_uses() {
        assert_eq!(Backend::Keychain.as_str(), "keychain");
        assert_eq!(
            serde_json::from_str::<Backend>("\"keychain\"").unwrap(),
            Backend::Keychain
        );
        assert_eq!(Backend::Libsecret.as_str(), "libsecret");
        assert_eq!(Backend::Vault.as_str(), "vault");
        assert_eq!(
            serde_json::to_string(&Backend::Libsecret).unwrap(),
            "\"libsecret\""
        );
        assert_eq!(
            serde_json::from_str::<Backend>("\"vault\"").unwrap(),
            Backend::Vault
        );
    }
}
