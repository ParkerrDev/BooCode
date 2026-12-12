use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::cmp::Reverse;

const LIMIT: usize = 1_048_576;

fn field<'a>(message: &'a Value, name: &str) -> Option<&'a str> {
    message.get(name).and_then(Value::as_str)
}

fn absent(message: &Value, name: &str) -> bool {
    message.get(name).is_none_or(Value::is_null)
}

fn state(messages: &[Value]) -> &'static str {
    let Some((first, rest)) = messages.split_first() else {
        return "waiting";
    };
    if field(first, "role") != Some("user") || absent(first, "id") {
        return "waiting";
    }
    let last = rest.last().unwrap_or(first);
    match field(last, "status") {
        Some("cancelled" | "error" | "finished_with_error") => "done",
        Some("finished_successfully" | "finished_partial_completion")
            if field(last, "role") == Some("assistant")
                && last.get("end") == Some(&Value::Bool(true)) =>
        {
            "done"
        }
        _ => "answering",
    }
}

fn is_answer(item: &Value) -> bool {
    field(item, "role") == Some("assistant")
        && (absent(item, "recipient") || field(item, "recipient") == Some("all"))
        && matches!(field(item, "ct"), Some("text" | "multimodal_text"))
        && (field(item, "ch") == Some("final")
            || (absent(item, "ch") && item.get("end") == Some(&Value::Bool(true))))
}

fn hidden(c: char) -> bool {
    ('\u{e200}'..='\u{e2ff}').contains(&c)
}

fn clean(text: &str) -> String {
    let mut result = String::new();
    let mut pending = String::new();
    let mut start: Option<usize> = None;
    for (index, c) in text.chars().enumerate() {
        if start.is_some_and(|at| index > at.saturating_add(401)) || c == '\u{e200}' {
            result.push_str(&pending);
            pending.clear();
            start = None;
        }
        if c == '\u{e200}' {
            start = Some(index);
        } else if c == '\u{e201}' {
            pending.clear();
            start = None;
        } else if !hidden(c) {
            if start.is_some() {
                pending.push(c);
            } else {
                result.push(c);
            }
        }
    }
    result.push_str(&pending);
    result
}

fn list<'a>(item: &'a Value, name: &str) -> Result<&'a [Value]> {
    if absent(item, name) {
        return Ok(&[]);
    }
    item.get(name)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .context("Expected a list")
}

fn content(item: &Value) -> Result<String> {
    let mut text: String = list(item, "parts")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let refs = list(item, "refs")?;
    ensure!(refs.len() <= 256, "Too many citations");
    let mut replacements = Vec::new();
    for reference in refs {
        ensure!(reference.is_object(), "Invalid citation");
        let matched = field(reference, "matched").unwrap_or_default();
        if matched.chars().any(hidden) {
            let alt = field(reference, "alt").unwrap_or_default();
            ensure!(alt.chars().count() <= 4096, "Citation is too long");
            replacements.push((matched, alt));
        }
    }
    replacements.sort_by_cached_key(|(matched, _)| Reverse(matched.chars().count()));
    for (matched, alt) in replacements {
        let growth = alt
            .len()
            .saturating_sub(matched.len())
            .saturating_mul(text.matches(matched).count());
        ensure!(
            text.len().saturating_add(growth) <= LIMIT,
            "Citation expansion is too long"
        );
        text = text.replace(matched, alt);
    }
    Ok(clean(&text))
}

pub fn normalize(payload: &str) -> Result<Value> {
    let messages: Vec<Value> = serde_json::from_str(payload).context("Invalid turn data")?;
    ensure!(
        messages.len() <= 2048 && messages.iter().all(Value::is_object),
        "Invalid turn data"
    );
    let state = state(&messages);
    let mut answer = String::new();
    if state == "done" {
        for item in messages.iter().skip(1).filter(|item| is_answer(item)) {
            let text = content(item)?;
            let reply = text.trim();
            if reply.is_empty() {
                continue;
            }
            if !answer.is_empty() {
                answer.push_str("\n\n");
            }
            ensure!(
                answer.len().saturating_add(reply.len()) <= LIMIT,
                "Answer exceeds 1 MiB"
            );
            answer.push_str(reply);
        }
    }
    Ok(json!({"state":state,"answer":answer}))
}
