//! The programs that let agents do more than write code: root commands,
//! passwords, two-factor codes, mail and sign-ups. keep, agent-browser and the
//! sync come with `BooCode` (`integrations/`). The others are the person's own
//! programs. This only says which are here.
use crate::companion;

/// One of them, and what an agent reaches it by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Helper {
    /// The name of its MCP server, or empty when agents do not call it.
    pub server: &'static str,
    pub program: &'static str,
    /// What agents can do with it, as a person says it.
    pub title: &'static str,
    pub about: &'static str,
}

impl Helper {
    #[must_use]
    pub fn installed(&self) -> bool {
        companion::find(self.program, "").is_some()
    }
}

pub const HELPERS: [Helper; 6] = [
    Helper {
        server: "",
        program: "omarchycode",
        title: "Run commands as root",
        about: "BooCode types your password for them. They never see it, and every command is logged.",
    },
    Helper {
        server: "keep",
        program: "keep",
        title: "Log in with your passwords",
        about: "BooCode's password manager, keep, fills them in by name, and asks you first where you want that.",
    },
    Helper {
        server: "twofa",
        program: "twofa",
        title: "Pass two-factor checks",
        about: "twofa fills codes from your vault, and those sent by text and mail.",
    },
    Helper {
        server: "protonmail",
        program: "protonmail-mcp",
        title: "Read and send your mail",
        about: "Proton Mail, through the mailbox you are signed in to.",
    },
    Helper {
        server: "accounts",
        program: "accounts",
        title: "Sign up for things",
        about: "accounts fills the form with your details, makes a password and confirms the address.",
    },
    Helper {
        server: "agent-browser",
        program: "agent-browser",
        title: "Use a browser",
        about: "BooCode's own extension drives a signed-in window on the agents' workspace.",
    },
];
