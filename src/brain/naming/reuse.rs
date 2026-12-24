use super::{
    ActionMatch, BASE, Request, Result, Scope, Store, Value, check, history, invalid, json, parse,
    program, space,
};
use crate::{Brain, brain::menu::Choice};

pub(in crate::brain) fn choices(store: &Store, scope: &Scope, input: &str) -> Result<Vec<Choice>> {
    let db = store.db()?;
    let here = space(&db, scope)?;
    let mut list = Vec::new();
    for name in program::NAMES {
        let record = here.latest(&db, name)?;
        if record.model.status() == "active"
            && let Some((sample, text)) = Request::candidate(name, input)
            && record.model.render(&sample).is_ok()
        {
            list.push(Choice {
                action: name.into(),
                text,
                revision: record.revision,
                number: list.len().saturating_add(1),
            });
        }
    }
    Ok(list)
}

pub(in crate::brain) fn preview_text(
    store: &Store,
    scope: &Scope,
    intent: &ActionMatch,
    revision: u64,
) -> Result<String> {
    let db = store.db()?;
    let row = space(&db, scope)?.latest(&db, &intent.action)?;
    check(row.revision == revision, "Review the latest name format")?;
    row.model.render(&Request::from_intent(intent)?)
}

pub(in crate::brain) fn execute(
    store: &Store,
    scope: &Scope,
    intent: &ActionMatch,
    expected: Option<u64>,
) -> Result<Value> {
    let db = store.db()?;
    let here = space(&db, scope)?;
    let row = here.latest(&db, &intent.action)?;
    check(
        expected.is_none_or(|revision| row.revision == revision),
        "Name format changed. Review the current rule.",
    )?;
    let start = std::time::Instant::now();
    let sample = Request::from_intent(intent)?;
    let text = row.model.render(&sample)?;
    let elapsed =
        u64::try_from(start.elapsed().as_nanos()).map_err(|_| invalid("Invalid duration"))?;
    store.import_prompts(std::slice::from_ref(&intent.request))?;
    check(
        here.latest(&db, &intent.action)?.revision == row.revision,
        "Name format changed. Discarded the result.",
    )?;
    Ok(
        json!({"text":text,"action":intent.action,"revision":row.revision,
        "request":intent.request,"tokens":0,"inference":0,"examples":row.model.examples(),
        "program_ns":elapsed,"status":"active"}),
    )
}

fn explain(store: &Store, scope: &Scope, intent: &ActionMatch) -> Result<Value> {
    let db = store.db()?;
    let row = space(&db, scope)?.latest(&db, &intent.action)?;
    let mut data = row.detail();
    let fields = data
        .as_object_mut()
        .ok_or_else(|| invalid("Missing name format"))?;
    fields.insert("effect".into(), json!("format this phrase locally"));
    fields.insert("reason".into(), json!(row.model.description()));
    Ok(data)
}

fn inspect(store: &Store, scope: &Scope, revision: u64) -> Result<Value> {
    let db = store.db()?;
    Ok(space(&db, scope)?.at(&db, revision)?.detail())
}

pub(in crate::brain) fn named(
    store: &Store,
    scope: &Scope,
    action: &Brain,
) -> Option<Result<Value>> {
    match action {
        Brain::Run(text) => parse(text).map(|intent| execute(store, scope, &intent, None)),
        Brain::Explain(text) => parse(text).map(|intent| explain(store, scope, &intent)),
        Brain::Inspect(n) if *n >= BASE => Some(inspect(store, scope, *n)),
        Brain::Undo(n) if *n >= BASE => Some(history::undo(store, scope, *n)),
        _ => None,
    }
}

impl ActionMatch {
    pub(in crate::brain) fn menu_inputs(&self) -> Vec<String> {
        if program::NAMES.contains(&self.action.as_str()) {
            let mut parts = vec!["name".to_owned()];
            parts.extend_from_slice(&self.inputs);
            parts
        } else {
            self.inputs.clone()
        }
    }

    /// Only complete replies that a local rule can reproduce qualify for review.
    #[must_use]
    pub fn accepts_reply(&self, reply: &str) -> bool {
        let text = reply.trim();
        if program::NAMES.contains(&self.action.as_str()) {
            super::may_review(&self.request, crate::brain::learning::unquote(text))
        } else {
            (1..=8).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
        }
    }
}
