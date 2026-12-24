//! Turn an explicitly selected exchange into a reviewable project skill.
mod model;
mod review;

use super::{Brain, Result, Scope, Store, check, invalid, learning_policy, string};
use crate::story::Kind;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const STALE: &str = "The reply, project or skill changed. Review the latest version.";

#[derive(Debug, Clone)]
pub enum Op {
    Status,
    Propose(i64, Option<(String, u64)>),
    Approve(String),
    Discard(String),
    Use(String, u64),
    Undo(String, u64),
}

fn number(s: &str) -> Result<u64> {
    s.parse()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| invalid("Choose a positive revision"))
}

fn reply(s: &str) -> Result<i64> {
    i64::try_from(number(s)?).map_err(|_| invalid("Choose a reply"))
}

fn valid_name(s: &str) -> bool {
    (1..=96).contains(&s.len())
        && !s.starts_with('.')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

impl Op {
    /// Parse a local skill command. Names use the leaf after `skill/`.
    /// # Errors
    /// Rejects unknown commands and incomplete arguments.
    pub fn parse(parts: &[&str]) -> Result<Self> {
        match parts {
            [] | ["status"] => Ok(Self::Status),
            ["propose", id] => Ok(Self::Propose(reply(id)?, None)),
            ["propose", id, name, rev] if valid_name(name) => Ok(Self::Propose(
                reply(id)?,
                Some(((*name).into(), number(rev)?)),
            )),
            ["use", name, rev] if valid_name(name) => Ok(Self::Use((*name).into(), number(rev)?)),
            ["undo", name, rev] if valid_name(name) => Ok(Self::Undo((*name).into(), number(rev)?)),
            [op @ ("approve" | "discard"), ticket]
                if ticket.len() == 24 && ticket.bytes().all(|c| c.is_ascii_hexdigit()) =>
            {
                Ok(if *op == "approve" {
                    Self::Approve((*ticket).into())
                } else {
                    Self::Discard((*ticket).into())
                })
            }
            _ => Err(invalid(
                "Choose status, propose, approve, discard, use or undo. See /brain help.",
            )),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Skill {
    pub name: String,
    pub revision: u64,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Source {
    pub reply: i64,
    pub prompt: String,
    pub answer: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Proposal {
    pub name: String,
    pub content: String,
    pub previous: Option<Skill>,
    pub model: String,
    pub calls: u8,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Review {
    pub ticket: String,
    pub change: Proposal,
    pub current: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Page {
    pub root: String,
    pub source: Option<Source>,
    pub pending: Option<Review>,
    pub active: Vec<Skill>,
    pub draft: Option<String>,
    pub notice: String,
}

impl Page {
    #[must_use]
    pub fn summary(&self) -> String {
        if let Some(text) = &self.draft {
            return text.clone();
        }
        let mut lines = vec![self.notice.clone()];
        if let Some(source) = &self.source {
            lines.push(format!(
                "Reply {} · /brain skill propose {} --consent",
                source.reply, source.reply
            ));
        }
        if let Some(p) = &self.pending {
            let ticket = &p.ticket;
            if p.current {
                if let Some(prev) = &p.change.previous {
                    lines.push(format!("Current · {}\n{}", prev.name, prev.content));
                    if p.change.calls > 1 {
                        lines.push(
                            "Rebuilt from the latest exchange. Check for missing rules.".into(),
                        );
                    }
                }
                lines.push(format!(
                    "Proposed · {}\n{}\n/brain skill approve {ticket} --consent",
                    p.change.name, p.change.content
                ));
            } else {
                lines.push(STALE.into());
            }
            lines.push(format!("/brain skill discard {ticket} --consent"));
        }
        for item in self.active.iter().take(8) {
            lines.push(format!(
                "{} · revision {} · /brain skill use {} {} --consent",
                item.name, item.revision, item.name, item.revision
            ));
        }
        lines.join("\n")
    }
}

fn parse_skill(row: &Value) -> Result<Skill> {
    let name = string(row, "name")?
        .strip_prefix("skill/")
        .filter(|s| valid_name(s))
        .ok_or_else(|| invalid("Invalid project skill"))?;
    let revision = row
        .get("revision")
        .and_then(Value::as_u64)
        .filter(|v| *v > 0)
        .ok_or_else(|| invalid("Missing skill revision"))?;
    let content = string(row, "content")?;
    check(
        !content.trim().is_empty() && content.len() <= 8192,
        "Invalid skill contents",
    )?;
    Ok(Skill {
        name: name.into(),
        revision,
        content: content.into(),
    })
}

impl Store {
    /// A local model reviewed the latest reply and wrote a skill to approve.
    fn tell_proposal(&self, scope: &Scope) -> Result<()> {
        if let Some(review) = review::pending(&self.db()?, scope, None)? {
            let change = &review.change;
            let verb = if change.previous.is_some() {
                "change"
            } else {
                "create"
            };
            let title = format!(
                "Self-improvement run proposed to {verb} skill {}",
                change.name
            );
            let _kept = self.tell(scope.thread, Kind::Improvement, &title, &change.content);
        }
        Ok(())
    }

    fn skills_for(&self, scope: &Scope, name: &str) -> Result<Vec<Skill>> {
        let data = self.brain_in(scope, &Brain::Skills(name.into()))?;
        let rows = data
            .get("skills")
            .and_then(Value::as_array)
            .ok_or_else(|| invalid("Cannot read project skills"))?;
        rows.iter().take(8).map(parse_skill).collect()
    }

    fn current_skill(&self, scope: &Scope, name: &str) -> Result<Option<Skill>> {
        check(valid_name(name), "Invalid skill name")?;
        Ok(self
            .skills_for(scope, name)?
            .into_iter()
            .find(|s| s.name == name))
    }

    fn checked_skill(&self, scope: &Scope, name: &str, rev: u64) -> Result<Skill> {
        self.current_skill(scope, name)?
            .filter(|s| s.revision == rev)
            .ok_or_else(|| invalid(STALE))
    }

    /// Review, update or insert a skill without dispatching a provider turn.
    /// # Errors
    /// Rejects missing consent, stale inputs and unavailable local services.
    pub fn project_skills(&self, thread: i64, op: &Op, consent: bool) -> Result<Page> {
        check(consent, "Review the skill request and add --consent")?;
        let _guard = (!matches!(op, Op::Propose(..)))
            .then(|| self.lock(thread))
            .transpose()?;
        let scope = self.brain_scope(thread)?;
        let mut draft = None;
        let notice = match op {
            Op::Status => "Project skills".into(),
            Op::Propose(id, previous) => {
                learning_policy()?;
                self.propose_skill(&scope, *id, previous.as_ref())?;
                self.tell_proposal(&scope)?;
                "Review this proposal before saving.".into()
            }
            Op::Approve(ticket) => {
                learning_policy()?;
                self.approve_skill(&scope, ticket)?
            }
            Op::Discard(ticket) => {
                self.discard_skill(thread, ticket)?;
                "Proposal discarded.".into()
            }
            Op::Use(name, rev) => {
                let skill = self.checked_skill(&scope, name, *rev)?;
                draft = Some(format!(
                    "Project skill · {}\n{}\n\n",
                    skill.name, skill.content
                ));
                "Review the draft before sending.".into()
            }
            Op::Undo(name, rev) => {
                self.checked_skill(&scope, name, *rev)?;
                let data = self.brain_in(&scope, &Brain::Undo(*rev))?;
                check(
                    data.get("undone").and_then(Value::as_u64) == Some(*rev),
                    STALE,
                )?;
                let title = format!("Rolled back skill {name}");
                let detail = format!("Undid revision {rev}.");
                let _kept = self.tell(thread, Kind::SkillUndone, &title, &detail);
                format!("Undid {name} revision {rev}.")
            }
        };
        self.skill_page(&scope, draft, notice)
    }
}
