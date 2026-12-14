//! Remember failed count inputs separately from the user's pick history.
use super::{
    Brain, Result, Scope, Store, Value, check, invalid, params, records, reduction, string,
};
use std::collections::BTreeMap;

const WINDOW: u8 = 64;

#[derive(Default, Debug, Clone)]
pub struct FailedCounts(BTreeMap<[u8; 32], u8>);

fn key(root: &str, provider: &str, revision: u64, prompt: &str) -> [u8; 32] {
    let mut hash = blake3::Hasher::new_derive_key("P3 Code local count failure v1");
    hash.update(&revision.to_le_bytes());
    for part in [root, provider, prompt] {
        hash.update(part.as_bytes()).update(&[0]);
    }
    *hash.finalize().as_bytes()
}

impl FailedCounts {
    /// Consecutive failed executions of this exact canonical request and revision.
    #[must_use]
    pub fn attempts(&self, root: &str, provider: &str, revision: u64, prompt: &str) -> u8 {
        if self.0.is_empty() {
            return 0;
        }
        let digest = key(root, provider, revision, prompt);
        self.0.get(&digest).copied().unwrap_or_default()
    }

    pub(super) fn read(db: &rusqlite::Connection, thread: i64) -> Result<Self> {
        let mut stmt = db.prepare(
            "SELECT request,attempts FROM brain_failures WHERE thread=? ORDER BY id DESC LIMIT ?",
        )?;
        let rows = stmt.query_map(params![thread, WINDOW], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(FailedCounts(
            rows.take(usize::from(WINDOW))
                .collect::<rusqlite::Result<_>>()?,
        ))
    }
}

impl Store {
    /// Fetch only the bounded set of failure fingerprints for one conversation.
    /// # Errors
    /// Returns an error if the local database cannot be read.
    pub fn failed_counts(&self, thread: i64) -> Result<FailedCounts> {
        FailedCounts::read(&self.db()?, thread)
    }

    fn save_outcome(&self, scope: &Scope, revision: u64, prompt: &str, passed: bool) -> Result<()> {
        // The thread lock spans the snapshot and this result. Only a retry
        // can have a failure to remove after a successful count.
        if passed && scope.failures.0.is_empty() {
            return Ok(());
        }
        let request = key(&scope.root, &scope.provider, revision, prompt);
        if passed {
            if !scope.failures.0.contains_key(&request) {
                return Ok(());
            }
            self.db()?.execute(
                "DELETE FROM brain_failures WHERE thread=? AND request=?",
                params![scope.thread, request],
            )?;
            return Ok(());
        }
        if super::learning_policy().is_err() {
            return Ok(());
        }
        self.write(|db| {
            db.execute(
                "INSERT OR REPLACE INTO brain_failures(thread,request,attempts)
                 VALUES(?1,?2,min(255,1+coalesce((SELECT attempts FROM brain_failures
                 WHERE thread=?1 AND request=?2),0)))",
                params![scope.thread, request],
            )?;
            db.execute(
                "DELETE FROM brain_failures WHERE id IN (SELECT id FROM brain_failures
                 WHERE thread=? ORDER BY id DESC LIMIT -1 OFFSET ?)",
                params![scope.thread, WINDOW],
            )?;
            Ok(())
        })
    }

    pub(super) async fn run_count(
        &self,
        scope: &Scope,
        prompt: &str,
        expected: Option<u64>,
    ) -> Result<Value> {
        let task =
            reduction::canonical(prompt).ok_or_else(|| invalid("Review the count inputs"))?;
        let revision = match expected {
            Some(revision) => revision,
            None => active_revision(scope, &task.name()).await?,
        };
        let result = self.call_brain(scope, &Brain::Run(prompt.to_owned())).await;
        let verified = result.and_then(|data| {
            check(
                string(&data, "action")? == task.name()
                    && data.get("revision").and_then(Value::as_u64) == Some(revision),
                "Action changed during the read. Discarded the result.",
            )?;
            check(
                string(&data, "text")? == task.answer(&scope.root)?.to_string(),
                "The count disagreed with the current file contents. Discarded the result.",
            )?;
            Ok(data)
        });
        self.save_outcome(scope, revision, prompt, verified.is_ok())?;
        verified.map_err(|error| {
            invalid(&format!(
                "{error} Check the inputs before retrying this count."
            ))
        })
    }
}

async fn active_revision(scope: &Scope, action: &str) -> Result<u64> {
    let rows = records(&scope.root, "actions", &format!("{}-count", scope.id)).await?;
    let mut active = rows.iter().take(4096).filter(|item| {
        item.action == action && matches!(item.status.as_str(), "active" | "optimized")
    });
    let first = active
        .next()
        .ok_or_else(|| invalid("No active Action for this count"))?;
    check(
        first.revision > 0 && active.next().is_none(),
        "Review the current Action revision",
    )?;
    Ok(first.revision)
}
