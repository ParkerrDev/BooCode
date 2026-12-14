use serde::{Deserialize, Serialize};

pub const PATH: &str = "/v1/run/files";
pub const TYPE: &str = "application/vnd.p3code.turn";
pub const HEADER: usize = 1024 * 1024;
pub const MAX_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_IMAGES: u64 = 10 * 1024 * 1024;
pub const COUNT: usize = 16;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub name: String,
    pub bytes: u64,
    pub digest: String,
}

impl Part {
    pub fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.len() <= 255
            && !self.name.contains(['/', '\\'])
            && !self.name.contains(char::is_control)
            && !matches!(self.name.as_str(), "." | "..")
            && self.digest.len() == 64
            && self
                .digest
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            && self.bytes <= MAX_BYTES
    }
}

pub fn valid(parts: &[Part]) -> bool {
    (1..=COUNT).contains(&parts.len())
        && parts.iter().all(Part::valid)
        && parts.iter().map(|p| p.bytes).sum::<u64>() <= MAX_BYTES
}

#[path = "../src/attachment_type.rs"]
mod attachment_type;

pub fn image(data: &[u8]) -> bool {
    attachment_type::image_type(data).is_some()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header<T> {
    pub id: i64,
    pub body: String,
    pub delivery: T,
    pub files: Vec<Part>,
}
