//! The macOS login Keychain.
//!
//! Reached through the Security framework (`SecItemAdd`,
//! `SecItemCopyMatching`, `SecItemDelete`) rather than `/usr/bin/security`.
//! That is not a matter of taste: `security add-generic-password` takes the
//! secret as `-w <password>`, which puts it in the process's argv, where `ps`
//! shows it to every user of the machine for as long as the call runs, and
//! there is no form of that flag that reads standard input. Through the
//! framework the credential never leaves this process on the way in.
//!
//! The item is a generic password under the service [`SERVICE`] and the
//! per-install account. macOS puts the program that created it on the item's
//! list of programs allowed to read it, so BooCode reads it without a word,
//! and any other program that asks makes macOS ask the user first.
//!
//! [`SERVICE`]: crate::config::SERVICE

/// Why the Keychain could not be used. What macOS said is carried along; the
/// credential never is.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the Keychain is on macOS alone")]
    NotMac,
    #[error("keychain write failed: {0}")]
    Write(String),
    #[error("keychain read failed: {0}")]
    Read(String),
    #[error("keychain access was denied at the prompt")]
    Denied,
    #[error(
        "the login Keychain is locked in this session, which happens in an ssh login: \
         run this from a terminal on the Mac itself"
    )]
    Locked,
    #[error("keychain delete failed: {0}")]
    Delete(String),
    #[error(transparent)]
    Secret(#[from] crate::secret::Error),
}

/// The real Keychain, outside the tests. A test build never reaches it, as it
/// never reaches the login keyring on Linux: the tests keep their credential
/// in a vault of their own.
#[cfg(all(target_os = "macos", not(test)))]
mod imp {
    use super::Error;
    use crate::config::SERVICE;
    use crate::secret::Secret;
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };

    /// `errSecItemNotFound`: there is no such item.
    const NOT_FOUND: i32 = -25300;
    /// `errSecUserCanceled`: the person said no at the prompt.
    const CANCELED: i32 = -128;
    /// `errSecInteractionNotAllowed`: the Keychain would have to ask, and
    /// there is no one here to ask, as in an ssh login.
    const NO_INTERACTION: i32 = -25308;

    pub fn is_available() -> bool {
        true
    }

    pub fn why() -> String {
        "available".into()
    }

    pub fn store(account: &str, secret: &Secret) -> Result<(), Error> {
        set_generic_password(SERVICE, account, secret.expose()).map_err(|e| {
            if e.code() == NO_INTERACTION {
                Error::Locked
            } else {
                Error::Write(e.to_string())
            }
        })
    }

    pub fn load(account: &str) -> Result<Option<Secret>, Error> {
        match get_generic_password(SERVICE, account) {
            // `Secret::new` wipes this copy whatever it decides.
            Ok(mut bytes) => Ok(Some(Secret::new(&mut bytes)?)),
            // Absent is not broken: the caller tells "not set up yet" from
            // "the Keychain will not answer".
            Err(e) if e.code() == NOT_FOUND => Ok(None),
            Err(e) if e.code() == CANCELED => Err(Error::Denied),
            Err(e) if e.code() == NO_INTERACTION => Err(Error::Locked),
            Err(e) => Err(Error::Read(e.to_string())),
        }
    }

    pub fn clear(account: &str) -> Result<(), Error> {
        match delete_generic_password(SERVICE, account) {
            Err(e) if e.code() != NOT_FOUND => Err(Error::Delete(e.to_string())),
            _ => Ok(()),
        }
    }
}

#[cfg(any(not(target_os = "macos"), test))]
mod imp {
    use super::Error;
    use crate::secret::Secret;

    pub fn is_available() -> bool {
        false
    }

    pub fn why() -> String {
        if cfg!(target_os = "macos") {
            "not reached from a test build".into()
        } else {
            "the Keychain is on macOS alone".into()
        }
    }

    pub fn store(_account: &str, _secret: &Secret) -> Result<(), Error> {
        Err(Error::NotMac)
    }

    pub fn load(_account: &str) -> Result<Option<Secret>, Error> {
        Err(Error::NotMac)
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "the same signature as the Keychain's own, which can fail"
    )]
    pub fn clear(_account: &str) -> Result<(), Error> {
        Ok(())
    }
}

/// Whether the Keychain can be used here: on macOS, always.
#[must_use]
pub fn is_available() -> bool {
    imp::is_available()
}

/// Why the Keychain can or cannot be used here, in a few words.
#[must_use]
pub fn why() -> String {
    imp::why()
}

/// Put the credential in the login Keychain, under `account`.
///
/// # Errors
///
/// Fails off macOS, and when the Keychain refuses the item.
pub fn store(account: &str, secret: &crate::secret::Secret) -> Result<(), Error> {
    imp::store(account, secret)
}

/// Fetch the credential for `account`. An item that is not there is
/// `Ok(None)`.
///
/// # Errors
///
/// Fails off macOS, when the person turns the Keychain's prompt down, and
/// when the Keychain cannot be read.
pub fn load(account: &str) -> Result<Option<crate::secret::Secret>, Error> {
    imp::load(account)
}

/// Remove the credential for `account`. Clearing an item that is not there
/// is not a failure, and off macOS there is nothing to clear.
///
/// # Errors
///
/// Fails when the Keychain will not delete the item.
pub fn clear(account: &str) -> Result<(), Error> {
    imp::clear(account)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_say_what_the_keychain_said() {
        assert_eq!(
            Error::Read("locked".into()).to_string(),
            "keychain read failed: locked"
        );
        assert_eq!(
            Error::Denied.to_string(),
            "keychain access was denied at the prompt"
        );
    }

    #[test]
    fn a_test_build_never_reaches_a_keychain() {
        assert!(!is_available());
        assert!(matches!(load("abc"), Err(Error::NotMac)));
        assert!(clear("abc").is_ok());
    }
}
