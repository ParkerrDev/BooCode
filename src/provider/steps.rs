//! Reads the list an agent keeps with its own tool, from each harness.
use crate::{
    Output, Tool,
    tasks::{State, Step},
};
use serde_json::Value;
use std::collections::BTreeMap;

const MOST: usize = 100;

fn state(word: &str) -> State {
    match word {
        "completed" => State::Done,
        "in_progress" | "inProgress" => State::Doing,
        _ => State::Todo,
    }
}

fn text<'a>(from: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| from.get(*key)?.as_str())
}

/// A whole list, as Codex, `OpenCode`, Grok and Claude's older tool send it.
pub(super) fn whole(items: Option<&Value>, emit: &mut impl FnMut(Output<'_>)) {
    let steps: Vec<Step> = items
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MOST)
        .filter_map(|item| {
            let word = text(item, &["status"])?;
            (word != "cancelled").then_some(())?;
            Some(Step {
                title: text(item, &["content", "step"])?.to_owned(),
                state: state(word),
            })
        })
        .collect();
    if !steps.is_empty() {
        emit(Output::Plan(&steps));
    }
}

/// The tools a list is kept with. Their calls are not work to show.
fn bookkeeping(name: &str) -> bool {
    matches!(
        name,
        "TodoWrite"
            | "TodoRead"
            | "TaskCreate"
            | "TaskUpdate"
            | "TaskList"
            | "TaskGet"
            | "todowrite"
            | "todoread"
    )
}

/// `OpenCode`'s tool, with its list. Says whether this was one.
pub(super) fn opencode(tool: &Tool, part: &Value, emit: &mut impl FnMut(Output<'_>)) -> bool {
    if !bookkeeping(&tool.name) {
        return false;
    }
    whole(part.pointer("/state/input/todos"), emit);
    true
}

/// Claude Code's list. It names new steps first and numbers them after, so
/// the whole of it is put together here.
#[derive(Default)]
pub(super) struct Claude {
    list: Vec<(String, Step)>,
    /// Calls that wait for their number, and the ones without a row.
    asked: BTreeMap<String, Option<String>>,
}

impl Claude {
    /// Take one part of a message. Says whether it was about the list.
    pub fn take(
        &mut self,
        role: &str,
        (part, event): (&Value, &Value),
        emit: &mut impl FnMut(Output<'_>),
    ) -> bool {
        // A subagent keeps its own list.
        if event
            .get("parent_tool_use_id")
            .is_some_and(|v| !v.is_null())
        {
            return false;
        }
        match (role, text(part, &["type"])) {
            ("assistant", Some("tool_use")) => self.called(part, emit),
            ("user", Some("tool_result")) => self.answered(part, event, emit),
            _ => false,
        }
    }

    fn called(&mut self, part: &Value, emit: &mut impl FnMut(Output<'_>)) -> bool {
        let (Some(name), Some(id)) = (text(part, &["name"]), text(part, &["id"])) else {
            return false;
        };
        if !bookkeeping(name) || self.asked.len() >= 4096 {
            return false;
        }
        let input = part.get("input").unwrap_or(&Value::Null);
        let subject = text(input, &["subject"]).map(str::to_owned);
        self.asked
            .insert(id.into(), subject.filter(|_| name == "TaskCreate"));
        match name {
            "TodoWrite" => whole(input.get("todos"), emit),
            "TaskUpdate" if self.update(input) => self.tell(emit),
            _ => (),
        }
        true
    }

    fn answered(&mut self, part: &Value, event: &Value, emit: &mut impl FnMut(Output<'_>)) -> bool {
        let Some(asked) = text(part, &["tool_use_id"]).and_then(|id| self.asked.remove(id)) else {
            return false;
        };
        let made = event.pointer("/tool_use_result/task");
        if let Some(title) = asked
            && let Some(id) = made.and_then(|task| text(task, &["id"]))
            && self.list.len() < MOST
        {
            let state = State::Todo;
            self.list.push((id.into(), Step { title, state }));
            self.tell(emit);
        }
        true
    }

    fn update(&mut self, input: &Value) -> bool {
        let Some(id) = text(input, &["taskId"]) else {
            return false;
        };
        let Some(at) = self.list.iter().position(|(known, _)| known == id) else {
            return false;
        };
        let word = text(input, &["status"]);
        if word == Some("deleted") {
            self.list.remove(at);
            return true;
        }
        let Some((_, step)) = self.list.get_mut(at) else {
            return false;
        };
        if let Some(word) = word {
            step.state = state(word);
        }
        if let Some(title) = text(input, &["subject"]) {
            title.clone_into(&mut step.title);
        }
        true
    }

    fn tell(&self, emit: &mut impl FnMut(Output<'_>)) {
        let steps: Vec<Step> = self.list.iter().map(|(_, step)| step.clone()).collect();
        emit(Output::Plan(&steps));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn heard(plans: &mut Vec<String>, event: Output<'_>) {
        if let Output::Plan(steps) = event {
            let line = steps
                .iter()
                .map(|s| format!("{} {}", s.title, s.state.word()));
            plans.push(line.collect::<Vec<_>>().join(", "));
        }
    }

    #[test]
    fn claude_steps_get_their_numbers_from_the_answers() {
        let mut claude = Claude::default();
        let mut plans = Vec::new();
        let call = |id: &str, name: &str, input: Value| json!({"type": "tool_use", "id": id, "name": name, "input": input});
        let answer = |id: &str| json!({"type": "tool_result", "tool_use_id": id});
        let mut take = |role: &str, part: Value, event: Value| {
            claude.take(role, (&part, &event), &mut |e| heard(&mut plans, e))
        };
        let none = Value::Null;
        for (id, number, subject) in [("a", "1", "Read"), ("b", "2", "Fix")] {
            let made = call(id, "TaskCreate", json!({"subject": subject}));
            assert!(take("assistant", made, none.clone()));
            let event = json!({"tool_use_result": {"task": {"id": number}}});
            assert!(take("user", answer(id), event));
        }
        let start = json!({"taskId": "1", "status": "in_progress"});
        assert!(take(
            "assistant",
            call("c", "TaskUpdate", start),
            none.clone()
        ));
        assert!(take("user", answer("c"), none.clone()));
        let gone = json!({"taskId": "2", "status": "deleted"});
        take("assistant", call("d", "TaskUpdate", gone), none.clone());
        assert!(!take("assistant", call("e", "Bash", json!({})), none));
        assert!(!take("user", answer("e"), json!({})));
        let theirs = json!({"parent_tool_use_id": "x"});
        let list = json!({"todos": [{"content": "Theirs", "status": "pending"}]});
        assert!(!take("assistant", call("f", "TodoWrite", list), theirs));
        assert_eq!(
            plans,
            [
                "Read todo",
                "Read todo, Fix todo",
                "Read doing, Fix todo",
                "Read doing"
            ]
        );
    }

    #[test]
    fn whole_lists_read_the_same_from_every_harness() {
        let mut plans = Vec::new();
        let mut take = |items: Value| whole(Some(&items), &mut |e| heard(&mut plans, e));
        take(json!([{"step": "A", "status": "inProgress"}, {"step": "B", "status": "pending"}]));
        take(
            json!([{"content": "A", "status": "completed"}, {"content": "C", "status": "cancelled"}]),
        );
        take(json!([]));
        assert_eq!(plans, ["A doing, B todo", "A done"]);
    }
}
