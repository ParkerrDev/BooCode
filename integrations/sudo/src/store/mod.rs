//! Keystore selection and the common interface.
//!
//! Order of preference is "let the system do it" first, ours last:
//!
//! 1. The system's own keystore. On Omarchy, the login keyring
//!    (gnome-keyring, over the Secret Service): encrypted at rest, unlocked
//!    at login, with no per-program ACL, so any process running as you can
//!    read it. On macOS, the login Keychain, whose item admits BooCode and
//!    makes any other program ask.
//! 2. [`vault`]: our own encrypted file, for a session with no keystore to
//!    talk to.

pub mod keychain;
pub mod libsecret;
pub mod vault;

use crate::config::{Backend, Config};
use crate::platform::Platform;
use crate::secret::{self, Secret};

/// Why the credential could not be stored, fetched or removed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Keychain(#[from] keychain::Error),
    #[error(transparent)]
    Libsecret(#[from] libsecret::Error),
    #[error(transparent)]
    Vault(#[from] vault::Error),
    #[error(
        "the stored credential is not usable: {0}\n\nIt may have been altered \
         outside BooCode. Run `boocode sudo setup` to store it again."
    )]
    Unusable(secret::Error),
    #[error(
        "no credential found in the {0} keystore. It may have been removed, or the \
         keyring may be locked. Re-run: boocode sudo setup"
    )]
    Missing(&'static str),
}

/// Pick the strongest backend this machine actually supports.
#[must_use]
pub fn detect_best() -> Backend {
    if keychain::is_available() {
        return Backend::Keychain;
    }
    if libsecret::is_available() {
        return Backend::Libsecret;
    }
    Backend::Vault
}

/// Every backend, with a note on whether it works here and why not.
#[must_use]
pub fn survey() -> Vec<(Backend, bool, String)> {
    let system = match Platform::current() {
        Platform::Mac => (Backend::Keychain, keychain::is_available(), keychain::why()),
        Platform::Omarchy => (
            Backend::Libsecret,
            libsecret::is_available(),
            libsecret::why(),
        ),
    };
    vec![
        system,
        (
            Backend::Vault,
            vault::is_available(),
            "always available".into(),
        ),
    ]
}

/// Put the credential in `backend`.
///
/// # Errors
///
/// Fails as the keystore it goes to does.
pub fn store(backend: &Backend, account: &str, secret: &Secret) -> Result<(), Error> {
    match backend {
        Backend::Keychain => Ok(keychain::store(account, secret)?),
        Backend::Libsecret => Ok(libsecret::store(account, secret)?),
        Backend::Vault => Ok(vault::store(secret, None)?),
    }
}

/// Fetch the credential. `Ok(None)` means "the backend works but there is no
/// item", which is different from "the backend is broken".
///
/// # Errors
///
/// Fails as the keystore it comes from does.
pub fn load(backend: &Backend, account: &str) -> Result<Option<Secret>, Error> {
    match backend {
        Backend::Keychain => Ok(keychain::load(account)?),
        Backend::Libsecret => Ok(libsecret::load(account)?),
        Backend::Vault => Ok(vault::load(None)?),
    }
}

/// Remove the credential from `backend`.
///
/// # Errors
///
/// Fails as the keystore it goes to does.
pub fn clear(backend: &Backend, account: &str) -> Result<(), Error> {
    match backend {
        Backend::Keychain => Ok(keychain::clear(account)?),
        Backend::Libsecret => Ok(libsecret::clear(account)?),
        Backend::Vault => Ok(vault::clear()?),
    }
}

/// Load the credential named by the saved config, with the error messages a
/// user can act on.
///
/// # Errors
///
/// Fails when the keystore cannot be read, when it holds no credential, and
/// when the one it holds is not usable.
pub fn load_configured(cfg: &Config) -> Result<Secret, Error> {
    match load(&cfg.backend, &cfg.account)? {
        Some(s) => {
            // Re-validate on the way in, not just at setup. The keystore is
            // writable by anything running as this user, so a credential
            // shorter than the scrubber's floor could be planted there, and
            // a credential the scrubber cannot redact would be typed into
            // commands whose output is then returned unredacted.
            s.validate().map_err(Error::Unusable)?;
            Ok(s)
        }
        None => Err(Error::Missing(cfg.backend.as_str())),
    }
}

/// Remove the credential from *every* backend, not just the configured one.
///
/// Used by `boocode sudo revoke`. A previous setup may have left an item behind in
/// a backend we no longer use, and revoke has to mean revoke.
#[must_use]
pub fn purge_everywhere(account: &str) -> Vec<String> {
    let mut notes = Vec::new();
    for backend in [Backend::Keychain, Backend::Libsecret, Backend::Vault] {
        let available = match backend {
            Backend::Keychain => keychain::is_available(),
            Backend::Libsecret => libsecret::is_available(),
            Backend::Vault => vault::exists(),
        };
        if !available {
            continue;
        }
        match clear(&backend, account) {
            Ok(()) => notes.push(format!("cleared {}", backend.as_str())),
            Err(e) => notes.push(format!("{}: {e}", backend.as_str())),
        }
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_messages_a_person_acts_on_name_the_keystore_and_the_remedy() {
        assert_eq!(
            Error::Missing("vault").to_string(),
            "no credential found in the vault keystore. It may have been removed, or the \
             keyring may be locked. Re-run: boocode sudo setup"
        );
        assert_eq!(
            Error::Unusable(secret::Error::Blank).to_string(),
            "the stored credential is not usable: credential is entirely whitespace\n\n\
             It may have been altered outside BooCode. Run `boocode sudo setup` to store it again."
        );
    }
}
