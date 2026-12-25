//! A conversation, read from the store and turned into what the stream draws.
use super::steps;
use crate::model::{Entry, Step};
use anyhow::Result;
use omarchycode::{
    Endpoint, Message, Permission, Reach, Store, Thread, Transfer, TransferState, Turn, names,
};
use std::collections::BTreeMap;

/// Pages one pane holds. Older ones are read again when they are needed.
pub const MOST: usize = 24;

/// Tool calls of turns that are over, which never change.
#[derive(Default)]
pub struct Calls(BTreeMap<(i64, String), Vec<Step>>);

impl Calls {
    fn of(&mut self, store: &Store, thread: i64, turn: &str) -> Vec<Step> {
        let key = (thread, turn.to_owned());
        if let Some(known) = self.0.get(&key) {
            return known.clone();
        }
        let calls = store.reply_calls(thread, turn).unwrap_or_default();
        let steps = steps::steps(&calls);
        if self.0.len() >= 2048 {
            self.0.pop_first();
        }
        self.0.insert(key, steps.clone());
        steps
    }
}

/// A thread as it was when it was read.
pub struct Leaf {
    pub thread: Thread,
    pub turn: Turn,
    pub entries: Vec<Entry>,
    /// Where each page began, the newest first. Reading on needs the last.
    pub cursors: Vec<i64>,
    /// There is something before what is here.
    pub older: bool,
    pub pages: usize,
    /// The last message of the person, unless it was not read.
    pub last_prompt: Option<i64>,
    pub reach: Reach,
    pub context: Option<f32>,
    pub permission: Option<Permission>,
}

pub fn read(store: &Store, id: i64, pages: usize, calls: &mut Calls) -> Result<Leaf> {
    let turn = store.inspect(id)?;
    let thread = store.thread_by_id(id)?;
    let mut blocks: Vec<Vec<Entry>> = Vec::new();
    let mut cursors = Vec::new();
    let mut before = None;
    let mut last_prompt = None;
    for _ in 0..pages.clamp(1, MOST) {
        let (messages, older) = store.desktop_page(id, before)?;
        let transfers = store.transfers(id, before)?;
        if before.is_none() {
            let prompt = messages.iter().rev().find(|m| m.role == "user");
            last_prompt = prompt.map(|m| m.id);
        }
        let mut entries = Vec::new();
        for message in messages {
            let transfer = transfers.get(&message.id);
            said(&mut entries, message, |turn| calls.of(store, id, turn));
            entries.extend(transfer.map(|t| Entry::Handoff(handoff(t))));
        }
        blocks.push(entries);
        before = older;
        let Some(cursor) = older else { break };
        cursors.push(cursor);
    }
    let entries: Vec<Entry> = blocks.iter().rev().flatten().cloned().collect();
    Ok(Leaf {
        pages: blocks.len(),
        older: before.is_some(),
        permission: store.permission(id)?,
        reach: store.thread_reach(id)?,
        context: context(store, id),
        turn,
        thread,
        entries,
        cursors,
        last_prompt,
    })
}

fn said(entries: &mut Vec<Entry>, message: Message, calls: impl FnOnce(&str) -> Vec<Step>) {
    let id = message.id;
    if message.role == "user" {
        let files = message.attachments.iter().map(|f| f.name.clone());
        entries.push(Entry::Said {
            id,
            files: files.collect(),
            body: message.body,
        });
        return;
    }
    if let Some(work) = message.work.filter(|w| w.tools > 0) {
        let steps = calls(&work.turn);
        if !steps.is_empty() {
            entries.push(Entry::Steps {
                id,
                steps,
                open: false,
            });
        }
    }
    entries.push(if message.role == "error" {
        Entry::Notice {
            bad: message.body != "Stopped",
            words: message.body,
        }
    } else {
        Entry::Reply {
            id,
            body: message.body,
        }
    });
}

/// The share of the model's window that the conversation takes.
fn context(store: &Store, id: i64) -> Option<f32> {
    let metrics = store.thread_metrics(id).ok()?;
    let held = metrics.replies.values().rev().find_map(|r| r.context)?;
    let window = metrics.replies.values().rev().find_map(|r| r.window)?;
    let percent = held.saturating_mul(1000).checked_div(window)?;
    let percent = u16::try_from(percent).unwrap_or(u16::MAX);
    Some((f32::from(percent) / 1000.0).min(1.0))
}

/// Every model the shared context covers, then the one it went to.
pub fn handoff(t: &Transfer) -> String {
    let name = |end: &Endpoint| {
        end.model
            .as_deref()
            .map_or_else(|| end.provider.clone(), names::model_name)
    };
    let to = name(&t.to);
    // Two accounts on one model read apart by their names.
    let mut from = t.from.iter();
    let clash = from.any(|e| name(e) == to && e.provider != t.to.provider);
    let label = |end: &Endpoint| {
        if clash {
            end.provider.clone()
        } else {
            name(end)
        }
    };
    let from: Vec<String> = t.from.iter().take(8).map(label).collect();
    let state = match t.state {
        TransferState::Pending => " (pending)",
        TransferState::Failed => " (failed)",
        _ => "",
    };
    format!("{} → {}{state}", from.join(", "), label(&t.to))
}

/// Keeps what the person opened when a conversation is read again.
pub fn keep_open(old: &[Entry], new: &mut [Entry]) {
    let mut open: BTreeMap<i64, (bool, Vec<bool>)> = BTreeMap::new();
    for entry in old {
        if let Entry::Steps { id, steps, open: o } = entry {
            open.insert(*id, (*o, steps.iter().map(|s| s.open).collect()));
        }
    }
    for entry in new {
        if let Entry::Steps { id, steps, open: o } = entry
            && let Some((was, each)) = open.get(id)
        {
            *o = *was;
            for (step, was) in steps.iter_mut().zip(each) {
                step.open = *was;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;
    use std::sync::atomic::AtomicBool;

    fn moves(store: &Store, id: i64) -> Result<Vec<String>> {
        let leaf = read(store, id, 1, &mut Calls::default())?;
        let rows = leaf.entries.into_iter().filter_map(|e| match e {
            Entry::Handoff(words) => Some(words),
            _ => None,
        });
        Ok(rows.collect())
    }

    #[test]
    fn a_handoff_reads_as_t3s_row_between_the_messages() -> Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::write(
            dir.path().join("providers.json"),
            r#"[{"name":"Echo","command":"cat"},{"name":"Other","command":"cat"},
               {"name":"Missing","command":"/omarchycode/invalid"}]"#,
        )?;
        let store = Store::at(dir.path())?;
        let id = store.thread(1, "Echo", None)?;
        let quiet = AtomicBool::new(false);
        store.run(id, "first", &quiet, |_| {})?;
        let branch = store.handoff(id, "Echo", "Other", (None, None))?;
        let leaf = read(&store, branch, 1, &mut Calls::default())?;
        let kinds: Vec<_> = leaf
            .entries
            .iter()
            .map(|e| match e {
                Entry::Said { body, .. } => format!("said {body}"),
                Entry::Reply { body, .. } => format!("reply {}", body.trim()),
                Entry::Handoff(words) => words.clone(),
                _ => "other".to_owned(),
            })
            .collect();
        assert_eq!(
            kinds,
            ["said first", "reply first", "Echo → Other (pending)"]
        );
        assert_eq!(moves(&store, id)?.len(), 0);
        store.handoff(branch, "Other", "Missing", (None, None))?;
        assert!(store.run(branch, "next", &quiet, |_| {}).is_err());
        assert_eq!(moves(&store, branch)?, ["Echo → Missing (failed)"]);
        // It also says why it failed.
        let leaf = read(&store, branch, 1, &mut Calls::default())?;
        let last = leaf.entries.last().context("notice")?;
        assert!(matches!(last, Entry::Notice { bad: true, .. }));
        let told = |e: &&Entry| matches!(e, Entry::Notice { .. });
        assert_eq!(leaf.entries.iter().filter(told).count(), 1);
        // A second move after Other answered covers both providers' prompts.
        let next = store.handoff(id, "Echo", "Other", (None, None))?;
        store.run(next, "second", &quiet, |_| {})?;
        let last = store.handoff(next, "Other", "Missing", (None, None))?;
        assert!(store.run(last, "third", &quiet, |_| {}).is_err());
        assert_eq!(
            moves(&store, last)?,
            ["Echo → Other", "Echo, Other → Missing (failed)"]
        );
        Ok(())
    }

    #[test]
    fn opened_calls_stay_open_when_the_thread_is_read_again() {
        let entry = |open, inner| Entry::Steps {
            id: 5,
            steps: vec![Step {
                open: inner,
                ..Step::default()
            }],
            open,
        };
        let mut new = [entry(false, false)];
        keep_open(&[entry(true, true)], &mut new);
        assert!(
            matches!(&new, [Entry::Steps { open: true, steps, .. }] if steps.iter().all(|s| s.open))
        );
    }
}
