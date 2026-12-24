// A snapshot exists only in the gateway that owns the run. It is never history.
use serde::{Deserialize, Serialize};

pub const PREVIEW_BYTES: usize = 1200;

#[derive(Clone, Default, Deserialize, Serialize)]
pub struct Activity {
    pub preview: String,
    pub clipped: bool,
    pub tools: u32,
    pub completed: u32,
    pub problems: u32,
    pub last_tool: String,
    pub review: Option<Review>,
    pub waiting: bool,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Review {
    pub ticket: String,
    pub what: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub id: i64,
    pub turn: String,
    pub ticket: String,
    pub allow: bool,
}
