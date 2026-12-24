//! Accounts of one provider, kept as one pool: the picker shows the provider
//! once, and a thread moves inside the pool before it leaves it.
use crate::Profile;
use std::path::Path;

/// Provider tools that can hold several accounts, and what people call them.
const FAMILIES: [(&str, &str); 6] = [
    ("codex", "OpenAI"),
    ("claude", "Claude"),
    ("opencode", "OpenCode"),
    ("agy", "Antigravity"),
    ("grok", "Grok"),
    ("bs", "Brainshell"),
];

impl Profile {
    /// Whether this is the ChatGPT website, driven through a browser window.
    #[must_use]
    pub fn web_chat(&self) -> bool {
        let words = ["tool", "chat", "ask"];
        self.args.iter().map(String::as_str).eq(words)
    }

    /// The pool this account belongs to. A tool nobody knows is a pool of its
    /// own, because two profiles of one script can be different providers.
    #[must_use]
    pub fn pool(&self) -> String {
        let command = Path::new(&self.command)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let web =
            self.name == "ChatGPT" && matches!(command, "tasto" | "omarchycode" | "pbraincode");
        let command = if web { "codex" } else { command };
        FAMILIES
            .iter()
            .find(|(tool, _)| *tool == command)
            .map_or_else(|| self.name.clone(), |(tool, _)| (*tool).to_owned())
    }
}

/// What to call a pool that holds more than one account.
#[must_use]
pub fn pool_name(pool: &str) -> &str {
    FAMILIES
        .iter()
        .find(|(tool, _)| *tool == pool)
        .map_or(pool, |(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str, command: &str) -> Profile {
        Profile {
            name: name.into(),
            command: command.into(),
            args: vec![],
            home: None,
            usage_file: None,
            usage_account: None,
        }
    }

    #[test]
    fn accounts_of_one_tool_share_a_pool_and_scripts_do_not() {
        assert_eq!(profile("Codex", "codex").pool(), "codex");
        assert_eq!(profile("Work", "/usr/bin/codex").pool(), "codex");
        assert_eq!(profile("ChatGPT", "tasto").pool(), "codex");
        assert_eq!(profile("Other", "tasto").pool(), "Other");
        assert_eq!(profile("One", "python3").pool(), "One");
        assert_eq!(pool_name("codex"), "OpenAI");
        assert_eq!(pool_name("One"), "One");
    }
}
