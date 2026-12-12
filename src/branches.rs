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

fn point(db: &Connection, id: i64, expected: Option<i64>) -> Result<Point> {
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
        status != "running",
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
    let old = point(db, id, expected)?;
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
            let point = point(db, id, expected)?;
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
            Ok(BranchStart { thread, prompt })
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
        !matches!(text.split_whitespace().next(), Some("/brain" | "/github")),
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
        "INSERT INTO thread_folders SELECT ?,path FROM thread_folders WHERE thread=?",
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
