//! A computer with a bit of everything on it, for the first page.
use omarchycode::{
    Source,
    setup::{Account, Agent, Found, T3, Toolbox},
};

/// Each picture, and what is clicked to get there from the one before.
pub const PAGES: &[(&str, &[&str])] = &[
    (
        "welcome-threads",
        &["welcome-threads", "welcome-one-t3-Cursor"],
    ),
    ("welcome-accounts", &["welcome-accounts"]),
    (
        "welcome-skills",
        &[
            "welcome-skills",
            "welcome-skills-claude",
            "welcome-one-claude-humanizer",
        ],
    ),
    ("welcome-move", &["welcome-skills", "welcome-move"]),
];

pub fn everything() -> (Found, Vec<Toolbox>) {
    let agent = |name: &str, command: Option<&str>, threads| Agent {
        name: name.into(),
        command: command.map(str::to_owned),
        threads,
        providers: vec![name.to_lowercase()],
    };
    let account = |name: &str, command: &str, t3| Account {
        id: format!("{t3}:{name}"),
        name: name.into(),
        command: command.into(),
        t3,
    };
    let t3 = T3 {
        threads: 49,
        projects: 14,
        agents: vec![
            agent("Codex", Some("codex"), 27),
            agent("Claude", Some("claude"), 19),
            agent("Cursor", None, 3),
        ],
        running: 2,
        servers: vec!["linear".into()],
        bytes: 7_810_000_000,
        open: true,
    };
    let found = Found {
        t3: Some(t3),
        chats: vec![(Source::Claude, 4), (Source::OpenCode, 1)],
        accounts: vec![
            account("Claude", "claude", true),
            account("Codex", "codex", true),
            account("Codex work", "codex", true),
            account("OpenCode", "opencode", true),
            account("Grok", "grok", false),
        ],
    };
    let names = |all: &[&str]| all.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
    let tools = |agent: &str, name: &str, servers: &[&str], skills: &[&str]| Toolbox {
        agent: agent.into(),
        name: name.into(),
        servers: names(servers),
        skills: names(skills),
        optional: omarchycode::tools::optional(agent),
    };
    let boxes = vec![
        tools(
            "claude",
            "Claude",
            &["context7", "github", "playwright"],
            &["clean-readme", "github-prior-art", "humanizer", "pdf"],
        ),
        tools("codex", "Codex", &["context7", "github"], &["clean-readme"]),
        tools("grok", "Grok", &["github"], &["clean-readme"]),
    ];
    (found, boxes)
}
