use super::{Origin, Skill, disk, probe, servers, speak};
use anyhow::{Context, Result};
use serde_json::json;
use std::path::PathBuf;

fn skill(name: &str) -> Skill {
    Skill {
        name: name.into(),
        detail: String::new(),
        origin: Origin::Personal,
        path: Some(PathBuf::from(format!("/skills/{name}/SKILL.md"))),
    }
}

#[test]
fn a_header_reads_quoted_folded_and_hidden_values() -> Result<()> {
    let plain =
        disk::header("---\nname: review\ndescription: Look: closely\n---\n# Body\nname: x\n")
            .context("plain")?;
    assert_eq!(plain.name.as_deref(), Some("review"));
    assert_eq!(plain.detail, "Look: closely");
    assert!(!plain.hidden);
    let folded = disk::header(
        "---\nname: \"two words\"\ndescription: >-\n  First line\n  and second.\nuser-invocable: False\n---\n",
    )
    .context("folded")?;
    assert_eq!(folded.name.as_deref(), Some("two words"));
    assert_eq!(folded.detail, "First line and second.");
    assert!(folded.hidden);
    assert_eq!(disk::header("# No header"), None);
    Ok(())
}

#[test]
fn skills_in_a_project_come_before_and_hide_the_same_name() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for (folder, name, text) in [
        ("a", "a", "---\nname: a\ndescription: One\n---\n"),
        ("b", "b", "---\ndescription: No name\n---\n"),
        ("c", "c", "---\nname: c\nuser-invocable: false\n---\n"),
        ("d", "d", "no header"),
    ] {
        let at = dir.path().join(folder);
        std::fs::create_dir(&at)?;
        std::fs::write(at.join("SKILL.md"), text)?;
        assert!(at.ends_with(name));
    }
    let found = disk::folder(dir.path(), Origin::Project, None);
    let names: Vec<_> = found.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["a", "b"]);
    let within = disk::folder(dir.path(), Origin::App, Some("tools"));
    assert_eq!(within.first().map(|s| s.name.as_str()), Some("tools:a"));
    Ok(())
}

#[test]
fn claude_rows_split_into_skills_and_commands() {
    let rows = [
        json!({"name":"keep","description":"Passwords (user)","source":"user","descriptionEnding":" (user)"}),
        json!({"name":"design:review","description":"From a plugin"}),
        json!({"name":"code-review","description":"Review the diff","argumentHint":"[level]"}),
        json!({"name":"config","description":"Open settings"}),
        json!({"name":"__hidden","description":""}),
        json!({"name":"tools:fix (MCP)","description":"A prompt"}),
    ];
    let (skills, commands) = probe::split(&rows, &[skill("keep")]);
    let names: Vec<_> = skills.iter().map(|s| (s.name.as_str(), s.origin)).collect();
    assert_eq!(
        names,
        [("keep", Origin::Personal), ("design:review", Origin::App)]
    );
    assert_eq!(skills.first().map(|s| s.detail.as_str()), Some("Passwords"));
    assert!(skills.first().is_some_and(|s| s.path.is_some()));
    let commands: Vec<_> = commands.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(commands, ["code-review", "tools:fix (MCP)"]);
}

#[test]
fn a_codex_row_keeps_its_scope_and_leaves_out_what_is_off() -> Result<()> {
    let row = json!({"name":"docs","description":"Long","interface":{"shortDescription":"Short"},
        "scope":"system","path":"/x/SKILL.md","enabled":true});
    let found = probe::codex_skill(&row).context("skill")?;
    assert_eq!(
        (found.origin, found.detail.as_str()),
        (Origin::System, "Short")
    );
    assert_eq!(
        probe::codex_skill(&json!({"name":"docs","enabled":false})),
        None
    );
    Ok(())
}

#[test]
fn a_server_never_shows_more_than_its_program_or_host() {
    let text = "[mcp_servers.search]\ncommand = \"/usr/bin/search-mcp\"\nargs = [\"--key\", \"made-up\"]\n\
        [mcp_servers.search.env]\nTOKEN = \"made-up\"\ncommand = \"nope\"\n\
        [mcp_servers.late]\ncommand = \"/usr/bin/mcp-lazy\"\nargs = [\"--name\", \"late\", \"--\", \"/usr/bin/late-mcp\", \"made-up\"]\n\
        [mcp_servers.\"far-away\"]\nurl = \"https://me:made-up@host.example/path?key=made-up\"\nenabled = false\n[other]\ncommand = \"x\"\n";
    let found = servers::tables(text);
    let seen: Vec<_> = found
        .iter()
        .map(|s| (s.name.as_str(), s.runs.as_str(), s.on))
        .collect();
    assert_eq!(
        seen,
        [
            ("far-away", "https://host.example", false),
            ("late", "late-mcp", true),
            ("search", "search-mcp", true)
        ]
    );
    let lazy = ["--name", "late", "--", "/usr/bin/late-mcp", "made-up"];
    let both = json!({"mcpServers":{
        "one": {"command": "/usr/bin/mcp-lazy", "args": lazy},
        "two": {"command": ["mcp-lazy", "--", "node", "made-up"]}
    }});
    let runs: Vec<_> = servers::listed(both.get("mcpServers"), false)
        .into_iter()
        .map(|s| s.runs)
        .collect();
    assert_eq!(runs, ["late-mcp", "node"]);
    assert!(!format!("{found:?}").contains("made-up"));
}

#[test]
fn claude_gets_the_last_skill_as_its_own_part() {
    let known = [skill("keep"), skill("review")];
    let said = |text: &str| speak::said("claude", text, &known);
    let one = said("$keep save the wifi password");
    assert_eq!(one.text, "");
    assert_eq!(one.command.as_deref(), Some("/keep save the wifi password"));
    let two = said("With $review, then run $keep.");
    assert_eq!(two.text, "With /review, then run /keep.");
    assert_eq!(two.command.as_deref(), Some("/keep ."));
    for plain in ["It costs $20", "echo $HOME", "a$keep", "$unknown thing"] {
        let same = said(plain);
        assert_eq!((same.text.as_str(), same.command), (plain, None));
    }
}

#[test]
fn other_agents_are_pointed_at_the_instructions_once() {
    let known = [skill("keep")];
    let said = speak::said("opencode", "$keep then $keep again", &known);
    assert_eq!(said.command, None);
    assert_eq!(
        said.text,
        "$keep then $keep again\n\n[The user invoked the skill keep. Follow the instructions at: /skills/keep/SKILL.md]"
    );
}
