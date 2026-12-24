use super::*;
use anyhow::Result;

const REPLY: &str = "Read the **second sentence** first.\n\n```rust\nnever_speak_me();\n```\n\nThen [read the link](https://example.org/private).";

#[test]
fn script_maps_formatted_text_skips_fences_and_ignores_instructions() -> Result<()> {
    let offset = REPLY.find("second").context("offset")?;
    let parts = script::script(REPLY, offset, true)?;
    assert_eq!(parts.len(), 2);
    let first = parts.first().context("first passage")?;
    assert_eq!(first.text, "second sentence first.");
    assert_eq!(first.span.start, offset);
    assert_eq!(
        parts.last().context("last passage")?.text,
        "Then read the link."
    );
    let all = script::script(REPLY, 0, false)?;
    assert!(all.iter().any(|p| p.text.contains("never_speak_me")));
    let text = "mañana [[rate 255]] 🗣";
    let sample = script::script(text, 0, true)?;
    assert!(!sample.first().context("directives")?.text.contains("[["));
    assert!(script::script(text, 3, true).is_err());
    assert!(script::script("```\na\n```", 0, true).is_err());
    Ok(())
}
