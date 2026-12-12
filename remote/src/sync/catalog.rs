use anyhow::{Result, ensure};
use omarchycode::Store;
use serde::{Deserialize, Serialize};

use super::state::Identity;

const MAX_ENTRIES: usize = 64;
const MAX_BYTES: usize = 512 * 1024;
pub const REQUEST_LIMIT: usize = MAX_BYTES * 6 + 8192;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub next: i64,
    pub prompts: Vec<String>,
    pub more: bool,
}

impl Page {
    pub fn read(store: &Store, after: i64) -> Result<Self> {
        let mut size = 0_usize;
        let mut prompts = Vec::new();
        let mut next = after;
        let mut more = false;
        for (id, text) in store.prompts_after(after, MAX_ENTRIES + 1)? {
            size = size.saturating_add(text.len());
            if prompts.len() == MAX_ENTRIES || size > MAX_BYTES {
                more = true;
                break;
            }
            next = id;
            prompts.push(text);
        }
        ensure!(!more || !prompts.is_empty(), "Oversized prompt in catalog");
        prompts.reverse();
        Ok(Self {
            next,
            prompts,
            more,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exchange {
    pub id: Identity,
    pub after: i64,
    pub prompts: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub page: Page,
    pub imported: usize,
}

impl Exchange {
    pub fn apply(self, store: &Store) -> Result<Receipt> {
        let mut page = Page::read(store, self.after)?;
        let imported = receive(store, &self.prompts, &mut page.next)?;
        Ok(Receipt { page, imported })
    }
}

pub fn receive(store: &Store, prompts: &[String], cursor: &mut i64) -> Result<usize> {
    if prompts.is_empty() {
        return Ok(0);
    }
    ensure!(prompts.len() <= MAX_ENTRIES, "Too many prompts");
    let bytes = prompts
        .iter()
        .fold(0usize, |n, s| n.saturating_add(s.len()));
    ensure!(bytes <= MAX_BYTES, "Prompt page too large");
    let count = store.import_prompts(prompts)?;
    // Advancing by the insert count could skip a concurrent local edit.
    for (id, body) in store.prompts_after(*cursor, prompts.len())? {
        if !prompts.contains(&body) {
            break;
        }
        *cursor = id;
    }
    Ok(count)
}
