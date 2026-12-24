use super::*;
use std::os::unix::fs::PermissionsExt;

#[test]
fn speech_loses_its_filler_and_keeps_its_meaning() {
    for (said, meant) in [
        (
            "Um, they need, they need to see, like, every thread.",
            "They need to see, every thread.",
        ),
        ("So, yeah, fix the parser", "Fix the parser"),
        (
            "I like this, and I like that.",
            "I like this, and I like that.",
        ),
        ("Make it very very fast", "Make it very very fast"),
        ("Run `um, x` please", "Run `um, x` please"),
        ("```\num, a a\n```", "```\num, a a\n```"),
        (
            "Use @src/lib.rs, uh, and $keep",
            "Use @src/lib.rs, and $keep",
        ),
        ("The umbrella is errant", "The umbrella is errant"),
        ("Zwei\n\nZeilen", "Zwei\n\nZeilen"),
    ] {
        assert_eq!(tidy(said), meant);
    }
}

#[test]
fn what_a_prompt_names_must_survive() {
    let original = "Fix @src/a.rs with $keep, see https://a.b/c. Costs $5.";
    assert_eq!(
        missing(original, "Fix @src/a.rs. Costs $5"),
        ["$keep", "https://a.b/c"]
    );
    assert_eq!(bare("```md\nFix it\n```"), "Fix it");
    assert_eq!(bare("Run ```x``` now"), "Run ```x``` now");
}

#[test]
fn a_model_gets_the_style_and_the_edits_but_no_thread() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let program = dir.path().join("agent");
    let asked = dir.path().join("asked");
    std::fs::write(
        &program,
        format!(
            "#!/bin/sh\ncat > '{}'\necho '<prompt>Fix it</prompt>'\n",
            asked.display()
        ),
    )?;
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700))?;
    let data = dir.path().join("data");
    std::fs::create_dir(&data)?;
    let profiles = serde_json::json!([{"name": "Agent", "command": program, "args": []}]);
    std::fs::write(data.join("providers.json"), profiles.to_string())?;
    let store = Store::at(&data)?;
    store.set_refine_style("Always in haiku")?;
    store.learn_refine("Fix it now", "Fix it")?;
    store.learn_refine("Same", "Same")?;
    assert_eq!(store.refine_lessons(false)?, 1);
    let ask = Ask {
        prompt: "um fix it".into(),
        change: Some(("Fix".into(), "Longer".into())),
        whole: Some("Say um fix it today".into()),
        with: Preset {
            provider: "Agent".into(),
            ..Preset::default()
        },
        thread: None,
    };
    let done = store.refine(&ask, &AtomicBool::new(false))?;
    assert_eq!(done, "Fix it");
    let text = std::fs::read_to_string(asked)?;
    assert!(text.contains("Always in haiku") && text.contains("They changed it to:\nFix it"));
    assert!(text.contains("Say um fix it today") && text.contains("only that part"));
    assert!(text.contains("The person asks: Longer") && !text.contains("conversation-so-far"));
    assert_eq!(store.snapshot()?.threads.len(), 0);
    assert_eq!(store.refine_lessons(true)?, 0);
    Ok(())
}
