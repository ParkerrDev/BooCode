//! Context handoffs between providers. A thread that moves to another
//! provider continues on a branch, and the transcript marks the move with
//! a row like T3 Code's: the two models, whether the move is still pending,
//! and whether the send that carried the context failed.

use crate::branches::{copy_prefix, create, point};
use crate::{Error, Result, Store, check};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::BTreeMap;

/// One side of a handoff: the provider profile and the model it ran, when known.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Endpoint {
    pub provider: String,
    pub model: Option<String>,
}

/// Where a handoff stands, read from the transcript after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferState {
    /// Nothing was sent since the move. The next send carries the context.
    Pending,
    /// A send carried the context and the provider is still working.
    Running,
    /// The new provider answered a send that carried the context.
    Answered,
    /// The send that carried the context failed and nothing answered since.
    Failed,
    /// The send that carried the context ended without a reply or an error.
    Stopped,
}

/// What the latest send that carried the context shared with the new provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Shared {
    pub messages: u32,
    pub bytes: u64,
    pub files: u32,
}

/// A provider change shown in a transcript right after the message it follows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Transfer {
    /// The provider the thread moved from.
    pub sender: String,
    /// The models whose prompts the shared context covers, oldest first, as
    /// in T3 Code's `fromModelSelections`. A pending row names only the
    /// latest, as T3's does.
    pub from: Vec<Endpoint>,
    pub to: Endpoint,
    pub state: TransferState,
    pub shared: Option<Shared>,
    /// Sends that carried the context: more than one after a failed send.
    pub attempts: u32,
}

/// The selection a prompt was sent with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PromptModel {
    pub provider: String,
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// Copy handoff details and prompt selections with the messages a branch copies.
pub(crate) fn copy_details(db: &Connection, origin: i64, thread: i64, cutoff: i64) -> Result<()> {
    db.execute(
        "INSERT INTO transfer_details(message,sender_model,shared_messages,shared_bytes,shared_files)
         SELECT n.id,d.sender_model,d.shared_messages,d.shared_bytes,d.shared_files
         FROM messages m JOIN transfer_details d ON d.message=m.id
         JOIN messages n ON n.source=printf('fork:%d:%d',?1,m.id)
         WHERE m.thread=?2 AND m.id<=?3",
        params![thread, origin, cutoff],
    )?;
    db.execute(
        "INSERT INTO prompt_models(message,provider,model,effort)
         SELECT n.id,p.provider,p.model,p.effort FROM messages m JOIN prompt_models p ON p.message=m.id
         JOIN messages n ON n.source=printf('fork:%d:%d',?1,m.id)
         WHERE m.thread=?2 AND m.id<=?3",
        params![thread, origin, cutoff],
    )?;
    Ok(())
}

/// Record the selection a prompt goes out with, and what a send that carries
/// a handoff's context shares, until the new provider has answered.
pub(crate) fn record_send(
    db: &Connection,
    (thread, prompt): (i64, i64),
    shared: Shared,
) -> Result<()> {
    db.execute(
        "INSERT INTO prompt_models(message,provider,model,effort)
         SELECT ?2,provider,(SELECT model FROM thread_models WHERE thread=?1),
                (SELECT level FROM thread_effort WHERE thread=?1) FROM threads WHERE id=?1",
        params![thread, prompt],
    )?;
    let open: Option<i64> = db
        .query_row(
            "SELECT p.message FROM provider_transfers p JOIN messages m ON m.id=p.message
             WHERE m.thread=?1 AND m.id<?2 AND p.sender!=p.recipient AND NOT EXISTS(SELECT 1 FROM messages a
               WHERE a.thread=?1 AND a.id>p.message AND a.role='assistant')
             ORDER BY m.id DESC LIMIT 1",
            params![thread, prompt],
            |r| r.get(0),
        )
        .optional()?;
    let Some(message) = open else { return Ok(()) };
    let bytes = i64::try_from(shared.bytes)
        .map_err(|_| Error::Invalid("Shared context is too large to record".into()))?;
    db.execute(
        "INSERT INTO transfer_details(message,shared_messages,shared_bytes,shared_files)
         VALUES(?1,?2,?3,?4) ON CONFLICT(message) DO UPDATE SET
         shared_messages=excluded.shared_messages,shared_bytes=excluded.shared_bytes,
         shared_files=excluded.shared_files",
        // The file check after this one gives an oversized draft its message.
        params![message, shared.messages, bytes, shared.files.min(1024)],
    )?;
    Ok(())
}

fn state(sent: bool, answered: bool, running: bool, stopped: Option<bool>) -> TransferState {
    match (sent, answered, running, stopped) {
        (false, ..) => TransferState::Pending,
        (true, true, ..) => TransferState::Answered,
        (true, false, true, _) => TransferState::Running,
        (true, false, false, Some(false)) => TransferState::Failed,
        (true, false, false, _) => TransferState::Stopped,
    }
}

fn shared(messages: Option<u32>, bytes: Option<i64>, files: Option<u32>) -> Option<Shared> {
    Some(Shared {
        messages: messages?,
        bytes: u64::try_from(bytes?).ok()?,
        files: files.unwrap_or_default(),
    })
}

fn transfer_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<(i64, Transfer)> {
    let sent: bool = r.get(5)?;
    let sender: String = r.get(1)?;
    Ok((
        r.get(0)?,
        Transfer {
            from: vec![Endpoint {
                provider: sender.clone(),
                model: r.get(2)?,
            }],
            sender,
            to: Endpoint {
                provider: r.get(3)?,
                model: r.get(4)?,
            },
            state: state(sent, r.get(6)?, r.get(8)?, r.get(7)?),
            shared: shared(r.get(9)?, r.get(10)?, r.get(11)?),
            attempts: r.get(12)?,
        },
    ))
}

const TRANSFERS: &str = "SELECT p.message,p.sender,d.sender_model,p.recipient,
   CASE WHEN f.id IS NULL THEN (SELECT model FROM thread_models WHERE thread=?1)
        ELSE (SELECT model FROM prompt_models WHERE message=f.id) END,
   f.id IS NOT NULL,
   EXISTS(SELECT 1 FROM messages a WHERE a.thread=?1 AND a.id>p.message AND a.role='assistant'),
   (SELECT e.body='Stopped' FROM messages e WHERE e.thread=?1 AND e.id>p.message
      AND e.role='error' ORDER BY e.id DESC LIMIT 1),
   t.status='running',d.shared_messages,d.shared_bytes,d.shared_files,
   (SELECT count(*) FROM messages u WHERE u.thread=?1 AND u.role='user' AND u.id>p.message
      AND NOT EXISTS(SELECT 1 FROM messages a WHERE a.thread=?1 AND a.role='assistant'
        AND a.id>p.message AND a.id<u.id))
 FROM provider_transfers p JOIN messages m ON m.id=p.message JOIN threads t ON t.id=m.thread
 LEFT JOIN transfer_details d ON d.message=p.message
 LEFT JOIN messages f ON f.id=(SELECT min(id) FROM messages
   WHERE thread=?1 AND id>p.message AND role='user')
 WHERE m.thread=?1 AND (?2 IS NULL OR m.id<?2) AND p.sender!=p.recipient
 ORDER BY m.id DESC LIMIT 128";

/// Prompts up to a handoff that the recipient never answered, within the
/// recent messages a send shares: T3 Code's runs since the target last saw
/// the thread.
const COVERED: &str = "SELECT p.provider,p.model FROM messages u
   JOIN prompt_models p ON p.message=u.id
 WHERE u.thread=?1 AND u.id<=?2 AND u.role='user'
   AND u.id>=coalesce((SELECT min(id) FROM (SELECT id FROM messages
     WHERE thread=?1 AND id<=?2 AND role!='error' ORDER BY id DESC LIMIT 32)),0)
   AND u.id>coalesce((SELECT max(v.id) FROM messages v JOIN prompt_models q ON q.message=v.id
     WHERE v.thread=?1 AND v.id<=?2 AND q.provider=?3 AND EXISTS(SELECT 1 FROM messages a
       WHERE a.thread=?1 AND a.role='assistant' AND a.id>v.id AND a.id<=?2
       AND NOT EXISTS(SELECT 1 FROM messages w WHERE w.thread=?1 AND w.role='user'
         AND w.id>v.id AND w.id<a.id))),0)
 ORDER BY u.id LIMIT 32";

/// The distinct models the shared context covers, oldest first and at most
/// eight, and the model of the latest prompt.
fn covered(
    db: &Connection,
    (thread, message): (i64, i64),
    recipient: &str,
) -> Result<(Vec<Endpoint>, Option<Endpoint>)> {
    let mut query = db.prepare_cached(COVERED)?;
    let rows = query.query_map(params![thread, message, recipient], |r| {
        Ok(Endpoint {
            provider: r.get(0)?,
            model: r.get(1)?,
        })
    })?;
    let (mut models, mut latest) = (Vec::new(), None);
    for row in rows.take(32) {
        let end = row?;
        if models.len() < 8 && !models.contains(&end) {
            models.push(end.clone());
        }
        latest = Some(end);
    }
    Ok((models, latest))
}

/// Name the covered models on each row. Rows from before prompts recorded
/// their model keep the sender and its model.
fn name_sources(db: &Connection, thread: i64, rows: &mut BTreeMap<i64, Transfer>) -> Result<()> {
    for (message, t) in rows.iter_mut().take(128) {
        let (models, latest) = covered(db, (thread, *message), &t.to.provider)?;
        if t.state == TransferState::Pending {
            if let Some(end) = latest.filter(|e| e.provider == t.sender) {
                t.from = vec![end];
            }
        } else if !models.is_empty() {
            t.from = models;
        }
    }
    Ok(())
}

impl Store {
    /// Provider changes immediately after the corresponding visible messages.
    /// # Errors
    /// Returns a storage error if the transcript cannot be read.
    pub fn transfers(&self, thread: i64, before: Option<i64>) -> Result<BTreeMap<i64, Transfer>> {
        let db = self.db()?;
        let mut query = db.prepare(TRANSFERS)?;
        let rows = query.query_map(params![thread, before], transfer_row)?;
        let mut rows = rows.collect::<rusqlite::Result<_>>()?;
        name_sources(&db, thread, &mut rows)?;
        Ok(rows)
    }

    /// The selection each prompt on a page was sent with, and the prompt before the page.
    /// # Errors
    /// Returns a storage error if the transcript cannot be read.
    pub fn prompt_models(
        &self,
        thread: i64,
        before: Option<i64>,
    ) -> Result<BTreeMap<i64, PromptModel>> {
        let db = self.db()?;
        let mut query = db.prepare(
            "SELECT p.message,p.provider,p.model,p.effort FROM prompt_models p
             JOIN messages m ON m.id=p.message
             WHERE m.thread=?1 AND (?2 IS NULL OR m.id<?2) ORDER BY m.id DESC LIMIT 129",
        )?;
        let rows = query.query_map(params![thread, before], |r| {
            Ok((
                r.get(0)?,
                PromptModel {
                    provider: r.get(1)?,
                    model: r.get(2)?,
                    effort: r.get(3)?,
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Continue the visible transcript with another provider, leaving the original
    /// provider session, permissions and working history on its original thread.
    /// Before anything is sent, choosing again retargets the same branch, and
    /// choosing the provider it came from hides the row, as in T3 Code.
    /// # Errors
    /// Rejects stale or running threads, delegated tasks and invalid model choices.
    pub fn handoff(
        &self,
        origin: i64,
        expected: &str,
        provider: &str,
        (model, effort): (Option<&str>, Option<&str>),
    ) -> Result<i64> {
        let mut next = self.profile(provider)?;
        if let Some(value) = model {
            next.apply_model(value)?;
        }
        if let Some(level) = effort {
            check(model.is_some(), "Choose a model first")?;
            next.apply_effort(level)?;
        }
        self.write(|db| {
            let old = Self::stored_thread(db, origin)?;
            check(
                old.parent.is_none() && old.provider == expected && expected != provider,
                "Reopen the original thread to hand it off",
            )?;
            check(
                old.status != "running",
                "Stop the agent before handing it off",
            )?;
            let last: i64 = db
                .query_row(
                    "SELECT max(id) FROM messages WHERE thread=?",
                    [origin],
                    |r| r.get::<_, Option<i64>>(0),
                )?
                .ok_or_else(|| Error::Invalid("No messages to hand off".into()))?;
            let pending = db
                .query_row(
                    "SELECT 1 FROM provider_transfers WHERE message=?",
                    [last],
                    |r| r.get::<_, i64>(0),
                )
                .optional()?;
            let id = if pending.is_some() {
                retarget(db, (origin, last), provider)?;
                origin
            } else {
                branch(
                    db,
                    (origin, last),
                    (expected, provider),
                    old.model.as_deref(),
                )?
            };
            select(db, id, model, effort)?;
            Ok(id)
        })
    }
}

/// A new branch for the other provider, marked after the last copied message.
fn branch(
    db: &Connection,
    (origin, last): (i64, i64),
    (sender, recipient): (&str, &str),
    sender_model: Option<&str>,
) -> Result<i64> {
    let end = point(db, last, None, false)?;
    let id = create(db, last, &end, "branch")?;
    copy_prefix(db, origin, id, last)?;
    db.execute(
        "UPDATE threads SET provider=? WHERE id=?",
        params![recipient, id],
    )?;
    db.execute(
        "INSERT INTO provider_transfers(message,sender,recipient)
         SELECT max(id),?,? FROM messages WHERE thread=?",
        params![sender, recipient, id],
    )?;
    db.execute(
        "INSERT INTO transfer_details(message,sender_model)
         SELECT max(id),? FROM messages WHERE thread=?",
        params![sender_model, id],
    )?;
    Ok(id)
}

/// Move a pending handoff to another provider. Back to the provider it came
/// from, the row hides and keeps its place, so choosing again shows it again.
fn retarget(db: &Connection, (thread, last): (i64, i64), provider: &str) -> Result<()> {
    db.execute(
        "UPDATE threads SET provider=? WHERE id=?",
        params![provider, thread],
    )?;
    db.execute(
        "UPDATE provider_transfers SET recipient=? WHERE message=?",
        params![provider, last],
    )?;
    Ok(())
}

fn select(db: &Connection, id: i64, model: Option<&str>, effort: Option<&str>) -> Result<()> {
    db.execute("DELETE FROM thread_speed WHERE thread=?", [id])?;
    crate::model::write_model(db, id, model)?;
    if let Some(level) = effort {
        db.execute(
            "INSERT INTO thread_effort(thread,level) VALUES(?,?)",
            params![id, level],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_follow_the_transcript_after_the_row() {
        use TransferState::{Answered, Failed, Pending, Running, Stopped};
        assert_eq!(state(false, false, true, None), Pending);
        assert_eq!(state(true, false, true, Some(false)), Running);
        assert_eq!(state(true, true, false, Some(false)), Answered);
        assert_eq!(state(true, false, false, Some(false)), Failed);
        assert_eq!(state(true, false, false, Some(true)), Stopped);
        assert_eq!(state(true, false, false, None), Stopped);
    }

    #[test]
    fn the_row_names_the_model_each_side_ran() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::write(
            dir.path().join("providers.json"),
            r#"[{"name":"Echo","command":"cat"},{"name":"Pi","command":"pi"}]"#,
        )?;
        let store = Store::at(dir.path())?;
        let id = store.thread(1, "Echo", None)?;
        store.write(|db| {
            db.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?1,'user','hi'),(?1,'assistant','hello')",
                [id],
            )?;
            db.execute("INSERT INTO thread_models(thread,model) VALUES(?,'echo-1')", [id])?;
            Ok(())
        })?;
        let branch = store.handoff(id, "Echo", "Pi", (Some("lab/pi-2"), None))?;
        let rows = store.transfers(branch, None)?;
        let row = rows.values().next().ok_or(Error::Invalid("row".into()))?;
        let from: Vec<_> = row.from.iter().map(|e| e.model.as_deref()).collect();
        assert_eq!((row.sender.as_str(), from), ("Echo", vec![Some("echo-1")]));
        assert_eq!(row.to.model.as_deref(), Some("lab/pi-2"));
        // An unknown destination leaves the pending row where it was.
        assert!(store.handoff(branch, "Pi", "Nope", (None, None)).is_err());
        assert_eq!(store.transfers(branch, None)?.len(), 1);
        assert_eq!(store.handoff(branch, "Pi", "Echo", (None, None))?, branch);
        assert!(store.transfers(branch, None)?.is_empty());
        assert_eq!(store.thread_by_id(branch)?.model, None);
        Ok(())
    }
}
