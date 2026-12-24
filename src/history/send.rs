//! What T3 Code gets from here. A thread that went on in this workspace is
//! packed whole, with T3 Code's own new turns first, and becomes a new thread
//! there. Only then is the shorter copy put away. Every step can be done
//! again: the same words always make the same thread there.
use super::{archive, copies, follow, preferences, turns};
use crate::{Error, Result, Store};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};
use time::{Duration, OffsetDateTime};

/// Messages T3 Code takes in one thread.
const MOST: usize = 2_000;
/// The longest message it takes, in the units it counts.
const LONGEST: usize = 200_000;
/// Text sent for one thread. More would only slow both apps down.
const BYTES: usize = 16 * 1024 * 1024;
const TITLE: usize = 512;
const CUT: &str = "\n\nThe rest of this message is in BooCode.";
/// How long nothing was said in a thread before it goes, in seconds. Every
/// parcel leaves an older copy behind there, so a lively one waits.
const QUIET: i64 = 180;
/// Threads looked at in one go.
const LOOKED: u32 = 4096;

/// Where a thread goes there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A project it has.
    Known(String),
    /// A folder it has no project for yet.
    New { root: String, title: String },
}

/// One thread, ready to be sent.
#[derive(Clone, Debug)]
pub struct Parcel {
    pub thread: i64,
    /// What it will be called there.
    pub there: String,
    pub place: Place,
    /// T3 Code's own thread that this one goes on from.
    origin: Option<String>,
    mark: String,
    arguments: Value,
}

impl Parcel {
    /// What T3 Code's import is asked with.
    #[must_use]
    pub fn arguments(&self, project: &str) -> Value {
        let mut all = self.arguments.clone();
        if let Some(fields) = all.as_object_mut() {
            fields.insert("projectId".into(), project.into());
        }
        all
    }
}

struct Said {
    role: String,
    text: String,
    at: Option<i64>,
}

/// The threads that say more than their copy in T3 Code, the newest first, and
/// the seconds until each is quiet. A time that is missing or still to come
/// says nothing, so it holds nothing up.
/// Side threads, copies of other computers' threads and archived ones stay.
fn waiting(db: &Connection) -> Result<Vec<(i64, i64)>> {
    let mut read = db.prepare_cached(&format!(
        "SELECT t.id,(SELECT unixepoch()-max(w.at) FROM messages m
           JOIN message_times w ON w.message=m.id WHERE m.thread=t.id)
         FROM threads t LEFT JOIN thread_state s ON s.thread=t.id
         WHERE t.parent IS NULL AND t.status<>'running' AND s.archived IS NULL
          AND coalesce(t.source,'') NOT GLOB 'away:*'
          AND EXISTS(SELECT 1 FROM messages WHERE thread=t.id AND source IS NULL
           AND role IN ('user','assistant'))
          AND {} IS NOT (SELECT mark FROM t3_copies WHERE thread=t.id AND state='current')
         ORDER BY (SELECT max(id) FROM messages WHERE thread=t.id) DESC LIMIT {LOOKED}",
        copies::MARK
    ))?;
    let rows = read.query_map([], |r| {
        let since: Option<i64> = r.get(1)?;
        let left = since.filter(|s| (0..QUIET).contains(s));
        Ok((r.get(0)?, left.map_or(0, |s| QUIET.saturating_sub(s))))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The text of a message, with the names of its files, as they stay here.
fn worded(body: &str, files: Option<&str>) -> String {
    let mut text = body.to_owned();
    if let Some(files) = files {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str("Files in BooCode: ");
        text.push_str(files);
    }
    if text.len() <= LONGEST || text.encode_utf16().count() <= LONGEST {
        return text;
    }
    let mut room = LONGEST.saturating_sub(CUT.len());
    let mut short = String::new();
    for letter in text.chars() {
        let Some(left) = room.checked_sub(letter.len_utf16()) else {
            break;
        };
        room = left;
        short.push(letter);
    }
    short.push_str(CUT);
    short
}

/// What was said, in order. The oldest messages give way to one line when
/// there are more than T3 Code takes.
fn said(db: &Connection, thread: i64) -> Result<Vec<Said>> {
    const SENT: &str = "FROM messages m LEFT JOIN message_times w ON w.message=m.id
         WHERE m.thread=?1 AND m.role IN ('user','assistant') AND (trim(m.body)<>''
          OR EXISTS(SELECT 1 FROM attachments WHERE message=m.id))";
    let count: i64 = db.query_row(&format!("SELECT count(*) {SENT}"), [thread], |r| r.get(0))?;
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let most = if count > MOST {
        MOST.saturating_sub(1)
    } else {
        MOST
    };
    let mut read = db.prepare_cached(&format!(
        "SELECT m.role,m.body,w.at,(SELECT group_concat(name,', ') FROM attachments
          WHERE message=m.id) {SENT} ORDER BY m.id DESC LIMIT ?2"
    ))?;
    let mut rows = read.query(params![thread, i64::try_from(most).unwrap_or(i64::MAX)])?;
    let (mut all, mut bytes) = (Vec::new(), 0_usize);
    for _ in 0..most {
        let Some(row) = rows.next()? else { break };
        let files: Option<String> = row.get(3)?;
        let text = worded(&row.get::<_, String>(1)?, files.as_deref());
        bytes = bytes.saturating_add(text.len());
        if bytes > BYTES {
            break;
        }
        all.push(Said {
            role: row.get(0)?,
            text,
            at: row.get(2)?,
        });
    }
    let left = count.saturating_sub(all.len());
    if left > 0 {
        // A full list has to make room for the line about it.
        all.truncate(MOST.saturating_sub(1));
        let left = count.saturating_sub(all.len());
        all.push(Said {
            role: "assistant".into(),
            text: format!("{left} earlier messages of this thread are in BooCode."),
            at: all.last().and_then(|first| first.at),
        });
    }
    all.reverse();
    Ok(all)
}

/// The messages as T3 Code takes them. It sorts them by time, so no two may
/// share one and none may go back.
fn listed(all: &[Said]) -> Result<Vec<Value>> {
    let wrong = |_| Error::Invalid("A message has no valid time".into());
    let known = all.iter().find_map(|one| one.at);
    let start = known.unwrap_or_else(|| OffsetDateTime::now_utc().unix_timestamp());
    let mut last = OffsetDateTime::from_unix_timestamp(start).map_err(wrong)?;
    let mut told = Vec::with_capacity(all.len());
    for (number, one) in all.iter().enumerate() {
        let next = last.saturating_add(Duration::milliseconds(i64::from(number > 0)));
        let at = one
            .at
            .map(OffsetDateTime::from_unix_timestamp)
            .transpose()
            .map_err(wrong)?;
        last = at.map_or(next, |at| at.max(next));
        told.push(json!({"role": one.role, "text": one.text, "createdAt": stamp(last)}));
    }
    Ok(told)
}

/// Always as long, so the text sorts as the times do.
fn stamp(at: OffsetDateTime) -> String {
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        at.second(),
        at.millisecond()
    )
}

/// Whether a folder is a checkout Git knows of the project in `root`. T3 Code
/// takes no other folder for a thread of that project.
fn checkout(root: &Path, folder: &Path) -> bool {
    let place = || {
        let link = std::fs::read_to_string(folder.join(".git")).ok()?;
        let place = PathBuf::from(link.strip_prefix("gitdir:")?.trim());
        let own = root.join(".git/worktrees").canonicalize().ok()?;
        Some(place.canonicalize().ok()?.starts_with(own))
    };
    place().unwrap_or_default()
}

/// The project and the checkout. None when the folder is gone.
fn place(src: &Connection, db: &Connection, id: i64) -> Result<Option<(Place, Option<String>)>> {
    let (source, root, name, folder): (Option<String>, String, String, Option<String>) = db
        .query_row(
            "SELECT p.source,json_extract(p.roots,'$[0]'),p.name,f.path FROM threads t
             JOIN projects p ON p.id=t.project LEFT JOIN thread_folders f ON f.thread=t.id
             WHERE t.id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
    let folder = folder.filter(|f| *f != root && Path::new(f).is_dir());
    let (at, tree) = match folder {
        Some(folder) if checkout(Path::new(&root), Path::new(&folder)) => (root, Some(folder)),
        Some(folder) => (folder, None),
        None => (root, None),
    };
    let Ok(real) = Path::new(&at).canonicalize() else {
        return Ok(None);
    };
    let known: Option<String> = src
        .query_row(
            "SELECT project_id FROM projection_projects WHERE deleted_at IS NULL
              AND workspace_root IN (?1,?2) ORDER BY project_id IS NOT ?3,workspace_root<>?1 LIMIT 1",
            params![at, real.to_string_lossy(), source],
            |r| r.get(0),
        )
        .optional()?;
    let place = known.map_or_else(
        || {
            let leaf = Path::new(&at).file_name().map(|n| n.to_string_lossy());
            let title = match leaf {
                Some(leaf) if at_other(db, id, &at) => leaf.into_owned(),
                _ => name.trim().to_owned(),
            };
            Place::New { root: at, title }
        },
        Place::Known,
    );
    Ok(Some((place, tree)))
}

/// A folder of the thread's own is no place to name after its project.
fn at_other(db: &Connection, id: i64, at: &str) -> bool {
    let sql = "SELECT json_extract(p.roots,'$[0]')<>?2 FROM threads t
               JOIN projects p ON p.id=t.project WHERE t.id=?1";
    db.query_row(sql, params![id, at], |r| r.get(0))
        .unwrap_or_default()
}

/// Every thread there that may have turns of this one, and T3 Code's own
/// thread among them.
fn holders(src: &Connection, db: &Connection, id: i64) -> Result<(Vec<String>, Option<String>)> {
    let mut all: Vec<String> = db
        .prepare_cached("SELECT there FROM t3_copies WHERE thread=? AND state<>'archived'")?
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let source: Option<String> =
        db.query_row("SELECT source FROM threads WHERE id=?", [id], |r| r.get(0))?;
    let origin = match source {
        Some(key) if there(src, &key)?.is_some() => Some(key),
        _ => None,
    };
    if let Some(key) = origin.as_ref().filter(|key| !all.contains(key)) {
        all.push(key.clone());
    }
    Ok((all, origin))
}

/// Whether a thread there is put away. None when it is not there.
fn there(src: &Connection, key: &str) -> Result<Option<bool>> {
    Ok(src
        .prepare_cached(
            "SELECT archived_at IS NOT NULL FROM orchestration_v2_projection_threads
             WHERE thread_id=? AND deleted_at IS NULL",
        )?
        .query_row([key], |r| r.get(0))
        .optional()?)
}

/// A name T3 Code takes: with something in it, and not too long.
fn titled(title: &str) -> String {
    let title: String = title.trim().chars().take(TITLE / 2).collect();
    if title.is_empty() {
        "BooCode thread".into()
    } else {
        title
    }
}

type From<'a> = (&'a preferences::Config, &'a archive::Files, u128);

/// Pack a thread, or leave it for later while an agent works on it there.
fn pack(src: &Connection, db: &Connection, from: From<'_>, id: i64) -> Result<Option<Parcel>> {
    let (config, files, workspace) = from;
    let (holders, origin) = holders(src, db, id)?;
    for key in &holders {
        if copies::busy(src, key)? {
            return Ok(None);
        }
    }
    for key in &holders {
        copies::take(src, db, files, (key, id))?;
    }
    let Some((place, tree)) = place(src, db, id)? else {
        return Ok(None);
    };
    let messages = listed(&said(db, id)?)?;
    let (title, provider, model): (String, String, Option<String>) = db.query_row(
        "SELECT title,provider,model FROM threads t LEFT JOIN thread_models m ON m.thread=t.id
         WHERE t.id=?",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let title = titled(&title);
    let before: Option<String> = db
        .query_row(
            "SELECT there FROM t3_copies WHERE thread=? AND state='current'",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    let words = serde_json::to_vec(&(before, &messages))?;
    let handoff = blake3::hash(&words).to_hex().to_string();
    let environment = format!("boocode-{workspace:032x}");
    let thread = format!("boocode:{id}");
    let there = imported(&environment, &thread, &handoff);
    let mark = copies::mark(db, id)?;
    db.execute(
        "INSERT INTO t3_copies(there,thread,state,mark) VALUES(?1,?2,'sent',?3)
         ON CONFLICT(there) DO NOTHING",
        params![there, id, mark],
    )?;
    db.execute(
        "INSERT OR REPLACE INTO t3_titles VALUES(?,?)",
        [&there, &title],
    )?;
    let mut arguments = json!({
        "source": {"environmentId": environment, "threadId": thread, "handoffId": handoff},
        "title": title,
        "modelSelection": config.selection(&provider, model.as_deref()),
        "messages": messages,
    });
    if let (Some(tree), Some(fields)) = (tree, arguments.as_object_mut()) {
        fields.insert("worktreePath".into(), tree.into());
    }
    Ok(Some(Parcel {
        thread: id,
        there,
        place,
        origin,
        mark,
        arguments,
    }))
}

/// T3 Code's own name for what it makes of an import. Knowing it beforehand
/// keeps a thread that arrived just before this app was stopped from coming
/// back as a new one.
fn imported(environment: &str, thread: &str, handoff: &str) -> String {
    let digest = Sha256::digest(format!("{environment}\n{thread}\n{handoff}"));
    let hex = digest.iter().take(16).fold(String::new(), |mut hex, b| {
        for half in [b >> 4, b & 15] {
            hex.extend(char::from_digit(u32::from(half), 16));
        }
        hex
    });
    format!("thread:import:{hex}")
}

impl Store {
    /// Whether anything here is to be sent to T3 Code or put away there, and
    /// how long until the next thread is quiet enough to go. With `at_once`
    /// none has to be quiet.
    /// # Errors
    /// Returns storage errors.
    pub fn t3_waiting(&self, at_once: bool) -> Result<(bool, Option<std::time::Duration>)> {
        let db = self.db()?;
        let old = "SELECT EXISTS(SELECT 1 FROM t3_copies WHERE state='old')";
        let old: bool = db.query_row(old, [], |r| r.get(0))?;
        let all = waiting(&db)?;
        let ready = old || all.iter().any(|(_, left)| at_once || *left == 0);
        let left = all.iter().map(|(_, left)| *left).filter(|left| *left > 0);
        let next = left.min().filter(|_| !at_once);
        let next = next.and_then(|left| u64::try_from(left).ok());
        Ok((ready, next.map(std::time::Duration::from_secs)))
    }

    /// The next thread to send, except for `tried` and, unless it is
    /// `at_once`, those that are not quiet. Its new turns from T3 Code are
    /// brought here first, so it holds what both sides said.
    /// # Errors
    /// Reports a T3 Code database that cannot be read.
    pub fn t3_parcel(
        &self,
        home: &Path,
        tried: &BTreeSet<i64>,
        at_once: bool,
    ) -> Result<Option<Parcel>> {
        let path = follow::database(home);
        if !self.following()?.active || !path.is_file() {
            return Ok(None);
        }
        let mut source = follow::open(&path)?;
        let read = source.transaction()?;
        if !turns::known(&read)? {
            return Ok(None);
        }
        let config = preferences::Config::read(&path, self.configured()?)?;
        let files = archive::Files::open(&path, true)?;
        let from = (&config, &files, self.workspace_id()?);
        self.write(|db| {
            for (id, left) in waiting(db)? {
                if tried.contains(&id) || (left > 0 && !at_once) {
                    continue;
                }
                db.execute_batch("SAVEPOINT pack")?;
                let packed = pack(&read, db, from, id);
                if packed.is_err() {
                    db.execute_batch("ROLLBACK TO pack")?;
                }
                db.execute_batch("RELEASE pack")?;
                if let Ok(Some(parcel)) = packed {
                    return Ok(Some(parcel));
                }
            }
            Ok(None)
        })
    }

    /// T3 Code has the thread, under the name it gave. What it had of it
    /// before is old from now on.
    /// # Errors
    /// Returns storage errors.
    pub fn t3_landed(&self, parcel: &Parcel, there: &str) -> Result<()> {
        self.write(|db| {
            db.execute(
                "DELETE FROM t3_copies WHERE there=?1 AND ?1<>?2 AND state='sent'",
                [&parcel.there, there],
            )?;
            db.execute(
                "UPDATE t3_copies SET state='old' WHERE thread=?1 AND there<>?2
                  AND state IN ('current','sent')",
                params![parcel.thread, there],
            )?;
            if let Some(origin) = &parcel.origin {
                db.execute(
                    "INSERT OR IGNORE INTO t3_copies(there,thread,state) VALUES(?,?,'old')",
                    params![origin, parcel.thread],
                )?;
            }
            db.execute(
                "INSERT INTO t3_copies(there,thread,state,mark) VALUES(?1,?2,'current',?3)
                 ON CONFLICT(there) DO UPDATE SET state='current',mark=?3",
                params![there, parcel.thread, parcel.mark],
            )?;
            Ok(())
        })
    }

    /// The copies to put away in T3 Code: a fuller one is there, no agent
    /// works in them, and nothing was said in them that is not here.
    /// # Errors
    /// Reports a T3 Code database that cannot be read.
    pub fn t3_outdated(&self, home: &Path) -> Result<Vec<String>> {
        let path = follow::database(home);
        if !self.following()?.active || !path.is_file() {
            return Ok(Vec::new());
        }
        let mut source = follow::open(&path)?;
        let read = source.transaction()?;
        if !turns::known(&read)? {
            return Ok(Vec::new());
        }
        let files = archive::Files::open(&path, true)?;
        self.write(|db| {
            let old: Vec<(String, i64)> = db
                .prepare("SELECT there,thread FROM t3_copies WHERE state='old' LIMIT 256")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            let mut done = Vec::new();
            for (key, thread) in old {
                if there(&read, &key)? != Some(false) {
                    put_away(db, &key)?;
                } else if replaced(&read, db, &files, (&key, thread))? {
                    done.push(key);
                }
            }
            Ok(done)
        })
    }

    /// T3 Code put this copy away.
    /// # Errors
    /// Returns storage errors.
    pub fn t3_archived(&self, there: &str) -> Result<()> {
        self.write(|db| put_away(db, there))
    }
}

fn put_away(db: &Connection, key: &str) -> Result<()> {
    let sql = "UPDATE t3_copies SET state='archived' WHERE there=? AND state='old'";
    db.execute(sql, [key])?;
    Ok(())
}

/// Whether another copy there holds everything this one says.
fn replaced(
    src: &Connection,
    db: &Connection,
    files: &archive::Files,
    (key, thread): (&str, i64),
) -> Result<bool> {
    let next: Option<String> = db
        .query_row(
            "SELECT there FROM t3_copies WHERE thread=? AND state='current'",
            [thread],
            |r| r.get(0),
        )
        .optional()?;
    let Some(next) = next else { return Ok(false) };
    if there(src, &next)?.is_none() || copies::busy(src, key)? {
        return Ok(false);
    }
    match copies::standing(db, key)? {
        // Deleted here, so nothing more is taken from it.
        None => Ok(true),
        Some(at) if at.running => Ok(false),
        Some(_) => Ok(copies::take(src, db, files, (key, thread))? == 0),
    }
}

#[cfg(test)]
mod tests;
