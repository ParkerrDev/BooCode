//! What `BooCode` itself did in a thread, kept with the thread: an Action
//! answered without a model, an Action or skill was learned or changed, or a
//! self-improvement run looked at a reply. Written only after it happened.
use crate::{Brain, Result, Store};
use rusqlite::params;
use serde::Serialize;
use serde_json::Value;

/// Events one thread shows, the newest kept.
const SHOWN: u32 = 1024;
const TITLE: usize = 120;
const DETAIL: usize = 16_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Kind {
    ActionRan,
    ActionLearned,
    ActionChanged,
    Improvement,
    SkillCreated,
    SkillChanged,
    SkillUndone,
}

impl Kind {
    const ALL: [(Self, &'static str); 7] = [
        (Self::ActionRan, "action-ran"),
        (Self::ActionLearned, "action-learned"),
        (Self::ActionChanged, "action-changed"),
        (Self::Improvement, "improvement"),
        (Self::SkillCreated, "skill-created"),
        (Self::SkillChanged, "skill-changed"),
        (Self::SkillUndone, "skill-undone"),
    ];

    fn name(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(kind, _)| *kind == self)
            .map_or("improvement", |(_, name)| name)
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, name)| *name == text)
            .map(|(kind, _)| *kind)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Happened {
    pub id: i64,
    /// The last message when it happened. The row stands below it.
    pub after: Option<i64>,
    pub kind: Kind,
    pub title: String,
    pub detail: String,
    /// Unix seconds.
    pub at: i64,
}

fn cut(text: &str, limit: usize) -> &str {
    text.get(..text.floor_char_boundary(limit)).unwrap_or(text)
}

impl Store {
    /// Keep one event below the thread's last message.
    pub(crate) fn tell(&self, thread: i64, kind: Kind, title: &str, detail: &str) -> Result<()> {
        self.change(
            "INSERT INTO thread_events(thread,message,kind,title,detail)
             VALUES(?1,(SELECT max(id) FROM messages WHERE thread=?1),?2,?3,?4)",
            params![
                thread,
                kind.name(),
                cut(title.trim(), TITLE),
                cut(detail.trim(), DETAIL)
            ],
        )?;
        Ok(())
    }

    /// Everything `BooCode` did in a thread, oldest first.
    /// # Errors
    /// Returns storage errors.
    pub fn story(&self, thread: i64) -> Result<Vec<Happened>> {
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT id,message,kind,title,detail,at FROM thread_events WHERE thread=?1
             ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![thread, SHOWN], |r| {
            Ok((
                r.get::<_, String>(2)?,
                Happened {
                    id: r.get(0)?,
                    after: r.get(1)?,
                    kind: Kind::Improvement,
                    title: r.get(3)?,
                    detail: r.get(4)?,
                    at: r.get(5)?,
                },
            ))
        })?;
        let mut found = Vec::new();
        for row in rows {
            let (name, event) = row?;
            // A newer version may write kinds this one does not know.
            if let Some(kind) = Kind::parse(&name) {
                found.push(Happened { kind, ..event });
            }
        }
        found.reverse();
        Ok(found)
    }

    /// Note a finished engine request that ran or changed something.
    pub(crate) fn tell_brain(&self, thread: i64, action: &Brain, data: &Value, report: &str) {
        let name = data
            .get("action")
            .or_else(|| data.get("name"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        let active = data.get("status").and_then(Value::as_str) == Some("active");
        let (kind, title) = match action {
            Brain::Run(_) => (Kind::ActionRan, format!("Ran Action {name}")),
            Brain::Pick(_, number) if *number > 0 => {
                (Kind::ActionRan, format!("Ran Action {name}"))
            }
            Brain::Observe(..) | Brain::ObserveMatching(..) | Brain::ObserveTotal(..) => {
                (Kind::ActionLearned, learned(name, active))
            }
            Brain::Undo(revision) => (
                Kind::ActionChanged,
                format!("Undid learned revision {revision}"),
            ),
            Brain::Correct(revision) => (
                Kind::ActionChanged,
                format!("Corrected learned revision {revision}"),
            ),
            Brain::Forget(revision) => (
                Kind::ActionChanged,
                format!("Forgot learned revision {revision}"),
            ),
            Brain::Import(..) => (Kind::ActionChanged, format!("Imported {name}")),
            _ => return,
        };
        // It already happened, so a missing note must not turn it into a failure.
        let _kept = self.tell(thread, kind, &title, report);
    }

    /// Note a self-improvement run that ended with an error.
    pub(crate) fn tell_stopped(&self, thread: i64, error: &crate::Error) {
        let title = "Self-improvement run stopped";
        let _kept = self.tell(thread, Kind::Improvement, title, &error.to_string());
    }

    /// Note an example taken from a reply. `review` is true when a
    /// self-improvement run took it on its own.
    pub(crate) fn tell_lesson(&self, thread: i64, (name, data): (&str, &Value), review: bool) {
        let active = data.get("status").and_then(Value::as_str) == Some("active");
        if review {
            let _kept = self.tell(
                thread,
                Kind::Improvement,
                "Self-improvement run checked this reply",
                &format!("It verified the reply as an example for {name}."),
            );
        }
        let detail = if active {
            "Matching requests can now run on this computer without a model."
        } else {
            "It needs another example with different inputs before it can run."
        };
        let _kept = self.tell(thread, Kind::ActionLearned, &learned(name, active), detail);
    }
}

fn learned(name: &str, active: bool) -> String {
    if active {
        format!("Learned Action {name}")
    } else {
        format!("Verified an example for Action {name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn events_stay_with_the_thread_in_order() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().join("app"))?;
        let thread = store.thread(1, "Codex", None)?;
        let ran = json!({"action":"count-lines","revision":3,"text":"12"});
        store.tell_brain(
            thread,
            &Brain::Run("count lines".into()),
            &ran,
            "count lines\n12",
        );
        store.tell_brain(thread, &Brain::Stats, &json!({}), "read only");
        let lesson = json!({"status":"active"});
        store.tell_lesson(thread, ("name-branch", &lesson), true);
        let told: Vec<_> = store
            .story(thread)?
            .into_iter()
            .map(|e| (e.kind, e.title))
            .collect();
        assert_eq!(
            told,
            [
                (Kind::ActionRan, "Ran Action count-lines".to_owned()),
                (
                    Kind::Improvement,
                    "Self-improvement run checked this reply".to_owned()
                ),
                (Kind::ActionLearned, "Learned Action name-branch".to_owned()),
            ]
        );
        store.delete_thread(thread)?;
        assert_eq!(store.story(thread)?, []);
        Ok(())
    }
}
