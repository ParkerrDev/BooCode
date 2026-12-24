//! The notification list: what happened while you looked elsewhere. Any part
//! of the app posts with [`Store::notify`] and the bell shows it.
use crate::{Error, Result, Store};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::process::{Command, Stdio};

/// The most notices kept. The oldest go first.
pub const MAX_NOTICES: u32 = 200;
/// The most once-only marks kept.
const MAX_MARKS: u32 = 2_000;
const TITLE: usize = 160;
const BODY: usize = 600;

/// What a notice is about. It picks the icon in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A turn ended with a reply.
    Finished,
    /// A turn ended with an error.
    Failed,
    /// An agent waits for a decision.
    Approval,
    /// A new model is available.
    Model,
    /// An account has a usage reset to use.
    Reset,
    /// An account ran out of usage.
    Limit,
    /// A thread moved to another account.
    Switch,
    Update,
    /// A crash report was recorded.
    Crash,
    /// Something changed on GitHub.
    Github,
    /// A saved password turned up in a conversation, or an agent asks for one.
    Password,
    /// A model has read a saved password.
    Exposed,
    /// Anything else.
    Info,
}

const KINDS: [(Kind, &str); 13] = [
    (Kind::Finished, "finished"),
    (Kind::Failed, "failed"),
    (Kind::Approval, "approval"),
    (Kind::Model, "model"),
    (Kind::Reset, "reset"),
    (Kind::Limit, "limit"),
    (Kind::Switch, "switch"),
    (Kind::Update, "update"),
    (Kind::Crash, "crash"),
    (Kind::Github, "github"),
    (Kind::Password, "password"),
    (Kind::Exposed, "exposed"),
    (Kind::Info, "info"),
];

impl Kind {
    fn name(self) -> &'static str {
        KINDS
            .iter()
            .find(|(kind, _)| *kind == self)
            .map_or("info", |(_, name)| name)
    }

    /// A kind this version does not know reads as [`Kind::Info`].
    fn parse(raw: &str) -> Self {
        KINDS
            .iter()
            .find(|(_, name)| *name == raw)
            .map_or(Self::Info, |(kind, _)| *kind)
    }
}

/// Where a click on a notice goes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// Nowhere: the click only marks it read.
    #[default]
    Nowhere,
    Thread(i64),
    /// The usage and limits page.
    Usage,
    /// The model list.
    Models,
    Updates,
    /// The saved passwords.
    Passwords,
    /// What takes up the disk.
    Storage,
    /// A crash report by its number.
    Report(i64),
    /// An `https` page, opened in the browser.
    Link(String),
}

impl Place {
    fn write(&self) -> Result<String> {
        Ok(match self {
            Self::Nowhere => String::new(),
            Self::Thread(id) => format!("thread:{id}"),
            Self::Usage => "usage".into(),
            Self::Models => "models".into(),
            Self::Updates => "updates".into(),
            Self::Passwords => "passwords".into(),
            Self::Storage => "storage".into(),
            Self::Report(id) => format!("report:{id}"),
            Self::Link(url)
                if url.starts_with("https://")
                    && url.len() <= 2048
                    && !url.chars().any(|c| c.is_control() || c.is_whitespace()) =>
            {
                url.clone()
            }
            Self::Link(_) => return Err(Error::Invalid("A notice links to an https page".into())),
        })
    }

    fn parse(raw: &str) -> Self {
        let number = |prefix: &str| raw.strip_prefix(prefix).and_then(|n| n.parse().ok());
        match raw {
            "usage" => Self::Usage,
            "models" => Self::Models,
            "updates" => Self::Updates,
            "passwords" => Self::Passwords,
            "storage" => Self::Storage,
            _ if raw.starts_with("https://") => Self::Link(raw.into()),
            _ => number("thread:")
                .map(Self::Thread)
                .or_else(|| number("report:").map(Self::Report))
                .unwrap_or_default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Notice {
    pub id: i64,
    pub kind: Kind,
    pub title: String,
    pub body: String,
    pub target: Place,
    /// Unix seconds of the latest time it happened.
    pub created: i64,
    pub unread: bool,
}

/// One line of plain text, cut at a character boundary.
fn line(raw: &str, limit: usize) -> String {
    let words = raw
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .take(limit)
        .collect::<Vec<_>>()
        .join(" ");
    if words.chars().count() <= limit {
        return words;
    }
    let mut short: String = words.chars().take(limit.saturating_sub(1)).collect();
    short.push('…');
    short
}

/// A process that stopped on a signal, linked to its report.
pub(crate) fn crash(db: &Connection, report: i64, name: &str, signal: &str) -> Result<()> {
    let title = format!("{name} crashed");
    let body = format!("Signal {signal}.");
    post(db, Kind::Crash, (&title, &body), &Place::Report(report)).map(|_| ())
}

/// Post inside a transaction. An unread notice about the same thing moves to
/// the top with the new text instead of adding another row.
pub(crate) fn post(
    db: &Connection,
    kind: Kind,
    (title, body): (&str, &str),
    target: &Place,
) -> Result<i64> {
    let (title, body, target) = (line(title, TITLE), line(body, BODY), target.write()?);
    crate::check(!title.is_empty(), "A notice needs a title")?;
    db.execute(
        "DELETE FROM notices WHERE unread=1 AND kind=?1 AND title=?2 AND target=?3",
        params![kind.name(), title, target],
    )?;
    db.execute(
        "INSERT INTO notices(kind,title,body,target) VALUES(?,?,?,?)",
        params![kind.name(), title, body, target],
    )?;
    let id = db.last_insert_rowid();
    db.execute(
        "DELETE FROM notices WHERE id NOT IN (SELECT id FROM notices ORDER BY id DESC LIMIT ?)",
        [MAX_NOTICES],
    )?;
    Ok(id)
}

/// True the first time a mark is set.
pub(crate) fn first(db: &Connection, mark: &str) -> Result<bool> {
    let new = db.execute("INSERT OR IGNORE INTO notice_marks(mark) VALUES(?)", [mark])? == 1;
    if new {
        db.execute(
            "DELETE FROM notice_marks WHERE mark NOT LIKE 'seeded:%' AND mark NOT IN
             (SELECT mark FROM notice_marks ORDER BY at DESC,rowid DESC LIMIT ?)",
            [MAX_MARKS],
        )?;
    }
    Ok(new)
}

impl Store {
    /// Post to the notification list. Text is kept to one line each.
    /// Returns the notice's id.
    /// # Errors
    /// Rejects an empty title, a link that is not `https`, and storage errors.
    pub fn notify(&self, kind: Kind, title: &str, body: &str, target: &Place) -> Result<i64> {
        self.write(|db| post(db, kind, (title, body), target))
    }

    /// Post unless this key was posted before, even if that notice was read
    /// or cleared since. Returns the notice's id when it is new.
    /// # Errors
    /// The same as [`Self::notify`]. A failed post does not use up the key.
    pub fn notify_once(
        &self,
        key: &str,
        kind: Kind,
        (title, body): (&str, &str),
        target: &Place,
    ) -> Result<Option<i64>> {
        if self.marked(key)? {
            return Ok(None);
        }
        self.write(|db| {
            if first(db, key)? {
                post(db, kind, (title, body), target).map(Some)
            } else {
                Ok(None)
            }
        })
    }

    /// A read first, so repeated checks take no writer slot.
    fn marked(&self, key: &str) -> Result<bool> {
        Ok(self.db()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM notice_marks WHERE mark=?)",
            [key],
            |r| r.get(0),
        )?)
    }

    /// Every kept notice, newest first.
    /// # Errors
    /// Reports storage errors.
    pub fn notices(&self) -> Result<Vec<Notice>> {
        let db = self.db()?;
        let mut query = db.prepare(
            "SELECT id,kind,title,body,target,created,unread FROM notices ORDER BY id DESC LIMIT ?",
        )?;
        let rows = query.query_map([MAX_NOTICES], |r| {
            Ok(Notice {
                id: r.get(0)?,
                kind: Kind::parse(&r.get::<_, String>(1)?),
                title: r.get(2)?,
                body: r.get(3)?,
                target: Place::parse(&r.get::<_, String>(4)?),
                created: r.get(5)?,
                unread: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Mark one notice read, or every notice up to the newest one shown.
    /// # Errors
    /// Reports storage errors.
    pub fn read_notices(&self, one: Option<i64>, newest: i64) -> Result<()> {
        self.change(
            "UPDATE notices SET unread=0 WHERE unread=1 AND (id=?1 OR (?1 IS NULL AND id<=?2))",
            params![one, newest],
        )?;
        Ok(())
    }

    /// Remove one notice, or every notice up to the newest one shown.
    /// # Errors
    /// Reports storage errors.
    pub fn clear_notices(&self, one: Option<i64>, newest: i64) -> Result<()> {
        self.change(
            "DELETE FROM notices WHERE id=?1 OR (?1 IS NULL AND id<=?2)",
            params![one, newest],
        )?;
        Ok(())
    }

    /// Mark a thread's notices read once it is on screen.
    /// # Errors
    /// Reports storage errors.
    pub fn read_thread_notices(&self, thread: i64) -> Result<()> {
        let target = Place::Thread(thread).write()?;
        let open: Option<i64> = self
            .db()?
            .query_row(
                "SELECT id FROM notices WHERE unread=1 AND target=? LIMIT 1",
                [&target],
                |r| r.get(0),
            )
            .optional()?;
        if open.is_some() {
            self.change("UPDATE notices SET unread=0 WHERE target=?", [target])?;
        }
        Ok(())
    }
}

/// Show a desktop notification the way the app's other ones are shown. The
/// notification server decides about sound and do not disturb.
/// # Errors
/// Fails when no notification command is installed.
pub fn desktop(title: &str, body: &str) -> Result<()> {
    let (title, body) = (line(title, TITLE), line(body, BODY));
    let quiet = |command: &mut Command| {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    let shown =
        quiet(Command::new("omarchy-notification-send").args([
            "--app-name",
            "BooCode",
            &title,
            &body,
        ])) || quiet(Command::new("notify-send").args(["-a", "BooCode", "--", &title, &body]));
    crate::check(shown, "No desktop notification command is available")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Result<(tempfile::TempDir, Store)> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        Ok((dir, store))
    }

    #[test]
    fn a_repeated_event_keeps_one_unread_row() -> Result<()> {
        let (_dir, store) = store()?;
        let place = Place::Thread(4);
        store.notify(Kind::Finished, "Fix the build", "First reply", &place)?;
        store.notify(Kind::Info, "Other", "", &Place::Nowhere)?;
        let id = store.notify(Kind::Finished, "Fix the build", "Second\n reply", &place)?;
        let list = store.notices()?;
        assert_eq!(list.len(), 2);
        assert_eq!(list.first().map(|n| n.id), Some(id));
        assert_eq!(list.first().map(|n| n.body.as_str()), Some("Second reply"));
        store.read_notices(Some(id), 0)?;
        store.notify(Kind::Finished, "Fix the build", "Third", &place)?;
        assert_eq!(store.notices()?.len(), 3, "a read notice stays as history");
        Ok(())
    }

    #[test]
    fn reading_and_clearing_leave_what_arrived_since() -> Result<()> {
        let (_dir, store) = store()?;
        let shown = store.notify(Kind::Limit, "Main", "", &Place::Usage)?;
        store.notify(Kind::Failed, "Later", "", &Place::Thread(9))?;
        store.read_notices(None, shown)?;
        let unread: Vec<_> = store
            .notices()?
            .into_iter()
            .filter(|n| n.unread)
            .map(|n| n.title)
            .collect();
        assert_eq!(unread, ["Later"]);
        store.clear_notices(None, shown)?;
        assert_eq!(store.notices()?.len(), 1);
        store.read_thread_notices(9)?;
        assert!(store.notices()?.iter().all(|n| !n.unread));
        Ok(())
    }

    #[test]
    fn a_key_notifies_once_even_after_a_clear() -> Result<()> {
        let (_dir, store) = store()?;
        let post = || store.notify_once("update:v2", Kind::Update, ("New", ""), &Place::Updates);
        assert!(post()?.is_some());
        store.clear_notices(None, i64::MAX)?;
        assert!(post()?.is_none());
        assert_eq!(store.notices()?.len(), 0);
        let bad = Place::Link("file:///etc/passwd".into());
        assert!(
            store
                .notify_once("bad", Kind::Info, ("Bad", ""), &bad)
                .is_err()
        );
        assert!(!store.marked("bad")?);
        Ok(())
    }

    #[test]
    fn the_list_is_bounded_and_places_survive() -> Result<()> {
        let (_dir, store) = store()?;
        for n in 0..MAX_NOTICES.saturating_add(5) {
            store.notify(Kind::Info, &format!("Note {n}"), "", &Place::Nowhere)?;
        }
        assert_eq!(
            store.notices()?.len(),
            usize::try_from(MAX_NOTICES).unwrap_or_default()
        );
        for place in [
            Place::Nowhere,
            Place::Thread(3),
            Place::Usage,
            Place::Models,
            Place::Updates,
            Place::Report(7),
            Place::Link("https://github.com/a/b/pull/1".into()),
        ] {
            store.notify(Kind::Github, "Place", &"x".repeat(2000), &place)?;
            let list = store.notices()?;
            let top = list.first().map(|n| (&n.target, n.kind, n.body.len()));
            assert_eq!(top.map(|t| t.0), Some(&place));
            assert!(top.is_some_and(|t| t.1 == Kind::Github && t.2 <= BODY + 2));
        }
        Ok(())
    }
}
