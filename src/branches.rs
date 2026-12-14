use crate::{Result, Store, check, store::validate};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Branch {
    pub thread: i64,
    pub title: String,
    pub origin: Option<i64>,
    pub message: Option<i64>,
    pub version: Option<i64>,
    pub action: String,
}

#[derive(Debug, Clone)]
pub struct BranchStart {
    pub thread: i64,
    pub prompt: Option<String>,
    pub files: Vec<crate::DraftFile>,
}

#[derive(Clone, Copy)]
pub(crate) enum Edit<'a> {
    Set(&'a str),
    Undo,
    Redo,
}

struct Point {
    thread: i64,
    role: String,
    body: String,
    version: i64,
}

fn point(db: &Connection, id: i64, expected: Option<i64>, snapshot: bool) -> Result<Point> {
    let (point, status) = db.query_row(
        "SELECT m.thread,m.role,m.body,coalesce(v.version,0),t.status
         FROM messages m JOIN threads t ON t.id=m.thread
         LEFT JOIN message_versions v ON v.message=m.id WHERE m.id=?",
        [id],
        |r| {
            Ok((
                Point {
                    thread: r.get(0)?,
                    role: r.get(1)?,
                    body: r.get(2)?,
                    version: r.get(3)?,
                },
                r.get::<_, String>(4)?,
            ))
        },
    )?;
    check(
        snapshot || status != "running",
        "Stop the agent before editing this conversation",
    )?;
    check(
        expected.is_none_or(|v| point.version == v),
        "Message changed on another client. Reopen it before saving",
    )?;
    Ok(point)
}

fn pop_edit(db: &Connection, id: i64, redo: bool) -> Result<String> {
    let query = if redo {
        "DELETE FROM redo_edits WHERE id=(SELECT max(id) FROM redo_edits WHERE message=?) RETURNING body"
    } else {
        "DELETE FROM revisions WHERE id=(SELECT max(id) FROM revisions WHERE message=?) RETURNING body"
    };
    db.query_row(query, [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| crate::Error::Invalid("No further revisions".into()))
}

pub(crate) fn revise(
    db: &Connection,
    id: i64,
    expected: Option<i64>,
    edit: Edit<'_>,
) -> Result<()> {
    let old = point(db, id, expected, false)?;
    let body = match edit {
        Edit::Set(text) => {
            if old.role == "assistant" {
                check(
                    !text.trim().is_empty()
                        && text.len() <= crate::MAX_REPLY_BYTES
                        && !text.contains('\0'),
                    "Enter a reply up to 2 MiB without NUL characters",
                )?;
            } else {
                validate(text)?;
            }
            check(old.body != text, "Message is unchanged")?;
            db.execute("DELETE FROM redo_edits WHERE message=?", [id])?;
            text.to_owned()
        }
        Edit::Undo => pop_edit(db, id, false)?,
        Edit::Redo => pop_edit(db, id, true)?,
    };
    let save = if matches!(edit, Edit::Undo) {
        "INSERT INTO redo_edits(message,body) VALUES(?,?)"
    } else {
        "INSERT INTO revisions(message,body) VALUES(?,?)"
    };
    db.execute(save, params![id, old.body])?;
    db.execute("UPDATE messages SET body=? WHERE id=?", params![body, id])?;
    if old.role == "user" {
        Store::title(db, old.thread, id, &body)?;
    }
    Ok(())
}

impl Store {
    /// Restore a message edit after undo, provided no new edit replaced it.
    /// # Errors
    /// Rejects a stale editor, running turn or an exhausted redo stack.
    pub fn redo(&self, id: i64, expected: Option<i64>) -> Result<()> {
        self.write(|db| revise(db, id, expected, Edit::Redo))
    }

    /// Fork through the chosen message, or prepare a new run of its question.
    /// A returned prompt needs explicit dispatch. No agent is started here.
    /// # Errors
    /// Rejects stale edits, missing prompts and attempts to resend an edited reply.
    pub fn branch(
        &self,
        id: i64,
        expected: Option<i64>,
        replacement: Option<&str>,
        resend: bool,
    ) -> Result<BranchStart> {
        self.write(|db| {
            let snapshot = replacement.is_none() && !resend;
            let point = point(db, id, expected, snapshot)?;
            let (cutoff, prompt, action) = if resend {
                retry(db, id, &point, replacement)?
            } else {
                (id, None, "branch")
            };
            let thread = create(db, id, &point, action)?;
            copy_prefix(db, point.thread, thread, cutoff)?;
            if !resend
                && let Some(text) = replacement
                && text != point.body
            {
                let last: i64 = db.query_row(
                    "SELECT max(id) FROM messages WHERE thread=?",
                    [thread],
                    |r| r.get(0),
                )?;
                revise(db, last, Some(0), Edit::Set(text))?;
            }
            let files = if resend {
                crate::DraftFile::retry(db, cutoff.saturating_add(1))?
            } else {
                Vec::new()
            };
            Ok(BranchStart {
                thread,
                prompt,
                files,
            })
        })
    }

    /// Return the origin and fork points for one conversation family in creation order.
    /// # Errors
    /// Reports a missing conversation or storage failure.
    pub fn branches(&self, thread: i64, after: i64) -> Result<Vec<Branch>> {
        let db = self.db()?;
        let root: i64 = db.query_row(
            "SELECT coalesce(b.root,t.id) FROM threads t LEFT JOIN conversation_branches b
             ON b.thread=t.id WHERE t.id=?",
            [thread],
            |r| r.get(0),
        )?;
        let mut stmt = db.prepare(
            "SELECT t.id,t.title,b.origin,b.message,b.version,coalesce(b.action,'original')
             FROM threads t LEFT JOIN conversation_branches b ON b.thread=t.id
             WHERE t.id>?2 AND (t.id=?1 OR t.id IN
             (SELECT thread FROM conversation_branches WHERE root=?1 AND thread>?2))
             ORDER BY t.id LIMIT 100",
        )?;
        Ok(stmt
            .query_map(params![root, after], |r| {
                Ok(Branch {
                    thread: r.get(0)?,
                    title: r.get(1)?,
                    origin: r.get(2)?,
                    message: r.get(3)?,
                    version: r.get(4)?,
                    action: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
}

fn retry(
    db: &Connection,
    id: i64,
    point: &Point,
    replacement: Option<&str>,
) -> Result<(i64, Option<String>, &'static str)> {
    let (prompt_id, text, action) = if point.role == "user" {
        (id, replacement.unwrap_or(&point.body).to_owned(), "resend")
    } else {
        check(
            replacement.is_none_or(|text| text == point.body),
            "Save the edited reply as a branch first",
        )?;
        let (prior,text) = db.query_row("SELECT id,body FROM messages WHERE thread=? AND id<? AND role='user' ORDER BY id DESC LIMIT 1",
            params![point.thread,id],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?))).optional()?
            .ok_or_else(||crate::Error::Invalid("This reply has no preceding prompt".into()))?;
        (prior, text, "regenerate")
    };
    validate(&text)?;
    check(
        !crate::local_prompt(&text),
        "Review local commands in the composer before running them again",
    )?;
    Ok((prompt_id.saturating_sub(1), Some(text), action))
}

fn create(db: &Connection, id: i64, point: &Point, action: &str) -> Result<i64> {
    let origin = point.thread;
    let thread: i64 = db.query_row(
        "INSERT INTO threads(project,provider,title)
         SELECT project,provider,title FROM threads WHERE id=? RETURNING id",
        [origin],
        |r| r.get(0),
    )?;
    db.execute("INSERT INTO conversation_branches(thread,root,origin,message,version,action)
        VALUES(?1,coalesce((SELECT root FROM conversation_branches WHERE thread=?2),?2),?2,?3,?4,?5)",
        params![thread,origin,id,point.version,action])?;
    db.execute(
        "INSERT INTO thread_models SELECT ?,model FROM thread_models WHERE thread=?",
        params![thread, origin],
    )?;
    db.execute(
        "INSERT INTO thread_effort SELECT ?,level FROM thread_effort WHERE thread=?",
        params![thread, origin],
    )?;
    db.execute(
        "INSERT INTO thread_folders SELECT ?,path FROM thread_folders WHERE thread=?",
        params![thread, origin],
    )?;
    db.execute(
        "INSERT INTO thread_speed SELECT ?,tier FROM thread_speed WHERE thread=?",
        params![thread, origin],
    )?;
    Ok(thread)
}

fn copy_prefix(db: &Connection, origin: i64, thread: i64, cutoff: i64) -> Result<()> {
    db.execute(
        "INSERT INTO messages(thread,role,body,source)
         SELECT ?1,role,body,printf('fork:%d:%d',?1,id)
         FROM messages WHERE thread=?2 AND id<=?3 ORDER BY id",
        params![thread, origin, cutoff],
    )?;
    db.execute("INSERT INTO provider_transfers(message,sender,recipient)
         SELECT n.id,p.sender,p.recipient FROM messages m JOIN provider_transfers p ON p.message=m.id
         JOIN messages n ON n.source=printf('fork:%d:%d',?1,m.id)
         WHERE m.thread=?2 AND m.id<=?3",params![thread,origin,cutoff])?;
    db.execute(
        "INSERT INTO message_citations(message,quotes)
         SELECT n.id,c.quotes FROM messages m JOIN message_citations c ON c.message=m.id
         JOIN messages n ON n.source=printf('fork:%d:%d',?1,m.id)
         WHERE m.thread=?2 AND m.id<=?3",
        params![thread, origin, cutoff],
    )?;
    db.execute(
        "INSERT INTO attachments(message,source,name,mime,bytes,content)
         SELECT n.id,a.source,a.name,a.mime,a.bytes,a.content FROM messages m
         JOIN attachments a ON a.message=m.id
         JOIN messages n ON n.source=printf('fork:%d:%d',?1,m.id)
         WHERE m.thread=?2 AND m.id<=?3",
        params![thread, origin, cutoff],
    )?;
    Ok(())
}

impl Store {
    /// Snapshot committed messages without interrupting a live agent. A second
    /// source appends its transcript to the new branch in chronological order.
    /// # Errors
    /// Rejects empty conversations, mismatched scopes or duplicates.
    pub fn snapshot_branch(&self, origin: i64, other: Option<i64>) -> Result<BranchStart> {
        self.write(|db| {
            let last = |thread: i64| -> Result<i64> {
                db.query_row(
                    "SELECT max(id) FROM messages WHERE thread=?",
                    [thread],
                    |r| r.get::<_, Option<i64>>(0),
                )?
                .ok_or_else(|| crate::Error::Invalid("No saved messages to fork".into()))
            };
            let id = last(origin)?;
            let point = point(db, id, None, true)?;
            let thread = create(db, id, &point, "branch")?;
            copy_prefix(db, origin, thread, id)?;
            if let Some(second) = other {
                let a = Self::stored_thread(db, origin)?;
                let b = Self::stored_thread(db, second)?;
                check(
                    origin != second && a.project == b.project && a.folder == b.folder,
                    "Choose another conversation in the same folder",
                )?;
                let end = last(second)?;
                copy_prefix(db, second, thread, end)?;
                let title = format!("{} + {}", a.title, b.title)
                    .chars()
                    .take(96)
                    .collect::<String>();
                db.execute(
                    "UPDATE threads SET title=? WHERE id=?",
                    params![title, thread],
                )?;
                db.execute(
                    "INSERT INTO thread_merges(thread,source,through) VALUES(?,?,?)",
                    params![thread, second, end],
                )?;
            }
            Ok(BranchStart {
                thread,
                prompt: None,
                files: Vec::new(),
            })
        })
    }
}

/// The exact request and conversation revision shown when choosing Rewind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RewindPoint {
    pub thread: i64,
    pub prompt: i64,
    pub turn: String,
    pub revision: i64,
}

impl Store {
    /// Return the latest local request and a short preview for a rewind control.
    /// # Errors
    /// Returns database errors.
    pub fn rewind_preview(&self, thread: i64) -> Result<Option<(RewindPoint, String)>> {
        Self::rewind_in(&self.db()?, thread)
    }

    pub(crate) fn rewind_in(db: &Connection, thread: i64) -> Result<Option<(RewindPoint, String)>> {
        Ok(db
            .query_row(
                "SELECT r.prompt,r.turn,coalesce(v.version,0),substr(m.body,1,96)
             FROM reply_turns r JOIN messages m ON m.id=r.prompt AND m.thread=r.thread
             LEFT JOIN context_versions v ON v.thread=r.thread
             WHERE r.thread=?1 AND m.role='user'
               AND r.prompt=(SELECT max(id) FROM messages WHERE thread=?1 AND role='user')
               AND coalesce(r.reply,r.prompt)=(SELECT max(id) FROM messages WHERE thread=?1)",
                [thread],
                |r| {
                    Ok((
                        RewindPoint {
                            thread,
                            prompt: r.get(0)?,
                            turn: r.get(1)?,
                            revision: r.get(2)?,
                        },
                        r.get(3)?,
                    ))
                },
            )
            .optional()?)
    }

    /// Continue immediately before the latest local turn in a fresh provider session.
    /// # Errors
    /// Rejects a stale turn, a different thread, or a failed snapshot.
    pub fn rewind(&self, origin: i64, turn: &str) -> Result<crate::Thread> {
        self.write(|db| {
            let target = current_rewind(db, origin)?;
            check(
                target.turn == turn,
                "The conversation changed. Reopen the latest turn.",
            )?;
            rewind_from(db, &target, true)
        })
    }

    /// Fork only the conversation shown to the user, with separate permission to stop live work.
    /// # Errors
    /// Rejects intervening turns or edits, unauthorized stops and failed copies.
    pub fn rewind_checked(&self, expected: &RewindPoint, may_stop: bool) -> Result<crate::Thread> {
        self.write(|db| {
            let current = current_rewind(db, expected.thread)?;
            check(
                &current == expected,
                "The conversation changed. Review the latest turn.",
            )?;
            rewind_from(db, &current, may_stop)
        })
    }
}

fn current_rewind(db: &Connection, origin: i64) -> Result<RewindPoint> {
    Store::rewind_in(db, origin)?
        .map(|(target, _)| target)
        .ok_or_else(|| crate::Error::Invalid("No current local turn to rewind".into()))
}

fn rewind_from(db: &Connection, target: &RewindPoint, may_stop: bool) -> Result<crate::Thread> {
    let origin = target.thread;
    let id = target.prompt;
    let active = Store::inspect_in(db, origin)?;
    if active.status == "running" {
        check(
            may_stop && !active.stopping && active.turn.as_ref() == Some(&target.turn),
            "Turn unavailable or cancellation not permitted",
        )?;
        let stopped = db.execute(
            "UPDATE live_turns SET stopping=1,openair_stop=0 WHERE thread=? AND turn=? AND stopping=0",
            params![origin, target.turn],
        )?;
        check(stopped == 1, "The active turn changed")?;
    }
    let old = point(db, id, None, true)?;
    let thread = create(db, id, &old, "branch")?;
    copy_prefix(db, origin, thread, id.saturating_sub(1))?;
    db.execute(
        "UPDATE threads SET title='New thread' WHERE id=?1
         AND NOT EXISTS(SELECT 1 FROM messages WHERE thread=?1 AND role='user')",
        [thread],
    )?;
    Store::stored_thread(db, thread)
}

impl Store {
    /// Continue the visible transcript with another provider, leaving the original
    /// provider session, permissions and working history on its original thread.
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
            let last: i64 = db
                .query_row(
                    "SELECT max(id) FROM messages WHERE thread=?",
                    [origin],
                    |r| r.get::<_, Option<i64>>(0),
                )?
                .ok_or_else(|| crate::Error::Invalid("No messages to hand off".into()))?;
            let end = point(db, last, None, false)?;
            let id = create(db, last, &end, "branch")?;
            copy_prefix(db, origin, id, last)?;
            db.execute(
                "UPDATE threads SET provider=? WHERE id=?",
                params![provider, id],
            )?;
            db.execute("DELETE FROM thread_speed WHERE thread=?", [id])?;
            crate::model::write_model(db, id, model)?;
            if let Some(level) = effort {
                db.execute(
                    "INSERT INTO thread_effort(thread,level) VALUES(?,?)",
                    params![id, level],
                )?;
            }
            db.execute(
                "INSERT INTO provider_transfers(message,sender,recipient)
                SELECT max(id),?,? FROM messages WHERE thread=?
                ON CONFLICT(message) DO UPDATE SET recipient=excluded.recipient",
                params![expected, provider, id],
            )?;
            Ok(id)
        })
    }

    /// Provider changes immediately after the corresponding visible messages.
    /// # Errors
    /// Returns a storage error if the transcript cannot be read.
    pub fn transfers(
        &self,
        thread: i64,
        before: Option<i64>,
    ) -> Result<std::collections::BTreeMap<i64, (String, String)>> {
        let db = self.db()?;
        let mut query=db.prepare("SELECT m.id,p.sender,p.recipient FROM messages m
            JOIN provider_transfers p ON p.message=m.id WHERE m.thread=?1 AND (?2 IS NULL OR m.id<?2)
            ORDER BY m.id DESC LIMIT 128")?;
        let rows = query.query_map(params![thread, before], |r| {
            Ok((r.get(0)?, (r.get(1)?, r.get(2)?)))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
