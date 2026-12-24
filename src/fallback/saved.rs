//! The stored side of fallback: the user's choice, which accounts said they
//! were out, and what each thread switched to.
use super::{Limit, limit};
use crate::{Error, Result, Store, Target, check};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{SystemTime, UNIX_EPOCH},
};

/// Who decides which account takes over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// By intelligence and usage left, worked out again for every switch.
    #[default]
    Automatic,
    /// The user's own order.
    Manual,
    /// Never switch.
    Off,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Manual => "manual",
            Self::Off => "off",
        }
    }
}

/// The fallback choice. Automatic until the user makes one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub mode: Mode,
    /// The user's own order of accounts, kept while another mode is on.
    pub accounts: Vec<String>,
    /// Providers no message goes to by itself, by their pool of accounts.
    #[serde(default)]
    pub skipped: BTreeSet<String>,
}

impl Settings {
    /// The order to follow in manual mode.
    #[must_use]
    pub fn manual(&self) -> Option<&[String]> {
        (self.mode == Mode::Manual).then_some(self.accounts.as_slice())
    }
}

/// The settings and every account that said it was out of usage.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub settings: Settings,
    pub limits: BTreeMap<String, Limit>,
}

/// A line in a thread saying what it switched to and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub id: i64,
    /// The message it follows, or 0 at the top of the thread.
    pub after: i64,
    pub body: String,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or_default()
}

fn note(db: &Connection, thread: i64, body: &str) -> Result<()> {
    let body: String = body.trim().chars().take(900).collect();
    db.execute(
        "INSERT INTO fallback_notes(thread,after,body)
         VALUES(?1,coalesce((SELECT max(id) FROM messages WHERE thread=?1),0),?2)",
        params![thread, body],
    )?;
    Ok(())
}

impl Store {
    /// The fallback settings and the accounts out of usage.
    /// # Errors
    /// Reports storage errors.
    pub fn fallback_state(&self) -> Result<State> {
        let db = self.db()?;
        let row: Option<(String, String)> = db
            .query_row(
                "SELECT mode,accounts FROM fallback_settings WHERE id=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let skipped = db
            .prepare("SELECT pool FROM fallback_skips LIMIT 256")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let settings = match row {
            Some((mode, accounts)) => Settings {
                mode: match mode.as_str() {
                    "manual" => Mode::Manual,
                    "off" => Mode::Off,
                    _ => Mode::Automatic,
                },
                accounts: serde_json::from_str(&accounts)?,
                skipped,
            },
            None => Settings {
                skipped,
                ..Settings::default()
            },
        };
        let mut query = db.prepare("SELECT account,at,until FROM account_limits LIMIT 256")?;
        let limits = query
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    Limit {
                        at: r.get(1)?,
                        until: r.get(2)?,
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(State { settings, limits })
    }

    /// Choose who decides, and in manual mode the order.
    /// # Errors
    /// Rejects an order with repeated or too many accounts.
    pub fn save_fallback(&self, settings: &Settings) -> Result<()> {
        let names = &settings.accounts;
        let unique = names.iter().collect::<std::collections::BTreeSet<_>>();
        check(
            names.len() <= super::MAX_ACCOUNTS && unique.len() == names.len(),
            "List each account once",
        )?;
        let order = serde_json::to_string(names)?;
        self.write(|db| {
            db.execute(
                "INSERT INTO fallback_settings(id,mode,accounts) VALUES(1,?1,?2)
                 ON CONFLICT(id) DO UPDATE SET mode=excluded.mode,accounts=excluded.accounts",
                params![settings.mode.name(), order],
            )?;
            db.execute("DELETE FROM fallback_skips", [])?;
            for pool in settings.skipped.iter().take(super::MAX_ACCOUNTS) {
                db.execute("INSERT INTO fallback_skips(pool) VALUES(?)", [pool])?;
            }
            Ok(())
        })
    }

    /// Remember what a finished turn says about its account: out of usage, or
    /// answering again.
    pub(crate) fn note_outcome(&self, account: &str, outcome: std::result::Result<(), &Error>) {
        let _saved = match outcome {
            Ok(()) => self.clear_account_limit(account),
            Err(Error::Stopped) => Ok(()),
            Err(error) => limit(&error.to_string(), now()).map_or(Ok(()), |l| {
                self.change(
                    "INSERT INTO account_limits(account,at,until) VALUES(?1,?2,?3)
                     ON CONFLICT(account) DO UPDATE SET at=excluded.at,until=excluded.until",
                    params![account, l.at, l.until],
                )
                .map(|_| ())
            }),
        };
    }

    /// Forget that an account was out of usage, after a reset for example.
    /// # Errors
    /// Reports storage errors.
    pub fn clear_account_limit(&self, account: &str) -> Result<()> {
        let held: bool = self.db()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM account_limits WHERE account=?)",
            [account],
            |r| r.get(0),
        )?;
        if held {
            self.change("DELETE FROM account_limits WHERE account=?", [account])?;
        }
        Ok(())
    }

    /// Move a conversation to another account and say why in the thread. A
    /// blank thread changes in place. One with messages continues on a new
    /// branch, as a handoff the user makes does. Returns the thread to use.
    /// # Errors
    /// Rejects running threads, delegated tasks, unavailable accounts and
    /// models the account does not take. The conversation stays as it was.
    pub fn fall_back(
        &self,
        target: Target,
        expected: &str,
        (account, model, effort): (&str, Option<&str>, Option<&str>),
        why: &str,
    ) -> Result<i64> {
        check(!why.trim().is_empty(), "Say why the thread moved")?;
        let used = match target.thread {
            Some(id) => self.db()?.query_row(
                "SELECT EXISTS(SELECT 1 FROM messages WHERE thread=?)",
                [id],
                |r| r.get(0),
            )?,
            None => false,
        };
        let (Some(origin), true) = (target.thread, used) else {
            let id = self.configure_model(target, account, model, effort)?;
            self.write(|db| note(db, id, why))?;
            return Ok(id);
        };
        let id = self.handoff(origin, expected, account, (model, effort))?;
        self.write(|db| {
            if id != origin {
                // Earlier switches stay visible on the new branch.
                db.execute(
                    "INSERT INTO fallback_notes(thread,after,body)
                     SELECT ?1,n.id,f.body FROM fallback_notes f
                     JOIN messages n ON n.source=printf('fork:%d:%d',?1,f.after)
                     WHERE f.thread=?2 ORDER BY f.id LIMIT 64",
                    params![id, origin],
                )?;
                note(db, origin, &format!("Continued in a new thread. {why}"))?;
            }
            note(db, id, why)
        })?;
        Ok(id)
    }

    /// Leave a line in a thread about a switch that could not be made.
    /// # Errors
    /// Reports storage errors.
    pub fn note_fallback(&self, thread: i64, body: &str) -> Result<()> {
        check(!body.trim().is_empty(), "Say what happened")?;
        self.write(|db| note(db, thread, body))
    }

    /// The switches of a thread, oldest first.
    /// # Errors
    /// Reports storage errors.
    pub fn fallback_notes(&self, thread: i64) -> Result<Vec<Note>> {
        let db = self.db()?;
        let mut query = db.prepare_cached(
            "SELECT id,after,body FROM (SELECT id,after,body FROM fallback_notes
             WHERE thread=? ORDER BY id DESC LIMIT 128) ORDER BY id",
        )?;
        let rows = query.query_map([thread], |r| {
            Ok(Note {
                id: r.get(0)?,
                after: r.get(1)?,
                body: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> anyhow::Result<(tempfile::TempDir, Store)> {
        let dir = tempfile::tempdir()?;
        std::fs::write(
            dir.path().join("providers.json"),
            r#"[{"name":"Main","command":"codex"},{"name":"Spare","command":"codex"},{"name":"Echo","command":"cat"}]"#,
        )?;
        let store = Store::at(dir.path())?;
        Ok((dir, store))
    }

    #[test]
    fn automatic_until_the_user_chooses() -> anyhow::Result<()> {
        let (_dir, store) = store()?;
        assert_eq!(store.fallback_state()?, State::default());
        assert_eq!(store.fallback_state()?.settings.mode, Mode::Automatic);
        let mine = Settings {
            mode: Mode::Manual,
            accounts: vec!["Spare".into(), "Main".into()],
            skipped: BTreeSet::from(["cat".into()]),
        };
        store.save_fallback(&mine)?;
        assert_eq!(store.fallback_state()?.settings, mine);
        let twice = Settings {
            accounts: vec!["Main".into(), "Main".into()],
            ..mine.clone()
        };
        assert!(store.save_fallback(&twice).is_err());
        assert_eq!(store.fallback_state()?.settings, mine);
        Ok(())
    }

    #[test]
    fn a_limit_is_kept_until_the_account_answers() -> anyhow::Result<()> {
        let (_dir, store) = store()?;
        let spent = Error::Invalid(super::super::exhausted("", Some(now() + 7_200)));
        store.note_outcome("Main", Err(&spent));
        store.note_outcome("Spare", Err(&Error::Invalid("Connection reset".into())));
        store.note_outcome("Spare", Err(&Error::Stopped));
        let limits = store.fallback_state()?.limits;
        assert_eq!(limits.keys().collect::<Vec<_>>(), ["Main"]);
        assert!(limits.get("Main").is_some_and(|l| l.until.is_some()));
        store.note_outcome("Main", Ok(()));
        assert!(store.fallback_state()?.limits.is_empty());
        Ok(())
    }

    #[test]
    fn a_blank_thread_changes_in_place_and_says_so() -> anyhow::Result<()> {
        let (_dir, store) = store()?;
        let id = store.thread(1, "Main", None)?;
        let target = Target {
            thread: Some(id),
            ..Target::blank(1)
        };
        let next = store.fall_back(target, "Main", ("Spare", None, None), "Main is out.")?;
        assert_eq!(next, id);
        assert_eq!(store.thread_by_id(id)?.provider, "Spare");
        let notes = store.fallback_notes(id)?;
        assert_eq!(notes.first().map(|n| n.after), Some(0));
        Ok(())
    }

    #[test]
    fn a_used_thread_continues_on_a_branch_with_every_note() -> anyhow::Result<()> {
        let (_dir, store) = store()?;
        let id = store.thread(1, "Echo", None)?;
        store.write(|db| {
            db.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?1,'user','hi'),(?1,'assistant','hello')",
                [id],
            )?;
            Ok(())
        })?;
        let at = |thread| Target {
            thread: Some(thread),
            ..Target::blank(1)
        };
        let next = store.fall_back(at(id), "Echo", ("Main", None, None), "Echo is out.")?;
        assert_ne!(next, id);
        assert_eq!(store.thread_by_id(next)?.provider, "Main");
        assert_eq!(store.thread_by_id(id)?.provider, "Echo");
        assert_eq!(store.fallback_notes(id)?.len(), 1);
        store.write(|db| {
            db.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?1,'user','more'),(?1,'error','out')",
                [next],
            )?;
            Ok(())
        })?;
        let last = store.fall_back(at(next), "Main", ("Spare", None, None), "Main is out.")?;
        let notes = store.fallback_notes(last)?;
        let bodies: Vec<_> = notes.iter().map(|n| n.body.as_str()).collect();
        assert_eq!(bodies, ["Echo is out.", "Main is out."]);
        let ids: Vec<i64> = store.messages(last)?.iter().map(|m| m.id).collect();
        assert!(notes.iter().all(|n| ids.contains(&n.after)));
        // A running thread never moves.
        store.write(|db| {
            db.execute("UPDATE threads SET status='running' WHERE id=?", [last])?;
            Ok(())
        })?;
        assert!(
            store
                .fall_back(at(last), "Spare", ("Main", None, None), "No")
                .is_err()
        );
        Ok(())
    }
}
