//! What `boocode sudo help` says.

/// The help text, for this version.
#[must_use]
pub fn help() -> String {
    HELP.replace("{version}", env!("CARGO_PKG_VERSION"))
}

const HELP: &str = "\
boocode sudo {version}: run privileged commands on behalf of an AI agent without
showing it your password.

SETUP
  boocode sudo setup              Store your password. Asks once, on the terminal.
  boocode sudo install-claude     Register the MCP server, hooks and skill with Claude Code.
  boocode sudo status             What is configured. Never prints the credential.
  boocode sudo doctor             Check the security posture and report gaps honestly.

USE
  boocode sudo run -- <command>   Run one command with the credential available.
  boocode sudo mcp                Speak MCP on stdin/stdout. Claude Code starts this for you.

CONTAINMENT
  boocode sudo revoke             Destroy the stored credential everywhere. Use after any leak.
  boocode sudo scrub [--paranoid] Filter stdin, removing the credential. Exit 10 if found.
  boocode sudo scrub-transcript   Remove the credential from Claude Code session transcripts.
  boocode sudo audit [-n N]       Show recent privileged actions.
  boocode sudo policy ...         Inspect and edit what the agent is allowed to run.

Run `boocode sudo doctor` after setup. It will tell you what this does not protect
against, which is worth reading before you trust it.
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_help_names_this_version_and_every_command() {
        let text = help();
        assert!(text.starts_with(&format!(
            "boocode sudo {}: run privileged commands",
            env!("CARGO_PKG_VERSION")
        )));
        for command in [
            "setup",
            "install-claude",
            "status",
            "doctor",
            "run --",
            "mcp",
            "revoke",
            "scrub",
            "scrub-transcript",
            "audit",
            "policy",
        ] {
            assert!(
                text.contains(&format!("  boocode sudo {command}")),
                "{command}"
            );
        }
        assert!(text.ends_with("worth reading before you trust it.\n"));
    }
}
