//! What was typed into a prompt, at every turn it took. A text that only
//! grows is one version. As soon as something in it is deleted or replaced,
//! undone or cleared, the version before that is kept, so no branch of the
//! writing is lost. All of it stays for two weeks, whatever became of the
//! prompt, its thread or the app.
#[cfg(test)]
mod tests;

use crate::{Result, Store};
use rusqlite::{Connection, params};
use serde::Serialize;

const DAYS: i64 = 14;
/// Versions kept at most, the newest ones.
const MOST: i64 = 4_000;
/// The longest text that is kept.
const LONGEST: usize = 256 * 1024;
/// A text that grows gets a new version after this long.
const PAUSE: i64 = 45;

/// What became of a version.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum End {
    #[default]
    Typed,
    Sent,
    /// The prompt was emptied in one step.
    Cleared,
    Stashed,
}

impl End {
    fn word(self) -> &'static str {
        match self {
            Self::Typed => "",
            Self::Sent => "sent",
            Self::Cleared => "cleared",
            Self::Stashed => "stashed",
        }
    }

    fn of(word: &str) -> Self {
        match word {
            "sent" => Self::Sent,
            "cleared" => Self::Cleared,
            "stashed" => Self::Stashed,
            _ => Self::Typed,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Version {
    pub id: i64,
    pub project: i64,
    pub thread: Option<i64>,
    pub body: String,
    pub end: End,
    pub at: i64,
}

/// How one text became another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Same,
    /// Everything that was there is still there, in order.
    Grew,
    /// Nothing is there that was not there before.
    Shrank,
    Changed,
}

fn step(old: &str, new: &str) -> Step {
    if old == new {
        return Step::Same;
    }
    let head = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let most = old.len().min(new.len()).saturating_sub(head);
    let tail = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(most)
        .take_while(|(a, b)| a == b)
        .count();
    let kept = head.saturating_add(tail);
    if kept >= old.len() {
        Step::Grew
    } else if kept >= new.len() {
        Step::Shrank
    } else {
        Step::Changed
    }
}

/// The writing in one prompt, followed change by change. It says when a
/// version has to be written down.
#[derive(Clone, Debug, Default)]
pub struct Journal {
    /// The version being written, once it is stored.
    row: Option<i64>,
    now: String,
    stored: String,
    /// The text only lost something since the last kept version, so every
    /// part of it is still in that one.
    shrinking: bool,
    born: i64,
}

/// What to write: over the version it names, or as a new one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    pub over: Option<i64>,
    pub body: String,
    pub end: End,
}

impl Journal {
    /// Starts from a text that is already kept or came from somewhere else.
    #[must_use]
    pub fn from(text: &str) -> Self {
        Self {
            now: text.into(),
            stored: text.into(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.now
    }

    /// The version to write before this change replaces it.
    pub fn change(&mut self, text: &str, at: i64) -> Option<Save> {
        let step = step(&self.now, text);
        if step == Step::Same {
            return None;
        }
        let losing = matches!(step, Step::Shrank | Step::Changed);
        let peak = losing && !self.shrinking && !self.now.trim().is_empty();
        let emptied = text.trim().is_empty();
        let save = (peak && (emptied || self.now != self.stored)).then(|| Save {
            over: self.row,
            body: self.now.clone(),
            end: if emptied { End::Cleared } else { End::Typed },
        });
        if peak || (step == Step::Grew && at.saturating_sub(self.born) > PAUSE) {
            // What is on record stays as it is from here on.
            self.row = None;
            self.born = at;
        }
        self.shrinking = step == Step::Shrank;
        if self.shrinking {
            // A part of a kept text is no version of its own.
            text.clone_into(&mut self.stored);
        }
        text.clone_into(&mut self.now);
        save
    }

    /// The version to write after a pause, when there is one.
    #[must_use]
    pub fn pause(&self) -> Option<Save> {
        (self.now != self.stored && !self.now.trim().is_empty()).then(|| Save {
            over: self.row,
            body: self.now.clone(),
            end: End::Typed,
        })
    }

    /// The prompt left the box: it was sent, stashed or put aside.
    pub fn finish(&mut self, end: End) -> Option<Save> {
        let body = std::mem::take(&mut self.now);
        let over = self.row;
        *self = Self::default();
        (!body.trim().is_empty()).then_some(Save { over, body, end })
    }

    /// A version was written.
    pub fn saved(&mut self, row: i64, body: &str) {
        if self.now == body {
            self.row = Some(row);
            body.clone_into(&mut self.stored);
        }
    }
}

fn write(db: &Connection, (project, thread): (i64, Option<i64>), save: &Save) -> Result<i64> {
    let body = save
        .body
        .get(..save.body.floor_char_boundary(LONGEST))
        .unwrap_or_default();
    if let Some(row) = save.over
        && db.execute(
            "UPDATE typed SET body=?,end=?,thread=coalesce(?,thread),at=unixepoch() WHERE id=?",
            params![body, save.end.word(), thread, row],
        )? == 1
    {
        return Ok(row);
    }
    // The same words twice in a row are one version.
    let twin: Option<i64> = db.query_row(
        "SELECT (SELECT id FROM (SELECT id,body FROM typed WHERE thread IS ?1 AND project=?2
          ORDER BY id DESC LIMIT 1) WHERE body=?3)",
        params![thread, project, body],
        |r| r.get(0),
    )?;
    if let Some(row) = twin {
        db.execute(
            "UPDATE typed SET end=CASE WHEN ?='' THEN end ELSE ?1 END,at=unixepoch() WHERE id=?",
            params![save.end.word(), row],
        )?;
        return Ok(row);
    }
    db.execute(
        "INSERT INTO typed(project,thread,body,end) VALUES(?,?,?,?)",
        params![project, thread, body, save.end.word()],
    )?;
    let row = db.last_insert_rowid();
    db.execute(
        "DELETE FROM typed WHERE at<unixepoch()-?1*86400 OR id<=(SELECT id FROM typed
          ORDER BY id DESC LIMIT 1 OFFSET ?2)",
        [DAYS, MOST],
    )?;
    Ok(row)
}

impl Store {
    /// Keep one version. Returns its number.
    /// # Errors
    /// Returns storage errors.
    pub fn keep_typed(&self, project: i64, thread: Option<i64>, save: &Save) -> Result<i64> {
        self.write(|db| write(db, (project, thread), save))
    }

    /// Versions with these words in them, newest first: of one thread, or of
    /// everything that was typed.
    /// # Errors
    /// Returns storage errors.
    pub fn typed(&self, thread: Option<i64>, words: &str) -> Result<Vec<Version>> {
        let like = format!(
            "%{}%",
            words
                .trim()
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        Ok(self
            .db()?
            .prepare(
                "SELECT id,project,thread,body,end,at FROM typed
                 WHERE (?1 IS NULL OR thread=?1) AND body LIKE ?2 ESCAPE '\\'
                 ORDER BY at DESC,id DESC LIMIT 400",
            )?
            .query_map(params![thread, like], |r| {
                Ok(Version {
                    id: r.get(0)?,
                    project: r.get(1)?,
                    thread: r.get(2)?,
                    body: r.get(3)?,
                    end: End::of(&r.get::<_, String>(4)?),
                    at: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Forget all of it, or one version.
    /// # Errors
    /// Returns storage errors.
    pub fn forget_typed(&self, one: Option<i64>) -> Result<()> {
        self.change("DELETE FROM typed WHERE ?1 IS NULL OR id=?1", [one])
            .map(drop)
    }
}
