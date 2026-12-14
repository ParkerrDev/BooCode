pub const MAX_PROMPT_BYTES: usize = 128 * 1024;

/// Time to withdraw a prompt before any interaction with a provider.
pub const SEND_GRACE: std::time::Duration = std::time::Duration::from_secs(3);

/// Local commands never start a model turn and run outside the send timer.
#[must_use]
pub fn local_prompt(body: &str) -> bool {
    matches!(body.split_whitespace().next(), Some("/brain" | "/github"))
}
