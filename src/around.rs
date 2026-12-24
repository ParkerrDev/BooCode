//! What every agent knows about the others: who works now and on what, how
//! hard the computer works, and what they say to each other. Agents talk in
//! rooms of their own, one for each project and one for everyone. The person
//! can read and write there, and nothing of it lands in a thread.
#[cfg(test)]
mod tests;

use crate::{
    Error, Result, Store, check,
    commands::Command,
    machine::{Strain, strain},
    switches::Switch,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::{fmt::Write as _, time::Duration};

/// The longest message.
const BODY: usize = 2_000;
/// Messages a room keeps.
const KEPT: i64 = 5_000;
/// Messages an agent hears at once. The rest it can ask for.
const HEARD: usize = 8;
/// How far back a new agent hears what was said before it came.
const RECENT: i64 = 3_600;
/// The longest time an agent can ask the others to be quiet.
const QUIET: i64 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Room {
    Everyone,
    Project(i64),
}

impl Room {
    fn project(self) -> Option<i64> {
        match self {
            Self::Everyone => None,
            Self::Project(id) => Some(id),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Said {
    pub id: i64,
    /// Nothing means it was said to everyone.
    pub project: Option<i64>,
    /// Nothing means the person said it, or its thread is gone.
    pub thread: Option<i64>,
    pub who: String,
    pub body: String,
    pub at: i64,
}

/// An agent at work.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Peer {
    pub thread: i64,
    pub project: i64,
    pub project_name: String,
    pub title: String,
    pub provider: String,
    pub seconds: i64,
    /// The task it is on, or what it was last asked.
    pub doing: String,
    /// Files it changed in this turn, newest first.
    pub files: Vec<String>,
    pub commands: Vec<Command>,
    /// It measures until then and asked for quiet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quiet: Option<(i64, String)>,
}

const COLUMNS: &str = "c.id,c.project,c.thread,coalesce(t.title,c.who),c.body,c.at";

fn said(r: &rusqlite::Row<'_>) -> rusqlite::Result<Said> {
    Ok(Said {
        id: r.get(0)?,
        project: r.get(1)?,
        thread: r.get(2)?,
        who: r.get(3)?,
        body: r.get(4)?,
        at: r.get(5)?,
    })
}

/// One line without control characters.
fn line(text: &str, most: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = flat.chars().take(most).collect();
    if out.len() < flat.len() {
        out.push('…');
    }
    out
}

fn files(db: &Connection, thread: i64, turn: &str) -> Result<Vec<String>> {
    let mut found: Vec<String> = Vec::new();
    let mut all = db.prepare_cached(
        "SELECT d.detail FROM activity a JOIN tool_details d ON d.activity=a.id
         WHERE a.thread=? AND a.source GLOB ? AND a.kind='tool_call' AND d.detail!=''
         AND (lower(a.title) LIKE '%edit%' OR lower(a.title) LIKE '%write%'
          OR lower(a.title) LIKE '%patch%') ORDER BY a.id DESC LIMIT 60",
    )?;
    for name in all.query_map(params![thread, format!("local:{turn}:*")], |r| {
        r.get::<_, String>(0)
    })? {
        let name = line(&name?, 60);
        if !found.contains(&name) && found.len() < 6 {
            found.push(name);
        }
    }
    Ok(found)
}

/// Everyone at work, without the thread that asks.
fn peers(db: &Connection, but: Option<i64>, commands: &[Command]) -> Result<Vec<Peer>> {
    let mut all = db.prepare(
        "SELECT t.id,t.project,p.name,t.title,t.provider,l.turn,
          unixepoch()-coalesce((SELECT max(at) FROM message_times JOIN messages m ON m.id=message
           WHERE m.thread=t.id AND m.role='user'),unixepoch()),
          coalesce((SELECT title FROM tasks WHERE thread=t.id AND away=0 AND state='doing'
            ORDER BY place LIMIT 1),
           (SELECT substr(body,1,300) FROM messages WHERE thread=t.id AND role='user'
            ORDER BY id DESC LIMIT 1),''),
          q.until,q.reason
         FROM live_turns l JOIN threads t ON t.id=l.thread JOIN projects p ON p.id=t.project
         LEFT JOIN quiet_times q ON q.thread=t.id AND q.until>unixepoch()
         ORDER BY t.id LIMIT 64",
    )?;
    let rows = all
        .query_map([], |r| {
            let until: Option<i64> = r.get(8)?;
            let reason: Option<String> = r.get(9)?;
            Ok((
                r.get::<_, String>(5)?,
                Peer {
                    thread: r.get(0)?,
                    project: r.get(1)?,
                    project_name: r.get(2)?,
                    title: r.get(3)?,
                    provider: r.get(4)?,
                    seconds: r.get(6)?,
                    doing: line(&r.get::<_, String>(7)?, 120),
                    quiet: until.zip(reason),
                    ..Peer::default()
                },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .filter(|(_, p)| Some(p.thread) != but)
        .map(|(turn, mut peer)| {
            peer.files = files(db, peer.thread, &turn)?;
            peer.commands = commands
                .iter()
                .filter(|c| c.thread == peer.thread)
                .cloned()
                .collect();
            Ok(peer)
        })
        .collect()
}

fn span(seconds: i64) -> String {
    match seconds {
        ..60 => format!("{}s", seconds.max(0)),
        60..3600 => format!("{} min", seconds.div_euclid(60)),
        _ => format!("{} h", seconds.div_euclid(3600)),
    }
}

/// One agent in one or two lines.
fn written(out: &mut String, peer: &Peer, near: bool) {
    let place = if near {
        "this project"
    } else {
        &peer.project_name
    };
    // Writing to a string cannot fail.
    let _ = write!(
        out,
        "\n- thread {} \"{}\" ({place}, {}): {}",
        peer.thread,
        line(&peer.title, 60),
        span(peer.seconds),
        if peer.doing.is_empty() {
            "working"
        } else {
            &peer.doing
        }
    );
    if near && !peer.files.is_empty() {
        let _ = write!(out, "; changed {}", peer.files.join(", "));
    }
    for command in peer.commands.iter().take(4) {
        let time = span(i64::try_from(command.seconds).unwrap_or(i64::MAX));
        let _ = write!(out, "; runs {} for {time}", command.name);
        if command.cpu_percent >= 1. {
            let _ = write!(out, " at {}% of the processor", command.cpu_percent);
        }
    }
    if let Some((until, reason)) = &peer.quiet {
        let left = until.saturating_sub(crate::mcp::now());
        let _ = write!(
            out,
            "; MEASURES for {} more ({reason}): start nothing heavy until then",
            span(left)
        );
    }
}

fn pressure(out: &mut String, now: Strain) {
    let word = if now.heavy() { "under strain" } else { "fine" };
    let _ = write!(
        out,
        "\nComputer: {word}, processor load {:.0}%, {} of {} GB memory free.",
        now.load * 100.,
        now.free_gb,
        now.total_gb
    );
}

fn mark(db: &Connection, thread: i64, upto: i64) -> Result<()> {
    db.execute(
        "INSERT INTO agent_chat_seen VALUES(?1,?2)
         ON CONFLICT(thread) DO UPDATE SET upto=max(upto,excluded.upto)",
        [thread, upto],
    )?;
    Ok(())
}

/// What others said since this agent last heard, and how many of it is left
/// out. Reading it once is hearing it.
fn unheard(db: &Connection, thread: i64) -> Result<(Vec<Said>, usize)> {
    let upto: i64 = db
        .query_row(
            "SELECT coalesce((SELECT upto FROM agent_chat_seen WHERE thread=?),
              (SELECT max(id) FROM agent_chat WHERE at<unixepoch()-?),0)",
            [thread, RECENT],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(0);
    let mut new = db
        .prepare(&format!(
            "SELECT {COLUMNS} FROM agent_chat c LEFT JOIN threads t ON t.id=c.thread
             WHERE c.id>?1 AND c.thread IS NOT ?2 AND (c.project IS NULL
              OR c.project=(SELECT project FROM threads WHERE id=?2))
             ORDER BY c.id DESC LIMIT 200"
        ))?
        .query_map([upto, thread], said)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let newest = new.first().map(|s| s.id);
    let gone = new.len().saturating_sub(HEARD);
    new.truncate(HEARD);
    new.reverse();
    if let Some(newest) = newest {
        mark(db, thread, newest)?;
    }
    Ok((new, gone))
}

fn messages(out: &mut String, new: &[Said], gone: usize) {
    if gone > 0 {
        let _ = write!(out, "\n({gone} earlier messages: read_chat)");
    }
    for m in new {
        let from = match m.thread {
            Some(id) => format!("thread {id} \"{}\"", line(&m.who, 40)),
            None => m.who.clone(),
        };
        let room = if m.project.is_none() {
            " to everyone"
        } else {
            ""
        };
        let _ = write!(out, "\n{from}{room}: {}", m.body);
    }
}

fn scratch_note(days: i64) -> String {
    let after = match days {
        ..0 => "the person clears it".to_owned(),
        0 => "it is cleared when this turn ends".to_owned(),
        1 => "it is cleared a day after your last turn".to_owned(),
        n => format!("it is cleared {n} days after your last turn"),
    };
    format!(
        "Throwaway files go to $BOOCODE_SCRATCH: {after}. Leave nothing else behind: no notes, \
         logs or copies outside it, no second build folder beside the project's own, no process \
         still running. What the person should keep belongs in the project."
    )
}

/// What a turn starts with, for an agent that has our tools.
pub(crate) fn brief(db: &Connection, thread: i64, commands: &[Command]) -> Result<Option<String>> {
    let mut out = scratch_note(Switch::ScratchDays.read(db)?);
    if Switch::Aware.on(db)? {
        let project: i64 =
            db.query_row("SELECT project FROM threads WHERE id=?", [thread], |r| {
                r.get(0)
            })?;
        let peers = peers(db, Some(thread), commands)?;
        let near = peers.iter().filter(|p| p.project == project).count();
        if peers.is_empty() {
            out.push_str("\nNo other agent works right now.");
        } else {
            let _ = write!(
                out,
                "\nOther agents at work: {}, {near} of them in this project.",
                peers.len()
            );
        }
        for peer in &peers {
            written(&mut out, peer, peer.project == project);
        }
        if let Some(now) = strain().filter(|now| now.heavy() || !peers.is_empty()) {
            pressure(&mut out, now);
        }
        let (new, gone) = unheard(db, thread)?;
        if !new.is_empty() {
            out.push_str("\nFrom the agents' chat:");
            messages(&mut out, &new, gone);
        }
        if !peers.is_empty() {
            out.push_str(
                "\nSettle it among yourselves with the BooCode tool `say`, without asking the \
                 person: before a heavy build, and before changing files another agent changes. \
                 Before measuring anything call `quiet`. `around` shows this again.",
            );
        }
    }
    Ok(Some(format!("<around-you>\n{out}\n</around-you>")))
}

/// Take a turn's quiet time away with the turn.
pub(crate) fn settle(db: &Connection, thread: i64) -> Result<()> {
    db.execute("DELETE FROM quiet_times WHERE thread=?", [thread])?;
    Ok(())
}

fn post(db: &Connection, room: Room, thread: Option<i64>, body: &str) -> Result<i64> {
    let body = body.trim();
    check(!body.is_empty(), "Write something first")?;
    check(
        body.chars().count() <= BODY,
        "Keep a message within 2,000 characters",
    )?;
    let who: String = match thread {
        Some(id) => db
            .query_row("SELECT title FROM threads WHERE id=?", [id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| Error::Invalid("There is no such thread".into()))?,
        None => "The person".into(),
    };
    db.execute(
        "INSERT INTO agent_chat(project,thread,who,body) VALUES(?,?,?,?)",
        params![room.project(), thread, line(&who, 180), body],
    )?;
    let id = db.last_insert_rowid();
    db.execute(
        "DELETE FROM agent_chat WHERE project IS ?1 AND id<=(SELECT id FROM agent_chat
          WHERE project IS ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)",
        params![room.project(), KEPT],
    )?;
    Ok(id)
}

/// What a hook prints after a tool, in the form agents take in mid-turn.
/// # Errors
/// Returns storage errors.
pub fn overheard(store: &Store, thread: i64) -> Result<Option<String>> {
    Ok(store.hear(thread)?.map(|text| {
        serde_json::json!({"hookSpecificOutput": {
            "hookEventName": "PostToolUse", "additionalContext": text
        }})
        .to_string()
    }))
}

impl Store {
    /// Every agent at work, with what it runs.
    /// # Errors
    /// Returns storage errors.
    pub fn peers(&self, but: Option<i64>, moment: Duration) -> Result<Vec<Peer>> {
        let commands = self.commands(moment)?;
        peers(&self.db()?, but, &commands)
    }

    /// The same in words, for an agent.
    /// # Errors
    /// Returns storage errors.
    pub fn around(&self, thread: Option<i64>) -> Result<String> {
        let commands = self.commands(Duration::from_millis(300))?;
        let db = self.db()?;
        let project: Option<i64> = thread
            .map(|id| db.query_row("SELECT project FROM threads WHERE id=?", [id], |r| r.get(0)))
            .transpose()?;
        let peers = peers(&db, thread, &commands)?;
        let near = peers.iter().filter(|p| Some(p.project) == project).count();
        let mut out = format!(
            "Other agents at work: {}, {near} in this project.",
            peers.len()
        );
        for peer in &peers {
            written(&mut out, peer, Some(peer.project) == project);
        }
        for left in commands.iter().filter(|c| c.left_behind) {
            let time = span(i64::try_from(left.seconds).unwrap_or(i64::MAX));
            let _ = write!(
                out,
                "\n- left running by thread {}, whose turn is over: {} for {time}",
                left.thread, left.name
            );
        }
        if let Some(now) = strain() {
            pressure(&mut out, now);
        }
        Ok(out)
    }

    /// What others said since this agent last heard, and what the person
    /// changed on its list, as a note for it.
    /// # Errors
    /// Returns storage errors.
    pub fn hear(&self, thread: i64) -> Result<Option<String>> {
        let tasks = crate::tasks::changed(&self.db()?, thread)?
            .then(|| self.write(|db| crate::tasks::news(db, thread)))
            .transpose()?
            .flatten();
        let notes: Vec<String> = [tasks, self.overhear(thread)?]
            .into_iter()
            .flatten()
            .collect();
        Ok((!notes.is_empty()).then(|| notes.join("\n\n")))
    }

    fn overhear(&self, thread: i64) -> Result<Option<String>> {
        // Most calls find nothing, and reading does not wait for writers.
        let waiting: bool = {
            let db = self.db()?;
            Switch::Aware.on(&db)?
                && db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM agent_chat WHERE thread IS NOT ?1
                      AND id>coalesce((SELECT upto FROM agent_chat_seen WHERE thread=?1),0)
                      AND at>=unixepoch()-?2 AND (project IS NULL
                       OR project=(SELECT project FROM threads WHERE id=?1)))",
                    [thread, RECENT],
                    |r| r.get(0),
                )?
        };
        if !waiting {
            return Ok(None);
        }
        let (new, gone) = self.write(|db| unheard(db, thread))?;
        if new.is_empty() {
            return Ok(None);
        }
        let mut out = "New in the agents' chat:".to_owned();
        messages(&mut out, &new, gone);
        out.push_str("\nAnswer with the BooCode tool `say` when it concerns you.");
        Ok(Some(out))
    }

    /// Say something in a room. Without a thread the person says it.
    /// # Errors
    /// Rejects an empty or a long message.
    pub fn say(&self, room: Room, thread: Option<i64>, body: &str) -> Result<i64> {
        self.write(|db| post(db, room, thread, body))
    }

    /// A room's messages, oldest first, ending before one when it is given.
    /// # Errors
    /// Returns storage errors.
    pub fn chat(&self, room: Room, before: Option<i64>, most: usize) -> Result<Vec<Said>> {
        let mut all = self
            .db()?
            .prepare(&format!(
                "SELECT {COLUMNS} FROM agent_chat c LEFT JOIN threads t ON t.id=c.thread
                 WHERE c.project IS ?1 AND c.id<?2 ORDER BY c.id DESC LIMIT ?3"
            ))?
            .query_map(
                params![
                    room.project(),
                    before.unwrap_or(i64::MAX),
                    i64::try_from(most.min(1000)).unwrap_or(1000)
                ],
                said,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        all.reverse();
        Ok(all)
    }

    /// The rooms something was said in, with the newest message of each.
    /// # Errors
    /// Returns storage errors.
    pub fn rooms(&self) -> Result<Vec<Said>> {
        Ok(self
            .db()?
            .prepare(&format!(
                "SELECT {COLUMNS} FROM agent_chat c LEFT JOIN threads t ON t.id=c.thread
                 WHERE c.id IN (SELECT max(id) FROM agent_chat GROUP BY project)
                 ORDER BY c.id DESC LIMIT 512"
            ))?
            .query_map([], said)?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Ask every agent to start nothing heavy for a while, or end that.
    /// # Errors
    /// Rejects a thread that is gone.
    pub fn quiet(&self, thread: i64, minutes: i64, reason: &str) -> Result<()> {
        let minutes = minutes.clamp(0, QUIET);
        let reason = line(reason, 120);
        self.write(|db| {
            if minutes == 0 {
                if db.execute("DELETE FROM quiet_times WHERE thread=?", [thread])? > 0 {
                    post(
                        db,
                        Room::Everyone,
                        Some(thread),
                        "Done measuring. Go ahead.",
                    )?;
                }
                return Ok(());
            }
            db.execute(
                "INSERT INTO quiet_times VALUES(?1,?2,unixepoch()+?3*60) ON CONFLICT(thread)
                 DO UPDATE SET reason=excluded.reason,until=excluded.until",
                params![thread, reason, minutes],
            )?;
            let text = format!(
                "Measuring for up to {minutes} min ({reason}). Please start nothing heavy until \
                 I say so."
            );
            post(db, Room::Everyone, Some(thread), &text).map(drop)
        })
    }
}
