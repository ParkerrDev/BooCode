use crate::{Result, Store, check};

impl Store {
    /// Read opaque delivery receipts for an authenticated sync peer.
    /// # Errors
    /// Returns storage failures.
    pub fn alert_receipts(&self, after: i64) -> Result<Vec<(i64, String)>> {
        let db = self.db()?;
        let mut stmt =
            db.prepare("SELECT id,digest FROM ci_receipts WHERE id>? ORDER BY id LIMIT 256")?;
        Ok(stmt
            .query_map([after], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Suppress duplicate deliveries without copying repository or thread data.
    /// # Errors
    /// Rejects malformed or oversized pages.
    pub fn import_alert_receipts(&self, keys: &[String]) -> Result<()> {
        check(keys.len() <= 256, "Too many alert receipts")?;
        if keys.is_empty() {
            return Ok(());
        }
        self.write(|db| {
            for key in keys {
                check(
                    key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()),
                    "Invalid alert receipt",
                )?;
                db.execute(
                    "INSERT OR IGNORE INTO ci_receipts(digest) VALUES(?)",
                    [key.to_ascii_lowercase()],
                )?;
            }
            Ok(())
        })
    }
}
