//! What was done with which secret, one JSON line each, in
//! `~/.local/state/keep/audit.jsonl`. Names and outcomes only: a value is
//! never written, and every line is scrubbed of the values anyway.

use crate::paths;
use crate::scrub::Scrubbers;
use serde_json::{json, Value};
use std::io::Write as _;

/// The time now, as an RFC 3339 string in UTC.
#[must_use]
pub fn now() -> String {
    boocode_sudo::audit::now_rfc3339()
}

/// Add one line. A log that cannot be written does not stop the work, but the
/// caller is told.
///
/// # Errors
///
/// When the directory or the file cannot be written.
pub fn record(
    action: &str,
    name: &str,
    outcome: &str,
    detail: &Value,
    scrub: &Scrubbers,
) -> std::io::Result<()> {
    let dir = paths::state_dir();
    paths::private_dir(&dir)?;
    let line = json!({
        "at": now(),
        "action": action,
        "name": name,
        "outcome": outcome,
        "detail": detail,
    })
    .to_string();
    let line = scrub.text(&line);
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("audit.jsonl"))?;
    {
        use std::os::unix::fs::PermissionsExt as _;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    writeln!(file, "{line}")
}

/// The last `limit` lines, newest last.
#[must_use]
pub fn tail(limit: usize) -> Vec<Value> {
    let Ok(text) = std::fs::read_to_string(paths::state_dir().join("audit.jsonl")) else {
        return Vec::new();
    };
    let lines: Vec<&str> = text.lines().collect();
    let skip = lines.len().saturating_sub(limit);
    lines
        .iter()
        .skip(skip)
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}
