//! Learn only from a completed reply. A review is local, one-use and bound to
//! the route that produced it. No prompt can grant permission to learn.
use super::{
    Brain, Result, Scope, Store, check, invalid, learning_policy, naming, params, reduction, string,
};
use crate::{DeliveryTarget, run::Request};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

const REVIEW: &str = "Review the latest unedited reply in Actions first.";
const PAUSED: &str = "Learning stopped. Check the answer and Action history before retrying.";
const LIMIT: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Teach {
    Once(i64),
    Restart(i64, u64),
    UntilReady(i64),
    Stop,
    Status,
}

impl Teach {
    /// Parse a local decision. An old button or command cannot approve a later reply.
    /// # Errors
    /// Requires an explicit assistant message number for either kind of approval.
    pub fn parse(parts: &[&str]) -> Result<Self> {
        match parts {
            ["status"] => Ok(Self::Status),
            ["stop"] => Ok(Self::Stop),
            ["restart", message, revision] => {
                let message = message
                    .parse::<i64>()
                    .ok()
                    .filter(|v| *v > 0)
                    .ok_or_else(|| invalid(REVIEW))?;
                let revision = revision
                    .parse::<u64>()
                    .ok()
                    .filter(|v| *v >= naming::BASE)
                    .ok_or_else(|| invalid(REVIEW))?;
                Ok(Self::Restart(message, revision))
            }
            [mode @ ("once" | "until-ready"), raw] => {
                let id = raw
                    .parse()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| invalid(REVIEW))?;
                Ok(if *mode == "once" {
                    Self::Once(id)
                } else {
                    Self::UntilReady(id)
                })
            }
            _ => Err(invalid(
                "Choose status, once MESSAGE, until-ready MESSAGE, restart MESSAGE REVISION or stop",
            )),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Example {
    pub message: i64,
    pub request: String,
    pub answer: String,
    pub action: String,
    #[serde(skip)]
    operation: Option<Brain>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<naming::Proposal>,
}

impl Example {
    fn check_approval(&self, choice: Teach) -> Result<()> {
        learning_policy()?;
        if let Teach::Restart(_, revision) = choice {
            check(
                self.format
                    .as_ref()
                    .is_some_and(|p| p.conflict && p.revision == revision),
                REVIEW,
            )?;
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
pub struct CountLesson {
    pub thread: i64,
    pub root: String,
    pub provider: String,
    pub example: Option<Example>,
    pub learning: Option<String>,
    pub remaining: u8,
    pub notice: String,
    pub stopped: bool,
}

struct Record {
    action: String,
    revision: i64,
    remaining: u8,
    notice: String,
}

impl CountLesson {
    pub(super) fn summary(&self) -> String {
        let mut lines = vec![format!("{} · {}", self.provider, self.root)];
        if !self.notice.is_empty() {
            lines.push(self.notice.clone());
        }
        if let Some(name) = &self.learning {
            lines.push(format!(
                "Learning {name} here · {} checks left",
                self.remaining
            ));
            lines.push("/brain teach stop --consent".into());
        }
        if let Some(item) = &self.example {
            lines.push(format!("{} → {}", item.request, item.answer));
            if let Some(format) = &item.format {
                lines.push(format.description.clone());
                if format.conflict {
                    lines.push(format!(
                        "Different rule. Replace it with /brain teach restart {} {} --consent",
                        item.message, format.revision
                    ));
                    return lines.join("\n");
                }
            }
            lines.push(format!("/brain teach once {} --consent", item.message));
            lines.push(format!(
                "/brain teach until-ready {} --consent",
                item.message
            ));
        } else if self.notice.is_empty() {
            lines.push("Learning is off. No new Action to review.".into());
        }
        lines.join("\n")
    }
}

fn route(target: &DeliveryTarget) -> Result<[u8; 32]> {
    match target {
        DeliveryTarget::Bound { route, .. } => Ok(*route),
        DeliveryTarget::Legacy(_) => Err(invalid(REVIEW)),
    }
}

pub(super) fn unquote(text: &str) -> &str {
    let text = text.trim();
    let text = text
        .strip_prefix("**")
        .and_then(|v| v.strip_suffix("**"))
        .unwrap_or(text);
    text.strip_prefix('`')
        .and_then(|v| v.strip_suffix('`'))
        .unwrap_or(text)
}

fn number(text: &str) -> bool {
    let s = text.trim();
    (1..=8).contains(&s.len()) && s.bytes().all(|v| v.is_ascii_digit())
}

impl Store {
    pub(crate) fn record_count(
        db: &Connection,
        request: &Request,
        message: i64,
        text: &str,
    ) -> Result<Option<i64>> {
        let Some(watch) = &request.watch else {
            return Ok(None);
        };
        let naming = naming::may_review(&watch.prompt, unquote(text));
        if request.profile.command == "bs"
            || request.files.is_some()
            || (!naming && !super::may_observe(&watch.prompt))
        {
            return Ok(None);
        }
        let thread = request.thread;
        let rows = db.execute(
            "INSERT INTO count_evidence(message,prompt,root,provider)
             SELECT ?1,id,?2,?3 FROM messages WHERE thread=?4 AND role='user' AND body=?5
             AND id=(SELECT max(id) FROM messages WHERE thread=?4 AND role='user')
             AND NOT EXISTS(SELECT 1 FROM message_citations WHERE message=messages.id)",
            params![
                message,
                request.roots.first(),
                request.profile.name,
                thread,
                watch.prompt
            ],
        )?;
        // Keep the prompt link for manual review even when a turn carried
        // a GitHub alert. Only plain, single-folder replies can teach here.
        if rows != 1
            || request.delegated
            || request.roots.len() != 1
            || watch.inbox.is_some()
            || (!naming && !number(text))
        {
            return Ok(None);
        }
        let project = Self::stored_thread(db, thread)?.project;
        let key = route(&DeliveryTarget::new(
            db,
            thread,
            project,
            &request.profile,
            &request.roots,
        )?)?;
        db.execute(
            "INSERT OR REPLACE INTO count_reviews(thread,message,route) VALUES(?,?,?)",
            params![thread, message, key],
        )?;
        let ready: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM count_learning WHERE thread=? AND remaining>0)",
            [thread],
            |r| r.get(0),
        )?;
        Ok(ready.then_some(message))
    }

    fn review_example(db: &Connection, scope: &Scope, key: &[u8; 32]) -> Result<Option<Example>> {
        let row: Option<(String, String)> = db
            .query_row(
                "SELECT q.body,a.body FROM count_reviews c JOIN count_evidence e USING(message)
             JOIN messages a ON a.id=c.message JOIN messages q ON q.id=e.prompt
             WHERE c.thread=?1 AND c.message=?2 AND c.route=?3 AND e.request IS NULL
             AND e.root=?4 AND e.provider=?5 AND q.thread=?1 AND a.thread=?1
             AND a.role='assistant' AND q.role='user'
             AND NOT EXISTS(SELECT 1 FROM message_versions WHERE message IN (q.id,a.id))",
                params![
                    scope.thread,
                    scope.last_message,
                    key,
                    scope.root,
                    scope.provider
                ],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((asked, reply)) = row else {
            return Ok(None);
        };
        if let Some(intent) = naming::parse(&asked) {
            let answer = unquote(&reply);
            let proposal = naming::preview(db, scope, &intent, answer)?;
            return Ok(Some(Example {
                message: scope.last_message,
                request: intent.request,
                answer: answer.into(),
                action: intent.action,
                operation: None,
                format: Some(proposal),
            }));
        }
        let operation = reduction::observation(&asked).ok_or_else(|| invalid(REVIEW))?;
        let task = operation.teaching()?.ok_or_else(|| invalid(REVIEW))?;
        Ok(Some(Example {
            message: scope.last_message,
            request: task.prompt(),
            action: task.name(),
            answer: reply.trim().into(),
            operation: Some(operation),
            format: None,
        }))
    }

    fn learning_record(db: &Connection, thread: i64, key: &[u8; 32]) -> Result<Option<Record>> {
        Ok(db.query_row(
            "SELECT action,revision,remaining,notice FROM count_learning WHERE thread=? AND route=?",
            params![thread, key],
            |r| {
                Ok(Record {
                    action: r.get(0)?,
                    revision: r.get(1)?,
                    remaining: r.get(2)?,
                    notice: r.get(3)?,
                })
            },
        ).optional()?)
    }

    /// Preview what the local engine would receive. This does not read the example files.
    /// # Errors
    /// Requires a known thread and a verified project folder.
    pub fn count_lesson(&self, thread: i64) -> Result<CountLesson> {
        let scope = self.count_scope(thread, false)?;
        let key = route(&self.delivery_target(thread, &scope.provider)?)?;
        let db = self.db()?;
        let record = Self::learning_record(&db, thread, &key)?;
        let remaining = record.as_ref().map_or(0, |r| r.remaining);
        Ok(CountLesson {
            thread,
            example: Self::review_example(&db, &scope, &key)?,
            root: scope.root,
            provider: scope.provider,
            learning: record
                .as_ref()
                .filter(|_| remaining > 0)
                .map(|r| r.action.clone()),
            remaining,
            stopped: record.as_ref().is_some_and(|r| r.notice == PAUSED),
            notice: record.map_or_default(|r| r.notice),
        })
    }

    pub(super) fn stop_learning(&self, thread: i64) -> Result<()> {
        self.change("DELETE FROM count_learning WHERE thread=?", [thread])?;
        Ok(())
    }

    /// Approve one specific reply or continue for matching replies in this conversation.
    /// # Errors
    /// Rejects missing consent, changed evidence, a failed recount or an unverified engine.
    pub fn teach_count(&self, thread: i64, choice: Teach, consent: bool) -> Result<CountLesson> {
        check(consent, "Review the Action and add --consent")?;
        match choice {
            Teach::Once(id) | Teach::UntilReady(id) | Teach::Restart(id, _) => {
                let _guard = self.lock(thread)?;
                self.teach_example(thread, id, Some(choice))?;
            }
            Teach::Stop => self.stop_learning(thread)?,
            Teach::Status => (),
        }
        self.count_lesson(thread)
    }

    pub(super) fn check_learning(&self, db: &Connection, scope: &Scope) -> Result<()> {
        let Some(expected) = scope.review else {
            return Ok(());
        };
        let target = self.delivery_in(db, scope.thread, Some(&scope.provider))?;
        check(route(&target)? == expected, REVIEW)?;
        let project = Self::stored_thread(db, scope.thread)?.project;
        crate::folder::verify_root(db, project, &scope.root)?;
        check(
            Self::learning_record(db, scope.thread, &expected)?.is_some(),
            "Learning stopped",
        )
    }

    // Called only from run_prepared while it still holds the thread lock.
    pub(crate) fn learn_after_reply(&self, thread: i64, message: i64) -> Result<()> {
        self.teach_example(thread, message, None)
    }

    fn teach_example(&self, thread: i64, message: i64, approval: Option<Teach>) -> Result<()> {
        let mut scope = self.brain_scope(thread)?;
        let key = route(&self.delivery_target(thread, &scope.provider)?)?;
        let db = self.db()?;
        check(scope.last_message == message, REVIEW)?;
        let example = Self::review_example(&db, &scope, &key)?.ok_or_else(|| invalid(REVIEW))?;
        scope.review = Some(key);
        let replace = matches!(approval, Some(Teach::Restart(..)));
        let remaining = if let Some(choice) = approval {
            example.check_approval(choice)?;
            self.change(
                "INSERT OR REPLACE INTO count_learning(thread,route,action,revision,remaining,notice)
                 VALUES(?,?,?,0,0,?)",
                params![thread, key, example.action, PAUSED],
            )?;
            if matches!(choice, Teach::UntilReady(_)) {
                LIMIT
            } else {
                0
            }
        } else {
            let Some(record) = Self::learning_record(&db, thread, &key)? else {
                return self.stop_learning(thread);
            };
            if record.action != example.action || record.remaining == 0 {
                return Ok(());
            }
            // Spend the grant before any RPC. After an interrupted request, never
            // retry it silently or let the next reply rearm learning.
            let held = self.change(
                "UPDATE count_learning SET remaining=0,notice=? WHERE thread=? AND route=?",
                params![PAUSED, thread, key],
            )?;
            if held == 0 {
                return Ok(());
            }
            learning_policy()?;
            if let Some(format) = &example.format {
                check(
                    i64::try_from(format.revision).ok() == Some(record.revision),
                    "Name format changed. Review its history.",
                )?;
            } else {
                self.check_candidate(&scope, &record)?;
            }
            record.remaining.saturating_sub(1)
        };
        let reply = match &example.operation {
            Some(op) => self.brain_in(&scope, op)?,
            None => naming::learn(self, &scope, &example, replace)?,
        };
        check(
            string(&reply, "action")? == example.action,
            "Unexpected Action returned",
        )?;
        self.write(|db| Self::save_lesson(db, &scope, &reply, remaining))?;
        self.tell_lesson(thread, (&example.action, &reply), approval.is_none());
        Ok(())
    }

    fn save_lesson(
        db: &Connection,
        scope: &Scope,
        reply: &serde_json::Value,
        remaining: u8,
    ) -> Result<()> {
        let ready = string(reply, "status")? == "active";
        let revision = reply
            .get("revision")
            .and_then(serde_json::Value::as_i64)
            .ok_or_else(|| invalid("Missing Action revision"))?;
        let remaining = if ready { 0 } else { remaining };
        let notice = if ready {
            "Ready to run locally."
        } else if remaining > 0 {
            "Try different inputs to finish learning."
        } else {
            "Example saved. Verify another example with different inputs."
        };
        db.execute(
            "UPDATE count_learning SET revision=?,remaining=?,notice=? WHERE thread=? AND route=?",
            params![revision, remaining, notice, scope.thread, scope.review],
        )?;
        Ok(())
    }

    fn check_candidate(&self, scope: &Scope, record: &Record) -> Result<()> {
        let rows = self.brain_in(scope, &Brain::Actions)?;
        check(
            rows.get("actions")
                .and_then(serde_json::Value::as_array)
                .is_some_and(|list| {
                    list.iter().take(4096).any(|row| {
                        row.get("action").and_then(serde_json::Value::as_str)
                            == Some(record.action.as_str())
                            && row.get("revision").and_then(serde_json::Value::as_i64)
                                == Some(record.revision)
                            && row.get("status").and_then(serde_json::Value::as_str)
                                == Some("candidate")
                    })
                }),
            "Action changed. Review its history.",
        )
    }
}
