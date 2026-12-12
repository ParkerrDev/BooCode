//! Collects the shim's own list calls, following pagination.

use serde_json::{Map, Value, json};

use crate::cache::{LIST_METHODS, items_key};

/// Most pages followed per list.
const MAX_PAGES: u32 = 64;
/// Most items kept per list.
const MAX_ITEMS: usize = 100_000;

/// What to do after a list response.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Ask for the page at this cursor.
    Page(String),
    /// This list is settled.
    Done,
}

#[derive(Debug, Default)]
enum State {
    #[default]
    Open,
    Settled(Value),
    Skipped,
}

#[derive(Debug, Default)]
struct Slot {
    head: Option<Map<String, Value>>,
    items: Vec<Value>,
    pages: u32,
    state: State,
}

/// Results of the four list calls as they come in.
#[derive(Debug)]
pub struct Collector {
    slots: Vec<Slot>,
}

impl Default for Collector {
    fn default() -> Self {
        Self {
            slots: LIST_METHODS.iter().map(|_| Slot::default()).collect(),
        }
    }
}

impl Collector {
    /// Takes in one response to list `index`.
    pub fn on_response(&mut self, index: usize, response: &Value) -> Step {
        let (Some(slot), Some(method)) = (self.slots.get_mut(index), LIST_METHODS.get(index))
        else {
            return Step::Done;
        };
        if let Some(error) = response.get("error") {
            slot.state = State::Settled(json!({ "error": error }));
            return Step::Done;
        }
        let (Some(Value::Object(result)), Some(key)) = (response.get("result"), items_key(method))
        else {
            slot.state = State::Skipped;
            return Step::Done;
        };
        let page = result
            .get(key)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let room = MAX_ITEMS.saturating_sub(slot.items.len());
        slot.items.extend(page.iter().take(room).cloned());
        slot.pages = slot.pages.saturating_add(1);
        if slot.head.is_none() {
            slot.head = Some(result.clone());
        }
        let cursor = result.get("nextCursor").and_then(Value::as_str);
        if let Some(cursor) = cursor.filter(|_| slot.pages < MAX_PAGES) {
            return Step::Page(cursor.to_owned());
        }
        let mut whole = slot.head.take().unwrap_or_default();
        whole.remove("nextCursor");
        whole.insert(
            key.to_owned(),
            Value::Array(std::mem::take(&mut slot.items)),
        );
        slot.state = State::Settled(json!({ "result": whole }));
        Step::Done
    }

    /// Whether every list is settled or skipped.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.slots
            .iter()
            .all(|slot| !matches!(slot.state, State::Open))
    }

    /// The settled lists keyed by method. Lists still open are left out.
    #[must_use]
    pub fn into_lists(self) -> Map<String, Value> {
        let mut lists = Map::new();
        for (slot, method) in self.slots.into_iter().zip(LIST_METHODS) {
            if let State::Settled(entry) = slot.state {
                lists.insert(method.to_owned(), entry);
            }
        }
        lists
    }
}

#[cfg(test)]
mod tests {
    use super::{Collector, Step};
    use serde_json::json;

    #[test]
    fn merges_pages_and_errors() {
        let mut lists = Collector::default();
        let first = json!({"result": {"tools": [{"name": "a"}], "nextCursor": "1"}});
        assert_eq!(lists.on_response(0, &first), Step::Page("1".into()));
        assert_eq!(
            lists.on_response(0, &json!({"result": {"tools": [{"name": "b"}]}})),
            Step::Done
        );
        assert_eq!(
            lists.on_response(1, &json!({"result": {"prompts": []}})),
            Step::Done
        );
        assert_eq!(
            lists.on_response(2, &json!({"error": {"code": -32601, "message": "no"}})),
            Step::Done
        );
        assert!(!lists.is_complete());
        let map = lists.into_lists();
        assert_eq!(
            map.get("tools/list"),
            Some(&json!({"result": {"tools": [{"name": "a"}, {"name": "b"}]}}))
        );
        assert!(map.get("resources/templates/list").is_none());
        assert_eq!(map.len(), 3);
    }
}
