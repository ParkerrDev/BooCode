//! Packages on macOS: Homebrew, run as the user.
//!
//! On Omarchy the `pkg` tool goes through Omarchy's own `omarchy pkg`
//! commands, which ask for sudo. Homebrew is the other way round: it refuses
//! to run as root, keeps its files in a prefix the user owns, and needs root
//! only for the odd cask whose installer is a `.pkg`, when it runs `sudo`
//! itself. So here `pkg` runs `brew` as the user, on the same terminal the
//! other tools use, and the credential answers a `sudo` prompt only if a cask
//! raises one.

use std::path::{Path, PathBuf};

/// Where Homebrew puts `brew`: Apple silicon first, then Intel.
const BREW_PATHS: [&str; 2] = ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"];

/// The longest name taken, tap included.
const NAME_MAX: usize = 128;

/// What `pkg` is asked to do with the names it is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Add,
    Remove,
}

/// The `brew` command, by absolute path, wherever Homebrew put it.
#[must_use]
pub fn brew() -> Option<PathBuf> {
    BREW_PATHS
        .iter()
        .map(Path::new)
        .find(|path| path.is_file())
        .map(Path::to_path_buf)
}

/// Whether `name` is a formula or cask name and nothing else: letters, digits
/// and `@ . _ + -`, starting with a letter or digit, and at most two `/` for
/// a tap (`user/tap/name`). Options, versions and paths are not names.
#[must_use]
pub fn valid_name(name: &str) -> bool {
    if name.is_empty() || name.len() > NAME_MAX {
        return false;
    }
    let parts: Vec<&str> = name.split('/').collect();
    parts.len() <= 3
        && parts.iter().all(|part| {
            part.chars()
                .next()
                .is_some_and(|first| first.is_ascii_alphanumeric())
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '.' | '_' | '+' | '-'))
        })
}

/// The command line as the user approves it and the audit log keeps it:
/// `brew install --cask firefox`.
#[must_use]
pub fn shown(action: Action, cask: bool, names: &[String]) -> String {
    line("brew", action, cask, names)
}

/// The command line the terminal runs: the same, with `brew` by its path and
/// Homebrew told that nobody is there to answer it.
#[must_use]
pub fn exec(brew: &Path, action: Action, cask: bool, names: &[String]) -> String {
    format!(
        "NONINTERACTIVE=1 HOMEBREW_NO_ENV_HINTS=1 {}",
        line(&brew.to_string_lossy(), action, cask, names)
    )
}

fn line(program: &str, action: Action, cask: bool, names: &[String]) -> String {
    let mut out = crate::util::shell_quote(program);
    out.push_str(match action {
        Action::Add => " install",
        Action::Remove => " uninstall",
    });
    out.push_str(if cask { " --cask" } else { " --formula" });
    for name in names {
        out.push(' ');
        out.push_str(&crate::util::shell_quote(name));
    }
    out
}

/// How long a call may take unless it says otherwise: a cask can be a large
/// download.
#[must_use]
pub const fn default_timeout(action: Action, cask: bool) -> u64 {
    match (action, cask) {
        (Action::Add, true) => 1800,
        _ => 900,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn names_are_formulae_casks_and_taps_and_nothing_else() {
        for good in [
            "ripgrep",
            "python@3.13",
            "gtk+3",
            "visual-studio-code",
            "homebrew/cask/firefox",
            "user/tap/tool",
        ] {
            assert!(valid_name(good), "{good}");
        }
        for bad in [
            "",
            "-force",
            "--cask",
            "a/b/c/d",
            "/usr/bin/x",
            "x;rm",
            "x y",
            "pkg=1.0",
            "../x",
            "x/",
        ] {
            assert!(!valid_name(bad), "{bad}");
        }
        assert!(!valid_name(&"a".repeat(NAME_MAX + 1)));
    }

    #[test]
    fn the_line_shown_is_the_line_run_with_brew_by_its_path() {
        let list = names(&["ripgrep", "python@3.13"]);
        assert_eq!(
            shown(Action::Add, false, &list),
            "brew install --formula ripgrep python@3.13"
        );
        assert_eq!(
            exec(
                Path::new("/opt/homebrew/bin/brew"),
                Action::Remove,
                true,
                &names(&["firefox"])
            ),
            "NONINTERACTIVE=1 HOMEBREW_NO_ENV_HINTS=1 /opt/homebrew/bin/brew uninstall --cask firefox"
        );
    }

    #[test]
    fn a_cask_install_gets_longer() {
        assert_eq!(default_timeout(Action::Add, true), 1800);
        assert_eq!(default_timeout(Action::Add, false), 900);
        assert_eq!(default_timeout(Action::Remove, true), 900);
    }
}
