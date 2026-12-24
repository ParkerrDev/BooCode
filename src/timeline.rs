use crate::{Result, Store, check};
use rusqlite::params;

#[derive(Clone)]
pub struct TurnPreview {
    pub prompt: String,
    pub reply: Option<String>,
    pub before: Option<i64>,
}

impl Store {
    /// Prompt anchors for navigation across desktop pages, in conversation order.
    /// # Errors
    /// Reports storage errors.
    pub fn turn_anchors(&self, thread: i64) -> Result<Vec<i64>> {
        let db = self.db()?;
        let mut query = db.prepare(
            "SELECT id FROM messages WHERE thread=? AND role='user' ORDER BY id DESC LIMIT 4096",
        )?;
        let mut ids = query
            .query_map([thread], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        ids.reverse();
        Ok(ids)
    }

    /// Fetch just the hovered turn and a page cursor that keeps the prompt in view.
    /// # Errors
    /// Rejects stale, foreign or non-user anchors.
    pub fn turn_preview(&self, thread: i64, anchor: i64) -> Result<TurnPreview> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let (prompt,reply)=tx.query_row(
            "SELECT substr(body,1,1500),
             (SELECT substr(body,1,1500) FROM messages WHERE thread=?1 AND id>?2
                AND id<coalesce((SELECT min(id) FROM messages WHERE thread=?1 AND role='user' AND id>?2),9223372036854775807)
                AND role='assistant' AND length(trim(body,char(9,10,13,32)))>0 ORDER BY id DESC LIMIT 1)
             FROM messages WHERE thread=?1 AND role='user' AND id=?2",
            params![thread,anchor],|r| Ok((r.get(0)?,r.get(1)?)))?;
        let mut q = tx.prepare(
            "SELECT id,length(cast(body AS blob)) FROM messages
             WHERE thread=? AND id>=? ORDER BY id LIMIT 33",
        )?;
        let range = q.query_map(params![thread, anchor], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })?;
        let mut bytes = 0i64;
        let mut before = None;
        for (i, row) in range.enumerate().take(33) {
            let (id, len) = row?;
            bytes = bytes.saturating_add(len);
            if i == 32 || bytes > 32 * 1024 * 1024 {
                check(i > 0, "Message exceeds the desktop page limit")?;
                before = Some(id);
                break;
            }
        }
        Ok(TurnPreview {
            prompt,
            reply,
            before,
        })
    }
}
