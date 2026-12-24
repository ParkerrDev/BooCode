//! Where keep writes. Nothing here holds a secret except the short-lived
//! files `keep_run` hands to a command, under the runtime directory.

use std::path::PathBuf;

#[cfg(not(test))]
fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

/// Where a test run writes, so that it never touches the person's own.
#[cfg(test)]
fn test_dir(kind: &str) -> PathBuf {
    std::env::temp_dir()
        .join(format!("keep-tests-{}", std::process::id()))
        .join(kind)
}

/// `~/.local/state/keep`: the audit log.
#[must_use]
pub fn state_dir() -> PathBuf {
    #[cfg(test)]
    return test_dir("state");
    #[cfg(not(test))]
    std::env::var_os("KEEP_STATE_DIR")
        .or_else(|| {
            std::env::var_os("XDG_STATE_HOME").map(|d| PathBuf::from(d).join("keep").into())
        })
        .map_or_else(|| home().join(".local/state/keep"), PathBuf::from)
}

/// `~/.config/keep`: the settings.
#[must_use]
pub fn config_dir() -> PathBuf {
    #[cfg(test)]
    return test_dir("config");
    #[cfg(not(test))]
    config_home()
}

#[cfg(not(test))]
fn config_home() -> PathBuf {
    if let Some(dir) = std::env::var_os("KEEP_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|d| !d.is_empty())
        .map_or_else(|| home().join(".config"), PathBuf::from)
        .join("keep")
}

/// `$XDG_RUNTIME_DIR/keep`: requests waiting on the person, and files given
/// to commands. Memory-backed on Omarchy, and the user's alone.
#[must_use]
pub fn runtime_dir() -> PathBuf {
    #[cfg(test)]
    return test_dir("run");
    #[cfg(not(test))]
    runtime_home()
}

#[cfg(not(test))]
fn runtime_home() -> PathBuf {
    if let Some(dir) = std::env::var_os("KEEP_RUNTIME_DIR") {
        return PathBuf::from(dir);
    }
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map_or_else(
            || PathBuf::from(format!("/run/user/{}", nix::unistd::getuid())),
            PathBuf::from,
        );
    base.join("keep")
}

/// Make `dir` and its parents, private to the user.
///
/// # Errors
///
/// When it cannot be made or its mode set.
pub fn private_dir(dir: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}
