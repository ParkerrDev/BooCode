//! What each tool is called, what it is for and what it takes.
use crate::Result;
use serde::Deserialize;
use serde_json::Value;

/// For tools that take nothing.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Nothing {}

/// Every tool, in the order a person would think of them.
pub(super) fn tools() -> Result<Vec<Value>> {
    Ok(serde_json::from_str(include_str!("tools.json"))?)
}
