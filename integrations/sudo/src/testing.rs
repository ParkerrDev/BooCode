//! What the tests share: a home directory of their own.
//!
//! Nothing a test does may reach the real keyring, the real configuration or
//! the real audit log, so every test that needs a place to keep files asks for
//! one here. The environment is the process's, so the tests that change it take
//! turns, and each puts everything back as it found it.
//!
//! `config` refuses, in a test build, to name a path outside the temporary
//! directory, which makes a test that forgot to ask fail loudly instead of
//! touching something that matters. And `store::libsecret` finds no
//! `secret-tool` in a test build, so the login keyring is out of reach too.

use crate::config::{self, Backend, Config};
use crate::policy::Policy;
use crate::secret::Secret;
use crate::store;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

/// The variables that decide where BooCode keeps its files.
const MOVING: [&str; 5] = [
    "HOME",
    "ELEVATE_HOME",
    "XDG_CONFIG_HOME",
    "XDG_STATE_HOME",
    "XDG_RUNTIME_DIR",
];

static TURN: OnceLock<Mutex<()>> = OnceLock::new();
static COUNT: AtomicUsize = AtomicUsize::new(0);

/// A home directory that belongs to one test.
pub(crate) struct Home {
    dir: PathBuf,
}

impl Home {
    /// The directory itself.
    pub(crate) fn path(&self) -> &Path {
        &self.dir
    }

    /// Store `password` in the vault, and write a configuration that says so.
    pub(crate) fn store_credential(&self, password: &str) -> Config {
        // The paths in force are this home's, not some other test's.
        assert_eq!(config::home(), self.dir);
        let mut bytes = password.as_bytes().to_vec();
        let secret = Secret::new(&mut bytes).unwrap();
        store::store(&Backend::Vault, "test-account", &secret).unwrap();
        let cfg = Config {
            backend: Backend::Vault,
            account: "test-account".into(),
            fingerprint: secret
                .fingerprint(&config::fingerprint_key().unwrap())
                .unwrap(),
            policy: Policy::default(),
            version: 1,
        };
        cfg.save().unwrap();
        cfg
    }
}

/// Puts the environment back, and the directory away, however the test ends.
struct Restore {
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
    dir: PathBuf,
}

impl Drop for Restore {
    fn drop(&mut self) {
        for (name, value) in &self.saved {
            match value {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Run `body` at home in a directory of its own, with every variable that
/// moves BooCode's files pointing there or cleared.
pub(crate) fn sandbox<T>(body: impl FnOnce(&Home) -> T) -> T {
    let _turn = TURN
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner);

    let dir = std::env::temp_dir().join(format!(
        "elevate-home-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let _restore = Restore {
        saved: MOVING.iter().map(|n| (*n, std::env::var_os(n))).collect(),
        dir: dir.clone(),
    };
    for name in MOVING {
        std::env::remove_var(name);
    }
    std::env::set_var("HOME", &dir);
    body(&Home { dir })
}
