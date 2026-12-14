use super::{Comparison, Ranking, fetch};
use crate::{Result, Store, check};
use rusqlite::OptionalExtension;
use serde_json::Value;

// The picker asks for the public index without sending local model IDs or account names.
const CATALOG: &str = "\0picker-intelligence-v1";

impl Store {
    /// Public reasoning variants for the model picker. Reuse the last six hours
    /// of measurements across windows, and keep older results when offline.
    /// # Errors
    /// Reports unavailable data when no snapshot exists.
    pub fn model_scores(&self) -> Result<Comparison> {
        if let Some(list) = self.recent_scores()? {
            return Ok(list);
        }
        self.lookup(CATALOG, |_| fetch("", Ranking::Intelligence, 8))
    }

    pub(super) fn recent_scores(&self) -> Result<Option<Comparison>> {
        let key = blake3::hash(CATALOG.as_bytes()).to_hex().to_string();
        let raw: Option<String> = self.db()?.query_row(
            "SELECT result FROM analysis_cache WHERE lookup=? AND
             unixepoch(json_extract(result, '$.retrieved')) BETWEEN unixepoch()-21600 AND unixepoch()",
            [key], |r| r.get(0)
        ).optional()?;
        Ok(raw.map(|v| serde_json::from_str(&v)).transpose()?)
    }
}

pub(super) fn append(all: &mut Option<Comparison>, data: &Value) -> Result<usize> {
    let page = Comparison::parse(data)?;
    if let Some(previous) = all {
        check(
            previous.retrieved == page.retrieved
                && previous.source == page.source
                && previous.version == page.version
                && !page.variants.is_empty(),
            "Artificial Analysis changed while loading. Refresh to retry.",
        )?;
        previous.variants.extend(page.variants);
        Ok(previous.variants.len())
    } else {
        let rows = page.variants.len();
        *all = Some(page);
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn all_pages_share_a_snapshot_and_preserve_unmeasured_tasks() -> anyhow::Result<()> {
        let mut rows = None;
        let one = json!({"source":"test","retrieved_at":"today","models":[
            {"name":"One","values":{(super::super::FRONTIER):0.62,(super::super::TERMINAL):5}}
        ]});
        assert_eq!(append(&mut rows, &one)?, 1);
        let two = json!({"source":"test","retrieved_at":"today","models":[{"name":"Two"}]});
        assert_eq!(append(&mut rows, &two)?, 2);
        let changed =
            json!({"source":"test","retrieved_at":"tomorrow","models":[{"name":"Third"}]});
        assert!(append(&mut rows, &changed).is_err());
        let result = rows.ok_or_else(|| anyhow::anyhow!("missing results"))?;
        assert_eq!(result.variants.len(), 2);
        assert!(
            result
                .report()
                .contains("FrontierCode 2.0 62.0% · Terminal-Bench 4.1 n/a")
        );
        Ok(())
    }
}
