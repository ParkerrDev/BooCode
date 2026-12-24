//! Which system this is: Omarchy on Linux, or macOS.
//!
//! The broker, the scrubber, the policy and the hooks are the same on both.
//! What differs is where the credential is kept, which tools the agent is
//! offered, and how a package or a root-owned file is put in place, and every
//! one of those asks this module rather than testing the target itself.
//!
//! [`Platform::current`] is decided when the program is compiled. The rest of
//! the code takes a [`Platform`] as a value wherever it can, so the tests on
//! either system can check what the other one would say.

/// The systems BooCode knows how to work on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// Omarchy, on Arch Linux: Omarchy's own commands, pacman and the AUR,
    /// the login keyring over the Secret Service.
    Omarchy,
    /// macOS: Homebrew, the login Keychain, `/etc` and `/Library`.
    Mac,
}

impl Platform {
    /// The system this program was built for.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Platform::Mac
        } else {
            Platform::Omarchy
        }
    }

    /// Whether Omarchy's own tools (`omarchy_commands`, `omarchy_run`) are
    /// offered here.
    #[must_use]
    pub const fn has_omarchy_tools(self) -> bool {
        matches!(self, Platform::Omarchy)
    }

    /// The tools that run something with the credential, as a message to the
    /// agent lists them.
    #[must_use]
    pub const fn running_tools(self) -> &'static str {
        match self {
            Platform::Omarchy => "sudo_run, omarchy_run, pkg, root_file, run_with_password",
            Platform::Mac => "sudo_run, pkg, root_file, run_with_password",
        }
    }

    /// The same tools, for a hook that names them by their full names.
    #[must_use]
    pub const fn running_tools_qualified(self) -> &'static str {
        match self {
            Platform::Omarchy => "sudo_run, omarchy_run, pkg, root_file or run_with_password",
            Platform::Mac => "sudo_run, pkg, root_file or run_with_password",
        }
    }

    /// The two lines of `boocode sudo setup`'s banner that say what the password is
    /// for here.
    #[must_use]
    pub const fn setup_scope(self) -> [&'static str; 2] {
        match self {
            Platform::Omarchy => [
                "Omarchy (Omarchy's own commands, packages, sudo, ssh, gpg, anything that",
                "prompts) without ever showing the password to the model.\n",
            ],
            Platform::Mac => [
                "this Mac (sudo, root-owned files, the odd Homebrew cask, ssh, gpg, anything",
                "that prompts) without ever showing the password to the model.\n",
            ],
        }
    }

    /// The name of the place the credential is kept, as a person would say it.
    #[must_use]
    pub const fn keystore_words(self) -> &'static str {
        match self {
            Platform::Omarchy => "Omarchy's login keyring",
            Platform::Mac => "the login Keychain",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_omarchy_tools_are_offered_on_omarchy_alone() {
        assert!(Platform::Omarchy.has_omarchy_tools());
        assert!(!Platform::Mac.has_omarchy_tools());
    }

    #[test]
    fn this_build_knows_which_system_it_is_for() {
        let expected = if cfg!(target_os = "macos") {
            Platform::Mac
        } else {
            Platform::Omarchy
        };
        assert_eq!(Platform::current(), expected);
    }
}
