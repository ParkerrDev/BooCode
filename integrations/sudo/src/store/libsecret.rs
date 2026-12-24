//! Freedesktop Secret Service backend, via `secret-tool`.
//!
//! `secret-tool` is used rather than the libsecret C API so that BooCode has
//! no C build dependency and works identically against `gnome-keyring`,
//! `KWallet` and `KeePassXC`'s Secret Service. The credential moves over an anonymous pipe
//! in both directions and never appears in argv.

use crate::config::SERVICE;
use crate::secret::{self, Secret};
use crate::util::run_capture;
#[cfg(not(test))]
use crate::util::system_program;
use std::sync::OnceLock;

/// Why the login keyring could not be used. What `secret-tool` said on its
/// standard error is carried along; the credential never is.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("secret-tool is not installed")]
    NotInstalled,
    #[error("cannot run secret-tool: {0}")]
    Spawn(std::io::Error),
    #[error("secret-tool store failed ({status}): {stderr}")]
    Store { status: i32, stderr: String },
    #[error("secret-tool lookup failed: {0}")]
    Lookup(String),
    #[error("secret-tool clear failed: {0}")]
    Clear(String),
    #[error(transparent)]
    Secret(#[from] secret::Error),
}

/// Where `secret-tool` is: the system's own, never whichever file of that
/// name comes first on `PATH`, since the credential is piped to it.
#[cfg(not(test))]
fn tool() -> Option<String> {
    system_program("secret-tool")
}

/// A test build finds no `secret-tool`, so no test can reach the real login
/// keyring.
#[cfg(test)]
fn tool() -> Option<String> {
    None
}

/// Probing the bus costs a process spawn, and `is_available` is called from
/// several places per invocation, so do it once.
static AVAILABLE: OnceLock<(bool, String)> = OnceLock::new();

#[must_use]
pub fn is_available() -> bool {
    probe().0
}

#[must_use]
pub fn why() -> String {
    probe().1.clone()
}

fn probe() -> &'static (bool, String) {
    AVAILABLE.get_or_init(|| {
        let Some(bin) = tool() else {
            return (
                false,
                "secret-tool is not installed (package: libsecret)".into(),
            );
        };
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
            return (
                false,
                "no D-Bus session bus, so there is no Secret Service to talk to".into(),
            );
        }
        // A lookup for an attribute that cannot exist: exit 1 means "the
        // service answered and found nothing", which is what we want to know.
        // A D-Bus or lock failure surfaces on stderr instead.
        match run_capture(&bin, &["lookup", "service", "dev.elevate.probe"], None) {
            Ok(out) if out.status == 0 || out.status == 1 => {
                let err = String::from_utf8_lossy(&out.stderr);
                if err.contains("Cannot autolaunch") || err.contains("org.freedesktop.DBus.Error") {
                    (false, format!("Secret Service unreachable: {}", err.trim()))
                } else {
                    (true, "available".into())
                }
            }
            Ok(out) => (
                false,
                format!(
                    "secret-tool failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
            ),
            Err(e) => (false, format!("cannot run secret-tool: {e}")),
        }
    })
}

fn attrs(account: &str) -> Vec<String> {
    vec![
        "service".into(),
        SERVICE.into(),
        "account".into(),
        account.into(),
    ]
}

/// Put the credential in the login keyring, under `account`.
///
/// # Errors
///
/// Fails when `secret-tool` is not installed, cannot be run, or refuses.
pub fn store(account: &str, secret: &Secret) -> Result<(), Error> {
    let bin = tool().ok_or(Error::NotInstalled)?;
    let mut args: Vec<String> = vec![
        "store".into(),
        "--label".into(),
        "elevate credential".into(),
    ];
    args.extend(attrs(account));
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();

    // `secret-tool store` reads the secret from stdin. This is the reason we
    // can use the CLI at all: nothing sensitive touches argv.
    let out = run_capture(&bin, &refs, Some(secret.expose())).map_err(Error::Spawn)?;
    if out.status != 0 {
        return Err(Error::Store {
            status: out.status,
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        });
    }
    Ok(())
}

/// Fetch the credential for `account` from the login keyring.
///
/// # Errors
///
/// Fails when `secret-tool` is not installed, cannot be run, or fails with
/// something to say. An item that is not there is `Ok(None)`.
pub fn load(account: &str) -> Result<Option<Secret>, Error> {
    let bin = tool().ok_or(Error::NotInstalled)?;
    let mut args = vec!["lookup".to_string()];
    args.extend(attrs(account));
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();

    let mut out = run_capture(&bin, &refs, None).map_err(Error::Spawn)?;
    if out.status != 0 {
        let err = String::from_utf8_lossy(&out.stderr);
        if err.trim().is_empty() {
            // Exit 1 with no diagnostic is secret-tool's "not found".
            return Ok(None);
        }
        return Err(Error::Lookup(err.trim().to_string()));
    }
    if out.stdout.is_empty() {
        return Ok(None);
    }
    // secret-tool does not add a trailing newline, but some Secret Service
    // implementations round-trip one. Trim it rather than storing a
    // credential that will not match the prompt. Each pass removes a byte, so
    // this ends with the output at the latest.
    while out
        .stdout
        .last()
        .is_some_and(|b| *b == b'\n' || *b == b'\r')
    {
        out.stdout.pop();
    }
    Ok(Some(Secret::new(&mut out.stdout)?))
}

/// Remove the credential for `account` from the login keyring.
///
/// # Errors
///
/// Fails when `secret-tool` is not installed, cannot be run, or complains.
/// Clearing an item that is not there is not a failure.
pub fn clear(account: &str) -> Result<(), Error> {
    let bin = tool().ok_or(Error::NotInstalled)?;
    let mut args = vec!["clear".to_string()];
    args.extend(attrs(account));
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();

    let out = run_capture(&bin, &refs, None).map_err(Error::Spawn)?;
    // `clear` on a nonexistent item is success as far as we are concerned.
    if out.status != 0 && !out.stderr.is_empty() {
        return Err(Error::Clear(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_is_named_by_the_service_and_the_account() {
        assert_eq!(
            attrs("abc123"),
            ["service", "dev.elevate.credential", "account", "abc123"]
        );
    }

    #[test]
    fn failures_say_what_the_tool_said() {
        assert_eq!(
            Error::Store {
                status: 1,
                stderr: "locked".into()
            }
            .to_string(),
            "secret-tool store failed (1): locked"
        );
        assert_eq!(
            Error::Lookup("no bus".into()).to_string(),
            "secret-tool lookup failed: no bus"
        );
        assert_eq!(
            Error::Clear("no bus".into()).to_string(),
            "secret-tool clear failed: no bus"
        );
        assert_eq!(
            Error::NotInstalled.to_string(),
            "secret-tool is not installed"
        );
    }
}
