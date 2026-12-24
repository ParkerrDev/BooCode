//! Learn short text transformations. Programs can only emit a name.
mod history;
mod program;
mod reuse;
#[cfg(test)]
mod tests;

use super::{ActionMatch, Result, Scope, Store, Value, check, invalid, json, params};
use program::{Model, Request};
use rusqlite::Connection;
use serde::Serialize;

pub(super) use history::{BASE, catalog, inspect};
pub(super) use program::{NAMES, parse, request};
pub(super) use reuse::{choices, execute, named, preview_text};

#[derive(Debug, Serialize)]
pub struct Proposal {
    pub revision: u64,
    pub description: String,
    pub conflict: bool,
}

fn context(db: &Connection, project: i64, root: &str) -> Result<String> {
    crate::folder::verify_root(db, project, root)?;
    Ok(db.query_row(
        "SELECT identity FROM folder_identities WHERE project=? AND path=?",
        params![project, root],
        |r| r.get(0),
    )?)
}

fn space(db: &Connection, scope: &Scope) -> Result<history::Space> {
    let project = Store::stored_thread(db, scope.thread)?.project;
    let roots = Store::context_roots(db, project, scope.thread)?;
    check(
        roots.len() == 1 && roots.first() == Some(&scope.root),
        "Select one project folder first",
    )?;
    history::Space::open(db, project, &scope.root)
}

pub(super) fn preview(
    db: &Connection,
    scope: &Scope,
    intent: &ActionMatch,
    answer: &str,
) -> Result<Proposal> {
    let here = space(db, scope)?;
    let current = here.latest(db, &intent.action)?;
    let sample = Request::from_intent(intent)?;
    let (model, conflict) = match current.model.with(&sample, answer) {
        Ok(next) => (next, false),
        Err(_) => (Model::default().with(&sample, answer)?, true),
    };
    Ok(Proposal {
        revision: current.revision,
        description: model.description(),
        conflict,
    })
}

pub(super) fn may_review(text: &str, answer: &str) -> bool {
    let Some(intent) = parse(text) else {
        return false;
    };
    Request::from_intent(&intent).is_ok_and(|s| Model::default().with(&s, answer).is_ok())
}

fn consume(db: &Connection, scope: &Scope, message: i64) -> Result<()> {
    let used = db.execute(
        "UPDATE count_evidence SET request=? WHERE message=? AND request IS NULL
         AND NOT EXISTS(SELECT 1 FROM message_versions WHERE message IN(count_evidence.message,count_evidence.prompt))
         AND message=(SELECT max(id) FROM messages WHERE thread=?)",
        params![scope.id, message, scope.thread],
    )?;
    check(used == 1, "Use a new, unedited example")
}

pub(super) fn learn(
    store: &Store,
    scope: &Scope,
    example: &super::learning::Example,
    replace: bool,
) -> Result<Value> {
    let intent = parse(&example.request).ok_or_else(|| invalid("Missing name request"))?;
    let proposal = example
        .format
        .as_ref()
        .ok_or_else(|| invalid("Review the name format"))?;
    check(
        replace == proposal.conflict,
        "Review the conflict before replacing this format",
    )?;
    store.write(|db| {
        store.check_learning(db, scope)?;
        let here = space(db, scope)?;
        let mut record = here.latest(db, &intent.action)?;
        check(
            record.revision == proposal.revision,
            "Name format changed. Review the latest example.",
        )?;
        let sample = Request::from_intent(&intent)?;
        let base = if replace {
            Model::default()
        } else {
            record.model.clone()
        };
        let next = base.with(&sample, &example.answer)?;
        consume(db, scope, example.message)?;
        if next.examples() != base.examples() {
            record.parent = record.revision;
            record.model = next;
            record.revision = here.save(db, &record, &scope.provider)?;
        }
        Ok(record.detail())
    })
}
