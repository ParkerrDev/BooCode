//! New values: generated passwords, and values taken over from a file
//! another tool wrote (T3 Code's `request_secret` with `delivery: "file"`).

use boocode_sudo::secret::Secret;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use zeroize::Zeroize as _;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("a password is 12 to 128 characters long")]
    Length,
    #[error("the system has no randomness to give: {0}")]
    Random(String),
    #[error(
        "{0} is not a file keep takes over: it must be a private (0600) regular file \
         of yours, not a link, under ~/.t3, the runtime directory or /tmp"
    )]
    NotAHandoff(PathBuf),
    #[error("cannot read {0}: {1}")]
    Read(PathBuf, std::io::Error),
    #[error(transparent)]
    Secret(#[from] boocode_sudo::secret::Error),
}

const LETTERS: &[u8] = b"abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const SYMBOLS: &[u8] = b"-_.!@#%^*+=";

/// A random password of `length` characters, letters and digits with a few
/// symbols if asked, drawn without bias.
///
/// # Errors
///
/// When the length is out of range or there is no randomness.
pub fn password(length: usize, symbols: bool) -> Result<Secret, Error> {
    if !(12..=128).contains(&length) {
        return Err(Error::Length);
    }
    let mut alphabet = LETTERS.to_vec();
    if symbols {
        alphabet.extend_from_slice(SYMBOLS);
    }
    let size = u8::try_from(alphabet.len()).map_err(|_| Error::Length)?;
    // The largest multiple of the alphabet's size below 256: bytes above it
    // are thrown away, so every character is equally likely.
    let limit = 256u16.saturating_sub(256u16.checked_rem(u16::from(size)).unwrap_or(0));
    let mut out = Vec::with_capacity(length);
    let mut pool = [0u8; 64];
    // Each round keeps most of its 64 bytes; 64 rounds is far more than enough.
    for _ in 0..64 {
        if out.len() >= length {
            break;
        }
        getrandom::fill(&mut pool).map_err(|e| Error::Random(e.to_string()))?;
        for byte in pool {
            if out.len() < length && u16::from(byte) < limit {
                let at = usize::from(byte.checked_rem(size).unwrap_or(0));
                out.push(alphabet.get(at).copied().unwrap_or(b'x'));
            }
        }
    }
    pool.zeroize();
    if out.len() < length {
        out.zeroize();
        return Err(Error::Random("not enough random bytes".into()));
    }
    Ok(Secret::new(&mut out)?)
}

fn roots() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let t3 = std::env::var_os("T3CODE_HOME").map_or_else(|| home.join(".t3"), PathBuf::from);
    vec![
        t3,
        crate::paths::runtime_dir()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default(),
        PathBuf::from("/tmp"),
    ]
}

/// No one but the owner may read or write it.
fn private(mode: u32) -> bool {
    let others = mode & 0o077;
    others == 0
}

fn is_handoff(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    let Ok(real) = path.canonicalize() else {
        return false;
    };
    meta.file_type().is_file()
        && meta.uid() == nix::unistd::getuid().as_raw()
        && private(meta.permissions().mode())
        && meta.len() <= 1023
        && roots()
            .iter()
            .any(|root| root.canonicalize().is_ok_and(|r| real.starts_with(r)))
}

/// Take the value out of a hand-off file, and remove the file.
///
/// # Errors
///
/// When the file is not a private hand-off file, or cannot be read.
pub fn take_file(path: &Path) -> Result<Secret, Error> {
    if !is_handoff(path) {
        return Err(Error::NotAHandoff(path.to_path_buf()));
    }
    let mut bytes = std::fs::read(path).map_err(|e| Error::Read(path.to_path_buf(), e))?;
    // A trailing line break is how editors and `echo` end a file, not part of it.
    while bytes.last().is_some_and(|b| *b == b'\n' || *b == b'\r') {
        bytes.pop();
    }
    let size = usize::try_from(std::fs::metadata(path).map_or(0, |m| m.len())).unwrap_or(0);
    let _ = std::fs::write(path, vec![0u8; size]);
    let _ = std::fs::remove_file(path);
    Ok(Secret::new(&mut bytes)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_are_as_long_as_asked_and_differ() {
        let a = password(24, true).unwrap();
        let b = password(24, true).unwrap();
        assert_eq!(a.expose().len(), 24);
        assert_ne!(a.expose(), b.expose());
        assert!(password(8, false).is_err());
        let plain = password(64, false).unwrap();
        assert!(plain.expose().iter().all(|c| LETTERS.contains(c)));
    }

    #[test]
    fn a_handoff_file_is_taken_and_removed() {
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let path = dir.path().join("secret");
        std::fs::write(&path, "value-from-t3\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let taken = take_file(&path).unwrap();
        assert_eq!(taken.expose(), b"value-from-t3");
        assert!(!path.exists());
    }

    #[test]
    fn an_open_or_outside_file_is_not_taken() {
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let open = dir.path().join("open");
        std::fs::write(&open, "x").unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(matches!(take_file(&open), Err(Error::NotAHandoff(_))));
        assert!(open.exists(), "a refused file is left alone");
    }
}
