//! Where things live: the socket folder, the state folder, and which browser
//! profile a host was started for, read from the browser's own command line.

use std::fs;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The native messaging host's name, as the extension and manifest know it.
pub const HOST_NAME: &str = "dev.agent_browser.host";
/// The extension's id, fixed by the `key` in its manifest.
pub const EXTENSION_ID: &str = "nmppkgcefhcjfggnokohnhjiaifikncc";

#[derive(Debug, thiserror::Error)]
pub enum PathError {
    #[error("{0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("{0} belongs to someone else or is open to others (mode {1:o}): not used")]
    Unsafe(PathBuf, u32),
    #[error("HOME is not set")]
    NoHome,
}

/// The home folder.
///
/// # Errors
/// When HOME is not set.
pub fn home() -> Result<PathBuf, PathError> {
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .ok_or(PathError::NoHome)
}

fn uid() -> Option<u32> {
    fs::metadata("/proc/self").ok().map(|m| m.uid())
}

/// `$XDG_RUNTIME_DIR/agent-browser`, where each running profile's socket is.
#[must_use]
pub fn socket_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    match (base, uid()) {
        (Some(b), _) => b.join("agent-browser"),
        (None, Some(u)) => PathBuf::from(format!("/run/user/{u}/agent-browser")),
        (None, None) => PathBuf::from("/tmp/agent-browser"),
    }
}

/// `$XDG_STATE_HOME/agent-browser` (`~/.local/state/agent-browser`).
///
/// # Errors
/// When neither `XDG_STATE_HOME` nor `HOME` is set.
pub fn state_dir() -> Result<PathBuf, PathError> {
    if let Some(s) = std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(s).join("agent-browser"));
    }
    Ok(home()?.join(".local/state/agent-browser"))
}

/// Makes the folder if needed, mode 0700, and checks it is ours and closed.
///
/// # Errors
/// When it cannot be made, or is someone else's, or others may enter it.
pub fn private_dir(dir: &Path) -> Result<(), PathError> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|e| PathError::Io(dir.to_path_buf(), e))?;
    let meta = fs::metadata(dir).map_err(|e| PathError::Io(dir.to_path_buf(), e))?;
    let mode = meta.permissions().mode() & 0o777;
    if Some(meta.uid()) != uid() {
        return Err(PathError::Unsafe(dir.to_path_buf(), mode));
    }
    if mode & 0o077 != 0 {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|e| PathError::Io(dir.to_path_buf(), e))?;
    }
    Ok(())
}

/// The everyday profile folder of the browser a program path names.
#[must_use]
pub fn default_profile(exe: &str, home: &Path) -> Option<PathBuf> {
    let name = Path::new(exe).file_name()?.to_string_lossy().to_lowercase();
    let config = home.join(".config");
    if name.starts_with("brave") {
        Some(config.join("BraveSoftware/Brave-Browser"))
    } else if name.starts_with("chromium") {
        Some(config.join("chromium"))
    } else if name.starts_with("chrome") || name.starts_with("google-chrome") {
        Some(config.join("google-chrome"))
    } else {
        None
    }
}

/// The arguments in the text of /proc/PID/cmdline. Usually they are
/// NUL-separated, but Chromium browsers rewrite their process title, which
/// leaves one string with the arguments joined by spaces. That string is
/// split before each ` --`, so a path with spaces in it stays whole.
#[must_use]
pub fn cmdline_args(cmdline: &[u8]) -> Vec<String> {
    let mut args: Vec<String> = cmdline
        .split(|b| *b == 0)
        .take(4096)
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect();
    while args.last().is_some_and(String::is_empty) {
        args.pop();
    }
    if let [only] = args.as_slice()
        && only.contains(" --")
    {
        let mut parts = only.split(" --").take(4096);
        let exe = parts.next().unwrap_or_default().to_owned();
        return std::iter::once(exe)
            .chain(parts.map(|p| format!("--{p}")))
            .collect();
    }
    args
}

/// The `--user-data-dir` in a command line (see [`cmdline_args`]), if any.
#[must_use]
pub fn user_data_dir_arg(cmdline: &[u8]) -> Option<PathBuf> {
    let mut next_is_dir = false;
    for s in cmdline_args(cmdline) {
        if next_is_dir {
            return Some(PathBuf::from(s));
        }
        let joined = s
            .strip_prefix("--user-data-dir=")
            .or_else(|| s.strip_prefix("--user-data-dir "));
        if let Some(v) = joined {
            return Some(PathBuf::from(v.trim_end()));
        }
        next_is_dir = s == "--user-data-dir";
    }
    None
}

/// The parent's pid from the text of /proc/PID/stat. The command name in it
/// may hold spaces and parentheses, so the fields are read after the last ')'.
#[must_use]
pub fn ppid_from_stat(stat: &str) -> Option<u32> {
    let after = stat.rsplit_once(')')?.1;
    after.split_whitespace().nth(1)?.parse().ok()
}

/// The profile folder of the browser that started this process: its
/// `--user-data-dir`, or its everyday folder, looking up at most five
/// ancestors (the browser may start hosts through a helper).
#[must_use]
pub fn browser_profile(home: &Path) -> Option<PathBuf> {
    let mut pid = ppid_from_stat(&fs::read_to_string("/proc/self/stat").ok()?)?;
    for _ in 0..5 {
        let proc_dir = PathBuf::from(format!("/proc/{pid}"));
        let cmdline = fs::read(proc_dir.join("cmdline")).unwrap_or_default();
        if let Some(dir) = user_data_dir_arg(&cmdline) {
            return Some(dir);
        }
        let first = cmdline_args(&cmdline).into_iter().next();
        if let Some(dir) = first.as_deref().and_then(|exe| default_profile(exe, home)) {
            return Some(dir);
        }
        pid = ppid_from_stat(&fs::read_to_string(proc_dir.join("stat")).ok()?)?;
        if pid <= 1 {
            break;
        }
    }
    None
}

/// A short name for a profile folder, used for its socket and in the tools:
/// "brave" for Brave's everyday profile, "webapps" for the profile the
/// Omarchy web apps share, else the folder's own name.
#[must_use]
pub fn profile_name(dir: &Path, home: &Path) -> String {
    let config = home.join(".config");
    if dir == config.join("BraveSoftware/Brave-Browser") {
        return "brave".to_owned();
    }
    if dir == config.join("chromium") {
        return "chromium".to_owned();
    }
    if dir == config.join("google-chrome") {
        return "chrome".to_owned();
    }
    if dir == home.join(".local/share/webapp-browser/profile-brave") {
        return "webapps".to_owned();
    }
    let raw = dir
        .file_name()
        .map_or_default(|n| n.to_string_lossy().to_lowercase());
    let slug: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .take(64)
        .collect();
    let slug = slug.trim_matches(|c| c == '-' || c == '.').to_owned();
    if slug.is_empty() {
        "browser".to_owned()
    } else {
        slug
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_data_dir_forms() {
        assert_eq!(
            user_data_dir_arg(b"/opt/brave\0--user-data-dir=/tmp/p\0--x"),
            Some(PathBuf::from("/tmp/p"))
        );
        assert_eq!(
            user_data_dir_arg(b"brave\0--user-data-dir\0/tmp/q\0"),
            Some(PathBuf::from("/tmp/q"))
        );
        assert_eq!(user_data_dir_arg(b"brave\0--incognito\0"), None);
        // A rewritten process title: one string, joined by spaces.
        assert_eq!(
            user_data_dir_arg(b"/opt/brave-bin/brave --headless=new --user-data-dir=/tmp/My Dir/p --x\0"),
            Some(PathBuf::from("/tmp/My Dir/p"))
        );
        assert_eq!(
            user_data_dir_arg(b"/opt/brave-bin/brave --user-data-dir /tmp/r --x"),
            Some(PathBuf::from("/tmp/r"))
        );
        assert_eq!(
            cmdline_args(b"/opt/brave-bin/brave --a --b=c d\0\0")
                .first()
                .map(String::as_str),
            Some("/opt/brave-bin/brave")
        );
        assert_eq!(user_data_dir_arg(b""), None);
    }

    #[test]
    fn ppid_with_awkward_names() {
        assert_eq!(ppid_from_stat("123 (brave) S 77 1 1 0"), Some(77));
        assert_eq!(ppid_from_stat("123 (a) b (c)) R 9 1"), Some(9));
        assert_eq!(ppid_from_stat("garbage"), None);
    }

    #[test]
    fn names_for_profiles() {
        let home = Path::new("/home/u");
        assert_eq!(
            profile_name(Path::new("/home/u/.config/BraveSoftware/Brave-Browser"), home),
            "brave"
        );
        assert_eq!(
            profile_name(Path::new("/home/u/.config/chromium"), home),
            "chromium"
        );
        assert_eq!(
            profile_name(
                Path::new("/home/u/.local/share/webapp-browser/apps-brave/web.whatsapp.com"),
                home
            ),
            "web.whatsapp.com"
        );
        assert_eq!(
            profile_name(
                Path::new("/home/u/.local/share/webapp-browser/profile-brave"),
                home
            ),
            "webapps"
        );
        assert_eq!(profile_name(Path::new("/tmp/My Profile!"), home), "my-profile");
        assert_eq!(profile_name(Path::new("/"), home), "browser");
    }

    #[test]
    fn default_profiles() {
        let home = Path::new("/h");
        assert_eq!(
            default_profile("/opt/brave-bin/brave", home),
            Some(PathBuf::from("/h/.config/BraveSoftware/Brave-Browser"))
        );
        assert_eq!(
            default_profile("/usr/lib/chromium/chromium", home),
            Some(PathBuf::from("/h/.config/chromium"))
        );
        assert_eq!(default_profile("/usr/bin/bash", home), None);
    }

    #[test]
    fn private_dir_is_closed() -> Result<(), Box<dyn std::error::Error>> {
        let t = tempfile::tempdir()?;
        let d = t.path().join("a/b");
        private_dir(&d)?;
        assert_eq!(fs::metadata(&d)?.permissions().mode() & 0o777, 0o700);
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755))?;
        private_dir(&d)?;
        assert_eq!(fs::metadata(&d)?.permissions().mode() & 0o777, 0o700);
        Ok(())
    }
}
