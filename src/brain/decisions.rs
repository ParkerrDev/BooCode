//! Predict the next explicit pick. Neither a pick nor a skip labels output quality.
use super::{Result, Scope, Store, check, menu::Choice, params};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

const WINDOW: u8 = 64;
const MIN_OBSERVATIONS: u8 = 5;

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct Context {
    group: [u8; 32],
    origin: [u8; 32],
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct PickHistory {
    pub picked: u8,
    pub skipped: u8,
    pub estimated_pick_percent: Option<u8>,
}

impl PickHistory {
    fn new(picked: u8, total: u8) -> Result<Self> {
        check(picked <= total && total <= WINDOW, "Invalid Action history")?;
        Ok(Self {
            picked,
            skipped: total.saturating_sub(picked),
            estimated_pick_percent: estimate(picked, total).filter(|_| total >= MIN_OBSERVATIONS),
        })
    }

    pub(super) fn label(self) -> String {
        let total = self.picked.saturating_add(self.skipped);
        if total == 0 {
            return String::new();
        }
        let estimate = self
            .estimated_pick_percent
            .map_or_else(String::new, |value| {
                format!(" · Estimated pick rate {value}%")
            });
        format!(
            "Picked {} of {total} times in this thread{estimate}\n",
            self.picked
        )
    }
}

fn estimate(picked: u8, total: u8) -> Option<u8> {
    let denominator = u16::from(total).saturating_add(2);
    let numerator = u16::from(picked).saturating_add(1).saturating_mul(100);
    numerator
        .saturating_add(denominator / 2)
        .checked_div(denominator)
        .and_then(|value| u8::try_from(value).ok())
}

fn origin(scope: &Scope) -> Result<[u8; 32]> {
    let fields = (
        scope.thread,
        scope.last_message,
        &scope.root,
        &scope.provider,
    );
    Ok(*blake3::hash(&serde_json::to_vec(&fields)?).as_bytes())
}

impl Context {
    pub(super) fn new(scope: &Scope, choice: &Choice, consult: bool) -> Result<Self> {
        let fields = (
            &scope.root,
            &scope.provider,
            &choice.action,
            choice.revision,
            consult,
        );
        Ok(Self {
            group: *blake3::hash(&serde_json::to_vec(&fields)?).as_bytes(),
            origin: origin(scope)?,
        })
    }

    pub(super) fn history(&self, db: &Connection, thread: i64) -> Result<PickHistory> {
        let (picked, total) = db.query_row(
            "SELECT coalesce(sum(picked),0),count(*) FROM brain_choices
             WHERE thread=? AND bucket=?",
            params![thread, self.group],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        PickHistory::new(picked, total)
    }

    pub(super) fn record(&self, store: &Store, scope: &Scope, picked: bool) -> Result<()> {
        if self.origin != origin(scope)? {
            return Ok(());
        }
        store.write(|db| {
            db.execute(
                "INSERT INTO brain_choices(thread,bucket,picked) VALUES(?,?,?)",
                params![scope.thread, self.group, picked],
            )?;
            db.execute(
                "DELETE FROM brain_choices WHERE id IN (
                    SELECT id FROM brain_choices WHERE thread=? ORDER BY id DESC LIMIT -1 OFFSET ?
                )",
                params![scope.thread, WINDOW],
            )?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimate_waits_for_five_and_keeps_both_outcomes_possible() -> Result<()> {
        assert!(PickHistory::new(2, 1).is_err());
        assert!(PickHistory::new(1, 65).is_err());
        assert_eq!(PickHistory::new(4, 4)?.estimated_pick_percent, None);
        assert_eq!(PickHistory::new(4, 5)?.estimated_pick_percent, Some(71));
        assert_eq!(PickHistory::new(0, 64)?.estimated_pick_percent, Some(2));
        assert_eq!(PickHistory::new(64, 64)?.estimated_pick_percent, Some(98));
        assert_eq!(PickHistory::new(0, 0)?.label(), "");
        Ok(())
    }

    #[test]
    fn scope_separates_revisions_and_profiles_and_rejects_stale_feedback() -> Result<()> {
        let mut scope = Scope {
            thread: 1,
            root: "/project".into(),
            provider: "Alpha".into(),
            id: "one".into(),
            last_message: 3,
            review: None,
            failures: crate::FailedCounts::default(),
        };
        let mut choice = Choice {
            action: "count-lines".into(),
            revision: 2,
            text: "count lines in a.txt".into(),
            number: 1,
        };
        let first = Context::new(&scope, &choice, false)?;
        choice.text = "count lines in other.txt".into();
        scope.id = "two".into();
        scope.last_message = 5;
        let recent = Context::new(&scope, &choice, false)?;
        assert_eq!(first.group, recent.group);
        assert_ne!(first.origin, recent.origin);
        assert_ne!(first.group, Context::new(&scope, &choice, true)?.group);
        choice.revision = 3;
        assert_ne!(first.group, Context::new(&scope, &choice, false)?.group);
        choice.revision = 2;
        scope.provider = "Beta".into();
        assert_ne!(first.group, Context::new(&scope, &choice, false)?.group);
        scope.provider = "Alpha".into();
        scope.root = "/other".into();
        assert_ne!(first.group, Context::new(&scope, &choice, false)?.group);
        Ok(())
    }
}
