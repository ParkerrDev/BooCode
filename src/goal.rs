//! Goals: a thread that goes on, turn after turn, until something is done.
//!
//! `/goal` and what is wanted, sent like any message, gives a thread its goal.
//! Each turn the agent is told what it works toward and how to say that it is
//! there. When a turn ends otherwise, the app that runs the thread sends it on.
//! Two switches, changed at any time, say what else may end it: whether it can
//! be paused, and whether the agent may give up. With both off nothing but the
//! goal itself, or the person ending it, stops the thread.
use crate::{Result, Store, check};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use std::borrow::Cow;

/// The word a goal starts with.
pub const COMMAND: &str = "/goal";
/// What the app sends to go on. The thread shows it as a mark, not a message.
pub const GO_ON: &str = "Go on with the goal.";

const REACHED: &str = "GOAL REACHED";
const BLOCKED: &str = "GOAL BLOCKED";
/// The longest goal. It goes along with every turn.
const MOST: usize = 8_000;
/// The longest wait between two tries, in seconds.
const LONGEST: i64 = 900;
/// A turn this short got nothing done, so the next one waits a little.
const SHORT: i64 = 15;
/// How long another window has to start the turn it claimed.
const CLAIMED: i64 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Active,
    Paused,
    /// The agent gave up, which it was allowed to.
    Blocked,
    Reached,
}

impl State {
    fn of(word: &str) -> Self {
        match word {
            "paused" => Self::Paused,
            "blocked" => Self::Blocked,
            "reached" => Self::Reached,
            _ => Self::Active,
        }
    }
}

/// What besides the goal itself may stop a thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Rules {
    pub can_pause: bool,
    pub can_give_up: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Goal {
    pub thread: i64,
    pub wanted: String,
    pub state: State,
    pub rules: Rules,
    /// Turns that ended.
    pub turns: u32,
    pub begun: i64,
    /// When the next turn may start, as a Unix time.
    pub due: i64,
    pub ended: Option<i64>,
    /// Why it stands still, or why the last turn did not get there.
    pub note: String,
}

impl Goal {
    /// What starts the next turn.
    #[must_use]
    pub fn next_prompt(&self) -> String {
        if self.turns == 0 {
            format!("{COMMAND} {}", self.wanted)
        } else {
            GO_ON.into()
        }
    }
}

const COLUMNS: &str = "thread,wanted,state,can_pause,can_give_up,turns,begun,due,ended,note";

fn read(r: &Row<'_>) -> rusqlite::Result<Goal> {
    Ok(Goal {
        thread: r.get(0)?,
        wanted: r.get(1)?,
        state: State::of(&r.get::<_, String>(2)?),
        rules: Rules {
            can_pause: r.get(3)?,
            can_give_up: r.get(4)?,
        },
        turns: r.get(5)?,
        begun: r.get(6)?,
        due: r.get(7)?,
        ended: r.get(8)?,
        note: r.get(9)?,
    })
}

fn find(db: &Connection, thread: i64) -> Result<Option<Goal>> {
    Ok(db
        .query_row(
            &format!("SELECT {COLUMNS} FROM goals WHERE thread=?"),
            [thread],
            read,
        )
        .optional()?)
}

fn now(db: &Connection) -> Result<i64> {
    Ok(db.query_row("SELECT unixepoch()", [], |r| r.get(0))?)
}

/// The goal a message sets, when it sets one.
#[must_use]
pub fn asked(prompt: &str) -> Option<&str> {
    let rest = prompt.trim_start().strip_prefix(COMMAND)?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
}

/// Take in the goal a message sets, and give back what the agent is asked.
pub(crate) fn begin<'a>(db: &Connection, thread: i64, prompt: &'a str) -> Result<&'a str> {
    let Some(wanted) = asked(prompt) else {
        return Ok(prompt);
    };
    put(db, thread, wanted)?;
    Ok(wanted)
}

/// Give a thread its goal. One it had before is replaced, and its switches stay.
/// The same one sent again, as after a crash, has gone on all along.
fn put(db: &Connection, thread: i64, wanted: &str) -> Result<()> {
    check(!wanted.is_empty(), "Say what the goal is after /goal")?;
    check(
        wanted.len() <= MOST,
        "Keep the goal within 8,000 characters",
    )?;
    let rules = rules_in(db)?;
    db.execute(
        "INSERT INTO goals(thread,wanted,can_pause,can_give_up,begun,due)
         VALUES(?1,?2,?3,?4,unixepoch(),unixepoch())
         ON CONFLICT(thread) DO UPDATE SET wanted=excluded.wanted,state='active',turns=0,
          misses=0,due=excluded.due,ended=NULL,note='',
          begun=CASE WHEN state='active' AND wanted=excluded.wanted THEN begun
                ELSE excluded.begun END",
        params![thread, wanted, rules.can_pause, rules.can_give_up],
    )?;
    Ok(())
}

/// Add what the agent has to know to a turn of a thread with a goal.
pub(crate) fn brief<'a>(db: &Connection, thread: i64, text: &'a str) -> Result<Cow<'a, str>> {
    let Some(goal) = find(db, thread)?.filter(|g| g.state == State::Active) else {
        return Ok(text.into());
    };
    // A turn that never gets to its end, as in a crash, is due again at once.
    db.execute("UPDATE goals SET due=unixepoch() WHERE thread=?", [thread])?;
    Ok(format!("{text}\n\n{}", instructions(&goal)).into())
}

fn instructions(goal: &Goal) -> String {
    let giving_up = if goal.rules.can_give_up {
        format!(
            "If the goal cannot be reached, and at least three ways that really differ have \
             failed, end the reply with the line `{BLOCKED}: ` and the reason."
        )
    } else {
        "Giving up is not an outcome here, and neither is calling the goal impossible, out of \
         scope or better left for later. When something stands in the way, find out what \
         exactly, then try a way you have not tried, or a smaller part of it. When a part needs \
         something only the person has, do all the rest first and say in one line what you need."
            .to_owned()
    };
    let last = if goal.note.is_empty() || goal.turns == 0 {
        String::new()
    } else {
        format!(
            "\nThe last turn ended without the goal: {}\nTake another way this time.",
            goal.note
        )
    };
    format!(
        "<thread-goal>\nThis thread works toward a goal, and is sent on after every turn until it is \
         reached:\n{wanted}\n\nStart from what is already done: look at the real state, not at \
         what was said about it. Get as far as you can in this turn. The goal is reached when \
         every part of it is there and you have checked each part yourself, by running it, \
         reading it or looking at it. Then, and only then, end the reply with the line \
         `{REACHED}`. {giving_up}\nThe goal gives you no new rights. Never fake a result, weaken \
         a check or go around a refusal to get there.{last}\n</thread-goal>",
        wanted = goal.wanted,
    )
}

/// What a reply says about the goal, and the reply without that line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Said {
    Nothing,
    Reached,
    Blocked(String),
}

pub(crate) fn heard(reply: &str) -> (Cow<'_, str>, Said) {
    let text = reply.trim_end();
    let (before, last) = text.rsplit_once('\n').unwrap_or(("", text));
    let line = last.trim().trim_matches(['`', '*']).trim();
    let said = if line == REACHED {
        Said::Reached
    } else if let Some(why) = line.strip_prefix(BLOCKED) {
        let why = why.trim_start_matches(':').trim();
        Said::Blocked(why.chars().take(400).collect())
    } else {
        return (reply.into(), Said::Nothing);
    };
    let rest = before.trim_end();
    let rest = match (&said, rest.is_empty()) {
        (_, false) => rest.to_owned(),
        (Said::Blocked(why), true) => format!("Blocked: {why}"),
        _ => "The goal is reached.".to_owned(),
    };
    (rest.into(), said)
}

/// How a turn ended: the thread's status and what was said.
pub(crate) struct Ended<'a> {
    pub status: &'a str,
    pub said: &'a Said,
    /// The error, when it is one.
    pub text: &'a str,
}

/// Whether the thread works toward a goal, so a reply may speak about it.
pub(crate) fn active(db: &Connection, thread: i64) -> Result<bool> {
    Ok(find(db, thread)?.is_some_and(|g| g.state == State::Active))
}

/// Decide what comes after a turn.
pub(crate) fn settle(db: &Connection, thread: i64, ended: &Ended<'_>) -> Result<()> {
    let Some(goal) = find(db, thread)?.filter(|g| g.state == State::Active) else {
        return Ok(());
    };
    let time = now(db)?;
    let misses: u32 = db.query_row("SELECT misses FROM goals WHERE thread=?", [thread], |r| {
        r.get(0)
    })?;
    let quick = time.saturating_sub(goal.due) < SHORT;
    let Rules {
        can_pause,
        can_give_up,
    } = goal.rules;
    let (state, note, misses, wait) = match (ended.status, ended.said) {
        ("idle", Said::Reached) => ("reached", "", 0, 0),
        ("idle", Said::Blocked(why)) if can_give_up => ("blocked", why.as_str(), 0, 0),
        ("idle", said) => {
            let why = if let Said::Blocked(why) = said {
                why
            } else {
                ""
            };
            let misses = if quick { misses.saturating_add(1) } else { 0 };
            ("active", why, misses, pause(misses, 5))
        }
        ("stopped", _) if can_pause => ("paused", "Stopped", 0, 0),
        // Time to end the goal instead, or to say something.
        ("stopped", _) => ("active", "", 0, 10),
        (_, _) if can_pause => ("paused", ended.text, 0, 0),
        _ => {
            let misses = misses.saturating_add(1);
            ("active", ended.text, misses, pause(misses, 15))
        }
    };
    let note: String = note.chars().take(400).collect();
    db.execute(
        "UPDATE goals SET state=?2,note=?3,misses=?4,due=?5,turns=turns+1,
          ended=CASE WHEN ?2='active' THEN NULL ELSE ?6 END WHERE thread=?1",
        params![thread, state, note, misses, time.saturating_add(wait), time],
    )?;
    Ok(())
}

/// Seconds to wait after some misses in a row: twice as long each time.
fn pause(misses: u32, first: i64) -> i64 {
    let Some(doublings) = misses.checked_sub(1) else {
        return 0;
    };
    2_i64
        .checked_pow(doublings)
        .and_then(|times| times.checked_mul(first))
        .map_or(LONGEST, |wait| wait.min(LONGEST))
}

fn rules_in(db: &Connection) -> Result<Rules> {
    let kept = db
        .query_row("SELECT can_pause,can_give_up FROM goal_rules", [], |r| {
            Ok(Rules {
                can_pause: r.get(0)?,
                can_give_up: r.get(1)?,
            })
        })
        .optional()?;
    Ok(kept.unwrap_or_default())
}

impl Store {
    /// # Errors
    /// Returns storage errors.
    pub fn goal(&self, thread: i64) -> Result<Option<Goal>> {
        find(&self.db()?, thread)
    }

    /// Every thread that has a goal, reached ones too until they are put away.
    /// # Errors
    /// Returns storage errors.
    pub fn goals(&self) -> Result<Vec<Goal>> {
        Ok(self
            .db()?
            .prepare(&format!(
                "SELECT {COLUMNS} FROM goals ORDER BY thread LIMIT 4096"
            ))?
            .query_map([], read)?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Give a thread a goal. The app that is open starts on it.
    /// # Errors
    /// Rejects an empty or very long goal and a missing thread.
    pub fn set_goal(&self, thread: i64, wanted: &str) -> Result<()> {
        self.write(|db| put(db, thread, wanted.trim()))
    }

    /// What the next goal starts with: what was chosen last.
    /// # Errors
    /// Returns storage errors.
    pub fn goal_rules(&self) -> Result<Rules> {
        rules_in(&self.db()?)
    }

    /// Choose what may stop goals from now on, and the one a thread has. One
    /// that stands still for a reason that no longer counts goes on.
    /// # Errors
    /// Returns storage errors.
    pub fn set_goal_rules(&self, thread: Option<i64>, rules: Rules) -> Result<()> {
        let Rules {
            can_pause,
            can_give_up,
        } = rules;
        self.write(|db| {
            db.execute(
                "INSERT INTO goal_rules(id,can_pause,can_give_up) VALUES(1,?,?) ON CONFLICT(id)
                 DO UPDATE SET can_pause=excluded.can_pause,can_give_up=excluded.can_give_up",
                params![can_pause, can_give_up],
            )?;
            db.execute(
                "UPDATE goals SET can_pause=?2,can_give_up=?3 WHERE thread=?1",
                params![thread, can_pause, can_give_up],
            )?;
            db.execute(
                "UPDATE goals SET state='active',due=unixepoch(),ended=NULL WHERE thread=?1
                 AND ((state='paused' AND NOT ?2) OR (state='blocked' AND NOT ?3))",
                params![thread, can_pause, can_give_up],
            )?;
            Ok(())
        })
    }

    /// Let a goal stand still.
    /// # Errors
    /// Rejects one that cannot be paused, and a thread without an active one.
    pub fn pause_goal(&self, thread: i64) -> Result<()> {
        self.write(|db| {
            let goal = find(db, thread)?.filter(|g| g.state == State::Active);
            check(goal.is_some(), "This thread has no goal that runs")?;
            check(
                goal.is_some_and(|g| g.rules.can_pause),
                "This goal cannot be paused. Allow that first, or end it.",
            )?;
            db.execute(
                "UPDATE goals SET state='paused',note='',ended=unixepoch() WHERE thread=?",
                [thread],
            )?;
            Ok(())
        })
    }

    /// Go on with a goal, whatever it stands still for, and now rather than
    /// after a wait.
    /// # Errors
    /// Rejects a thread without a goal.
    pub fn resume_goal(&self, thread: i64) -> Result<()> {
        let found = self.change(
            "UPDATE goals SET state='active',due=unixepoch(),misses=0,ended=NULL WHERE thread=?",
            [thread],
        )?;
        check(found == 1, "This thread has no goal")
    }

    /// End a goal, or put away one that is over. The turn that runs goes on.
    /// # Errors
    /// Rejects a thread without a goal.
    pub fn end_goal(&self, thread: i64) -> Result<()> {
        let found = self.change("DELETE FROM goals WHERE thread=?", [thread])?;
        check(found == 1, "This thread has no goal")
    }

    /// Take the next turn of a goal, when it is due and nobody else has it.
    /// # Errors
    /// Returns storage errors.
    pub fn claim_goal(&self, thread: i64) -> Result<bool> {
        let taken = self.change(
            &format!(
                "UPDATE goals SET due=unixepoch()+{CLAIMED} WHERE thread=? AND state='active'
                 AND due<=unixepoch() AND NOT EXISTS(SELECT 1 FROM live_turns
                  WHERE live_turns.thread=goals.thread)"
            ),
            [thread],
        )?;
        Ok(taken == 1)
    }
}

#[cfg(test)]
mod tests;
