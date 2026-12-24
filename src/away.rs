//! Threads that live on another computer. Opening one keeps a copy here, so
//! it reads like any other. The copy follows the other computer and never
//! runs here, because the files are there.
use crate::{Error, Project, Result, Store, check};
use rusqlite::{Connection, OptionalExtension, params};
use std::{collections::BTreeMap, fs, os::unix::fs::DirBuilderExt};

const MARK: &str = "away:";
/// How a copy names the files of a message, after its text.
pub const FILES: &str = "\n\n_Attached: ";
/// Messages one copy holds.
pub const MOST: usize = 2_000;

/// Where a thread really is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Origin {
    /// The other computer's workspace, as pairings name it.
    pub device: String,
    /// The thread's number there.
    pub thread: i64,
}

/// What is known about a thread before it is opened.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Guest {
    pub title: String,
    pub project: String,
    pub provider: String,
    /// It belongs to no project.
    pub loose: bool,
}

/// What a thread is called and runs on there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub title: String,
    pub provider: String,
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// One message of the other computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub id: i64,
    pub role: String,
    pub body: String,
}

/// The copies on this computer and the projects they show.
#[derive(Clone, Debug, Default)]
pub struct Copies {
    pub threads: BTreeMap<i64, Origin>,
    pub projects: Vec<Project>,
    /// Those that stand for no project.
    pub loose: std::collections::BTreeSet<i64>,
}

impl Origin {
    fn source(&self) -> String {
        format!("{MARK}{}:{}", self.device, self.thread)
    }

    fn read(source: &str) -> Option<Self> {
        let (device, thread) = source.strip_prefix(MARK)?.split_once(':')?;
        Some(Self {
            device: device.to_owned(),
            thread: thread.parse().ok()?,
        })
    }
}

fn origin(db: &Connection, thread: i64) -> Result<Option<Origin>> {
    let source: Option<Option<String>> = db
        .prepare_cached("SELECT source FROM threads WHERE id=?")?
        .query_row([thread], |r| r.get(0))
        .optional()?;
    Ok(source.flatten().as_deref().and_then(Origin::read))
}

/// A copy is only read here.
pub(crate) fn stays_there(db: &Connection, thread: i64) -> Result<()> {
    check(
        origin(db, thread)?.is_none(),
        "This thread is on another computer and only changes there.",
    )
}

impl Store {
    /// Where a thread is, when it is on another computer.
    /// # Errors
    /// Returns storage errors.
    pub fn origin(&self, thread: i64) -> Result<Option<Origin>> {
        origin(&self.db()?, thread)
    }

    /// Whether a message belongs to a copy.
    /// # Errors
    /// Returns storage errors.
    pub fn is_copied(&self, message: i64) -> Result<bool> {
        let db = self.db()?;
        let thread: Option<i64> = db
            .prepare_cached("SELECT thread FROM messages WHERE id=?")?
            .query_row([message], |r| r.get(0))
            .optional()?;
        Ok(match thread {
            Some(id) => origin(&db, id)?.is_some(),
            None => false,
        })
    }

    /// # Errors
    /// Returns storage errors.
    pub fn copies(&self) -> Result<Copies> {
        let db = self.db()?;
        let mut copies = Copies::default();
        let mut read =
            db.prepare("SELECT id,source FROM threads WHERE source GLOB 'away:*' LIMIT 4096")?;
        let rows = read.query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (id, source) = row?;
            copies
                .threads
                .extend(Origin::read(&source).map(|at| (id, at)));
        }
        let mut read = db.prepare(
            "SELECT id,name,roots,source GLOB 'away:*:chats' FROM projects
             WHERE source GLOB 'away:*' LIMIT 2048",
        )?;
        let mut rows = read.query([])?;
        while let Some(row) = rows.next()? {
            let id = row.get(0)?;
            if row.get(3)? {
                copies.loose.insert(id);
            }
            copies.projects.push(Project {
                id,
                name: row.get(1)?,
                roots: serde_json::from_str(&row.get::<_, String>(2)?)?,
            });
        }
        Ok(copies)
    }

    /// An empty private folder, so nothing here is taken for the other
    /// computer's files.
    fn nowhere(&self) -> Result<String> {
        let folder = self.directory().join("away");
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&folder)?;
        let path = folder.to_str().map(str::to_owned);
        let path = path.ok_or_else(|| Error::Invalid("Folder name needs UTF-8".into()))?;
        Ok(serde_json::to_string(&[path])?)
    }

    /// The copy of a thread, made on first use and named as it is there.
    /// # Errors
    /// Rejects a computer that is not named by its workspace, and returns
    /// storage errors.
    pub fn open_copy(&self, at: &Origin, guest: &Guest) -> Result<i64> {
        check(
            at.device.len() == 32 && at.device.bytes().all(|b| b.is_ascii_hexdigit()),
            "Unknown computer",
        )?;
        let roots = self.nowhere()?;
        let place = if guest.loose {
            format!("{MARK}{}:chats", at.device)
        } else {
            format!("{MARK}{}:in {}", at.device, guest.project)
        };
        self.write(|db| {
            let project: i64 = db.query_row(
                "INSERT INTO projects(name,roots,source) VALUES(?1,?2,?3)
                 ON CONFLICT(source) DO UPDATE SET name=?1 RETURNING id",
                params![guest.project, roots, place],
                |r| r.get(0),
            )?;
            Ok(db.query_row(
                "INSERT INTO threads(project,title,provider,source) VALUES(?1,?2,?3,?4)
                 ON CONFLICT(source) DO UPDATE SET project=?1,title=?2,provider=?3 RETURNING id",
                params![project, guest.title, guest.provider, at.source()],
                |r| r.get(0),
            )?)
        })
    }

    /// Bring the copy in step with `lines`, which are in order and end at the
    /// newest message there. `whole` says they also start at the first one.
    /// Returns how many messages changed.
    /// # Errors
    /// Rejects a thread of this computer, and returns storage errors.
    pub fn update_copy(&self, thread: i64, lines: &[Line], whole: bool) -> Result<usize> {
        self.write(|db| {
            let at = origin(db, thread)?;
            let at = at.ok_or_else(|| Error::Invalid("This thread is not a copy".into()))?;
            let prefix = format!("{}:", at.source());
            let known = known(db, thread, &prefix)?;
            let start = lines.first().map_or(i64::MAX, |l| l.id);
            let mut changed = 0_usize;
            for (remote, (id, _)) in &known {
                let gone = (whole || *remote >= start) && !lines.iter().any(|l| l.id == *remote);
                if gone {
                    db.execute("DELETE FROM messages WHERE id=?", [id])?;
                    changed = changed.saturating_add(1);
                }
            }
            let last = known.keys().next_back().copied().unwrap_or(i64::MIN);
            for line in lines.iter().skip(lines.len().saturating_sub(MOST)) {
                changed = changed.saturating_add(match known.get(&line.id) {
                    Some((_, body)) if *body == line.body => 0,
                    Some((id, _)) => db.execute(
                        "UPDATE messages SET body=?,role=? WHERE id=?",
                        params![line.body, role(&line.role), id],
                    )?,
                    // An older one than what is here has no place in the order.
                    None if line.id < last => 0,
                    None => db.execute(
                        "INSERT INTO messages(thread,role,body,source) VALUES(?,?,?,?)",
                        params![
                            thread,
                            role(&line.role),
                            line.body,
                            format!("{prefix}{}", line.id)
                        ],
                    )?,
                });
            }
            Ok(changed)
        })
    }

    /// The newest message the copy has, by its number on the other computer.
    /// # Errors
    /// Returns storage errors.
    pub fn copied_to(&self, thread: i64) -> Result<Option<i64>> {
        let db = self.db()?;
        let Some(at) = origin(&db, thread)? else {
            return Ok(None);
        };
        let known = known(&db, thread, &format!("{}:", at.source()))?;
        Ok(known.keys().next_back().copied())
    }

    /// Whether the copy has what was sent, as a message after `after`.
    /// # Errors
    /// Returns storage errors.
    pub fn arrived(&self, thread: i64, after: i64, prompt: &str) -> Result<bool> {
        let db = self.db()?;
        let Some(at) = origin(&db, thread)? else {
            return Ok(false);
        };
        let prefix = format!("{}:", at.source());
        let mut read = db.prepare(
            "SELECT source,body FROM messages WHERE thread=? AND role='user' ORDER BY id DESC LIMIT 64",
        )?;
        let mut rows = read.query([thread])?;
        while let Some(row) = rows.next()? {
            let source: Option<String> = row.get(0)?;
            let remote = source.as_deref().and_then(|s| s.strip_prefix(&prefix));
            let newer = remote
                .and_then(|r| r.parse::<i64>().ok())
                .is_some_and(|r| r > after);
            let body: String = row.get(1)?;
            let same = |rest: &str| rest.is_empty() || rest.starts_with(FILES);
            if newer && body.strip_prefix(prompt).is_some_and(same) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Take a copy off this computer. The thread stays where it is.
    /// # Errors
    /// Rejects a thread of this computer, and returns storage errors.
    pub fn remove_copy(&self, thread: i64) -> Result<()> {
        self.write(|db| {
            check(origin(db, thread)?.is_some(), "This thread is not a copy")?;
            crate::threads::remove_thread(db, thread)?;
            remove_empty(db)
        })
    }

    /// Take every copy from one computer off this one. Returns how many.
    /// # Errors
    /// Returns storage errors.
    pub fn remove_copies(&self, device: &str) -> Result<usize> {
        self.write(|db| {
            let mut read =
                db.prepare("SELECT id,source FROM threads WHERE source GLOB 'away:*'")?;
            let all = read
                .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let theirs = |source: &str| Origin::read(source).is_some_and(|at| at.device == device);
            let mut gone = 0_usize;
            for (id, _) in all.iter().filter(|(_, source)| theirs(source)) {
                crate::threads::remove_thread(db, *id)?;
                gone = gone.saturating_add(1);
            }
            remove_empty(db)?;
            Ok(gone)
        })
    }

    /// Follow the other computer's name for a thread and what it runs on.
    /// Returns whether anything is different now.
    /// # Errors
    /// Rejects a thread of this computer, and returns storage errors.
    pub fn dress_copy(&self, thread: i64, look: &Look) -> Result<bool> {
        self.write(|db| {
            check(origin(db, thread)?.is_some(), "This thread is not a copy")?;
            let same: bool = db.query_row(
                "SELECT t.title=?2 AND t.provider=?3 AND m.model IS ?4 AND e.level IS ?5
                 FROM threads t LEFT JOIN thread_models m ON m.thread=t.id
                 LEFT JOIN thread_effort e ON e.thread=t.id WHERE t.id=?1",
                params![thread, look.title, look.provider, look.model, look.effort],
                |r| r.get(0),
            )?;
            if same {
                return Ok(false);
            }
            db.execute(
                "UPDATE threads SET title=?2,provider=?3 WHERE id=?1",
                params![thread, look.title, look.provider],
            )?;
            crate::model::write_model(db, thread, look.model.as_deref())?;
            if let Some(level) = &look.effort {
                db.execute(
                    "INSERT INTO thread_effort(thread,level) VALUES(?,?)",
                    params![thread, level],
                )?;
            }
            Ok(true)
        })
    }
}

/// A copied project only stands for the copies in it.
fn remove_empty(db: &Connection) -> Result<()> {
    let empty = db
        .prepare(
            "SELECT id FROM projects p WHERE source GLOB 'away:*'
             AND NOT EXISTS(SELECT 1 FROM threads WHERE project=p.id)",
        )?
        .query_map([], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for project in empty {
        crate::threads::drop_project(db, project)?;
    }
    Ok(())
}

fn role(name: &str) -> &str {
    match name {
        "user" | "assistant" => name,
        _ => "error",
    }
}

type Known = BTreeMap<i64, (i64, String)>;

fn known(db: &Connection, thread: i64, prefix: &str) -> Result<Known> {
    let mut read = db.prepare_cached("SELECT id,source,body FROM messages WHERE thread=?")?;
    let mut rows = read.query([thread])?;
    let mut known = Known::new();
    while let Some(row) = rows.next()? {
        let source: Option<String> = row.get(1)?;
        let remote = source.as_deref().and_then(|s| s.strip_prefix(prefix));
        if let Some(remote) = remote.and_then(|r| r.parse().ok()) {
            known.insert(remote, (row.get(0)?, row.get(2)?));
        }
    }
    Ok(known)
}

#[cfg(test)]
mod tests;
