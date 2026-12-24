//! What runs by the clock while `BooCode` is open: a prompt that starts a
//! thread in a project, or a command. Extensions bring their own.
#[cfg(test)]
mod tests;

use crate::{Error, Result, Store, check, rpc::invalid};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A daily one that was missed, because the computer slept, still runs this
/// long after its time.
const LATE: i64 = 12 * 3_600;
const DAY: i64 = 86_400;
const DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// "every 15 minutes", "every 2 hours", "daily 09:00", "weekdays 9:00",
/// "mon,wed 18:30".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Every(i64),
    /// The days as bits from Sunday, and the minute of the day.
    At(u8, i64),
}

fn unclear() -> Error {
    invalid(
        "Say when like: every 15 minutes, every 2 hours, daily 09:00, weekdays 09:00 or \
         mon,wed 18:30",
    )
}

impl When {
    /// # Errors
    /// Says how to write it when it cannot be read.
    pub fn read(text: &str) -> Result<Self> {
        let text = text.trim().to_lowercase();
        let (first, rest) = text.split_once(' ').ok_or_else(unclear)?;
        let rest = rest.trim();
        if first == "every" {
            let (count, unit) = rest.split_once(' ').unwrap_or(("1", rest));
            let count: i64 = count.parse().map_err(|_| unclear())?;
            let unit = match unit.trim().trim_end_matches('s') {
                "minute" | "min" => 60,
                "hour" => 3_600,
                "day" => DAY,
                _ => return Err(unclear()),
            };
            check((1..=1_000).contains(&count), "Use a number from 1 to 1,000")?;
            return Ok(Self::Every(count.saturating_mul(unit)));
        }
        let (hour, minute) = rest.split_once(':').ok_or_else(unclear)?;
        let hour: i64 = hour.parse().map_err(|_| unclear())?;
        let minute: i64 = minute.parse().map_err(|_| unclear())?;
        if !(0..24).contains(&hour) || !(0..60).contains(&minute) {
            return Err(unclear());
        }
        let days = match first {
            "daily" => 0b111_1111,
            "weekdays" => 0b011_1110,
            "weekends" => 0b100_0001,
            list => list.split(',').take(7).try_fold(0u8, |all, day| {
                let at = DAYS.iter().position(|d| day.trim().starts_with(d));
                at.map(|at| all | 1 << at).ok_or_else(unclear)
            })?,
        };
        Ok(Self::At(
            days,
            hour.saturating_mul(60).saturating_add(minute),
        ))
    }

    /// The latest time at or before `now` that it was meant to run.
    fn latest(days: u8, minute: i64, now: i64, offset: i64) -> Option<i64> {
        let local = now.saturating_add(offset);
        let today = local.div_euclid(DAY);
        (0..8).find_map(|back| {
            let day = today.saturating_sub(back);
            // The first of January 1970 was a Thursday.
            let weekday = day.saturating_add(4).rem_euclid(7);
            let at = day
                .saturating_mul(DAY)
                .saturating_add(minute.saturating_mul(60));
            (days >> weekday & 1 == 1 && at <= local).then(|| at.saturating_sub(offset))
        })
    }

    /// Whether it is time, given when it last ran.
    #[must_use]
    pub fn due(self, last: i64, now: i64, offset: i64) -> bool {
        match self {
            Self::Every(seconds) => now.saturating_sub(last) >= seconds,
            Self::At(days, minute) => Self::latest(days, minute, now, offset)
                .is_some_and(|at| at > last && now.saturating_sub(at) <= LATE),
        }
    }

    /// When it runs next.
    #[must_use]
    pub fn next(self, last: i64, now: i64, offset: i64) -> i64 {
        match self {
            Self::Every(seconds) => last.saturating_add(seconds).max(now),
            Self::At(days, minute) => (0..9)
                .filter_map(|ahead| {
                    let then = now.saturating_add(DAY.saturating_mul(ahead));
                    Self::latest(days, minute, then, offset)
                })
                .find(|at| *at > now)
                .unwrap_or(now),
        }
    }
}

/// What a routine does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Job {
    /// Starts a thread with these words.
    Prompt(String),
    /// Runs in a shell.
    Run(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Routine {
    /// What its last run is stored under.
    pub key: String,
    /// Nothing for one that an extension brings.
    pub id: Option<i64>,
    pub title: String,
    pub when: String,
    pub project: Option<i64>,
    pub job: Job,
    pub active: bool,
    pub last: Option<(i64, String)>,
    pub next: Option<i64>,
    /// The extension's folder.
    pub folder: Option<PathBuf>,
}

/// One the person or an agent writes.
#[derive(Clone, Debug, Deserialize)]
pub struct NewRoutine {
    pub title: String,
    pub when: String,
    pub project: Option<i64>,
    #[serde(flatten)]
    pub job: Job,
}

fn clock(db: &Connection) -> Result<(i64, i64)> {
    Ok(db.query_row(
        "SELECT unixepoch(),unixepoch('now','localtime')-unixepoch()",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

fn note(db: &Connection, key: &str, text: &str) -> Result<()> {
    let text: String = text.trim().chars().take(300).collect();
    db.execute(
        "INSERT INTO routine_runs VALUES(?1,unixepoch(),?2)
         ON CONFLICT(name) DO UPDATE SET at=excluded.at,note=excluded.note",
        [key, &text],
    )?;
    Ok(())
}

fn last(db: &Connection, key: &str) -> Result<Option<(i64, String)>> {
    Ok(db
        .query_row(
            "SELECT at,note FROM routine_runs WHERE name=?",
            [key],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

impl Store {
    /// The person's routines, then those of extensions that are on.
    /// # Errors
    /// Returns storage errors.
    pub fn routines(&self) -> Result<Vec<Routine>> {
        let db = self.db()?;
        let mut all = db
            .prepare(
                "SELECT id,title,whenever,project,prompt,command,active FROM routines
                 ORDER BY id LIMIT 200",
            )?
            .query_map([], |r| {
                let (id, prompt): (i64, String) = (r.get(0)?, r.get(4)?);
                Ok(Routine {
                    key: format!("routine:{id}"),
                    id: Some(id),
                    title: r.get(1)?,
                    when: r.get(2)?,
                    project: r.get(3)?,
                    job: if prompt.is_empty() {
                        Job::Run(r.get(5)?)
                    } else {
                        Job::Prompt(prompt)
                    },
                    active: r.get(6)?,
                    last: None,
                    next: None,
                    folder: None,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for extension in self.extensions()?.into_iter().filter(|e| e.active) {
            for (n, routine) in extension.manifest.routines.iter().enumerate() {
                all.push(Routine {
                    key: format!("extension:{}:{n}", extension.id),
                    id: None,
                    title: routine.title.clone(),
                    when: routine.when.clone(),
                    project: None,
                    job: routine.job.clone(),
                    active: true,
                    last: None,
                    next: None,
                    folder: Some(extension.folder.clone()),
                });
            }
        }
        let (now, offset) = clock(&db)?;
        for routine in &mut all {
            routine.last = last(&db, &routine.key)?;
            let from = routine.last.as_ref().map_or(now, |(at, _)| *at);
            routine.next = When::read(&routine.when)
                .ok()
                .filter(|_| routine.active)
                .map(|when| when.next(from, now, offset));
        }
        Ok(all)
    }

    /// # Errors
    /// Rejects an empty title or job, a time that cannot be read and a prompt
    /// without a project.
    pub fn add_routine(&self, new: &NewRoutine) -> Result<i64> {
        When::read(&new.when)?;
        let title = new.title.trim();
        check(
            !title.is_empty() && title.len() <= 120,
            "Give it a short name",
        )?;
        let (prompt, command) = match &new.job {
            Job::Prompt(text) => {
                check(new.project.is_some(), "Say which project it runs in")?;
                crate::validate_body(text)?;
                (text.trim(), "")
            }
            Job::Run(text) => ("", text.trim()),
        };
        check(
            !prompt.is_empty() || !command.is_empty(),
            "Say what it does",
        )?;
        self.write(|db| {
            db.execute(
                "INSERT INTO routines(title,whenever,project,prompt,command) VALUES(?,?,?,?,?)",
                params![title, new.when.trim(), new.project, prompt, command],
            )?;
            let id = db.last_insert_rowid();
            // Its first time counts from now.
            note(db, &format!("routine:{id}"), "")?;
            Ok(id)
        })
    }

    /// # Errors
    /// Returns storage errors.
    pub fn set_routine(&self, id: i64, active: bool) -> Result<()> {
        self.write(|db| {
            let changed = db.execute(
                "UPDATE routines SET active=? WHERE id=?",
                params![active, id],
            )?;
            check(changed == 1, "There is no such routine")?;
            note(db, &format!("routine:{id}"), "")
        })
    }

    /// # Errors
    /// Returns storage errors.
    pub fn remove_routine(&self, id: i64) -> Result<()> {
        self.write(|db| {
            db.execute("DELETE FROM routines WHERE id=?", [id])?;
            db.execute(
                "DELETE FROM routine_runs WHERE name=?",
                [format!("routine:{id}")],
            )?;
            Ok(())
        })
    }

    /// Takes what is due, so that no other window runs it too.
    /// # Errors
    /// Returns storage errors.
    pub fn due_routines(&self) -> Result<Vec<Routine>> {
        let mut due = Vec::new();
        for routine in self.routines()?.into_iter().filter(|r| r.active) {
            let Ok(when) = When::read(&routine.when) else {
                continue;
            };
            let taken = self.write(|db| {
                let (now, offset) = clock(db)?;
                let Some((at, _)) = last(db, &routine.key)? else {
                    // An extension that was just turned on.
                    note(db, &routine.key, "")?;
                    return Ok(false);
                };
                let due = when.due(at, now, offset);
                if due {
                    note(db, &routine.key, "Started")?;
                }
                Ok(due)
            })?;
            if taken {
                due.push(routine);
            }
        }
        Ok(due)
    }

    /// Runs one that is a command, and notes how it went.
    /// # Errors
    /// Returns storage errors.
    pub fn run_routine(&self, routine: &Routine) -> Result<()> {
        let Job::Run(command) = &routine.job else {
            return Ok(());
        };
        let extension = routine.folder.as_ref().and_then(|f| f.file_name());
        let settings = match extension.and_then(|n| n.to_str()) {
            Some(id) => self.extension(id)?.variables(),
            None => Vec::new(),
        };
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let folder = routine.folder.clone().unwrap_or(home);
        let said = crate::extensions::shell(command, &folder, &settings, None);
        let text = match &said {
            Ok(text) => text.lines().next().unwrap_or("Done").to_owned(),
            Err(error) => format!("Failed: {error}"),
        };
        self.write(|db| note(db, &routine.key, &text))
    }

    /// Notes what came of one that started a thread.
    /// # Errors
    /// Returns storage errors.
    pub fn note_routine(&self, key: &str, text: &str) -> Result<()> {
        self.write(|db| note(db, key, text))
    }
}
