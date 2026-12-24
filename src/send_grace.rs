pub const MAX_PROMPT_BYTES: usize = 128 * 1024;

/// Local commands never start a model turn.
#[must_use]
pub fn local_prompt(body: &str) -> bool {
    matches!(body.split_whitespace().next(), Some("/brain" | "/github"))
}
