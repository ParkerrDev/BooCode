//! Render captures of the context handoff row, T3 Code's `HandoffRow`.

use super::{conversation, dialogue, fixture};
use crate::Studio;
use anyhow::{Context, Result};
use omarchycode::{Endpoint, Message, PromptModel, Shared, Transfer, TransferState};
use rune::Runtime;

fn end(provider: &str, model: Option<&str>) -> Endpoint {
    Endpoint {
        provider: provider.into(),
        model: model.map(Into::into),
    }
}

fn prompt(provider: &str, model: &str, effort: &str) -> PromptModel {
    PromptModel {
        provider: provider.into(),
        model: Some(model.into()),
        effort: Some(effort.into()),
    }
}

/// The handoff the timeline sample shows: GPT-5.4 on Codex to Sonnet 4.6.
pub fn sample_transfer(from: &str, to: &str) -> Transfer {
    Transfer {
        sender: from.into(),
        from: vec![end(from, Some("gpt-5.4"))],
        to: end(to, Some("claude-sonnet-4-6")),
        state: TransferState::Answered,
        shared: Some(Shared {
            messages: 2,
            bytes: 912,
            files: 0,
        }),
        attempts: 1,
    }
}

fn message(id: i64, role: &str, body: &str) -> Message {
    Message {
        id,
        role: role.into(),
        body: body.into(),
        attachments: Vec::new(),
        citations: Vec::new(),
        work: None,
        organization: false,
        edited: false,
        can_redo: false,
        version: 0,
    }
}

fn settle(rt: &mut Runtime<Studio>) {
    rt.frame(0.);
    rt.frame(0.05);
}

/// Codex answers, the thread moves to Claude, a prompt goes to a bigger
/// Claude model, then a second move to `OpenCode` waits for the next send.
fn moved(rt: &mut Runtime<Studio>) -> Result<i64> {
    let id = rt.state.active.target.thread.context("Sample thread")?;
    rt.update(move |s, tx| {
        s.active.provider = "OpenCode".into();
        if let Some(thread) = s.data.overview.threads.iter_mut().find(|t| t.id == id) {
            thread.provider = "OpenCode".into();
            thread.model = None;
        }
        if let Some(h) = s.data.histories.get_mut(&id) {
            h.messages = dialogue();
            h.messages.push(message(5, "user", "Run the split pane test on the larger model."));
            h.messages.push(message(6, "assistant", "The split pane test passes. Both panes reopen with their own draft, cursor and selection."));
            h.transfers.insert(2, sample_transfer("Codex", "Claude"));
            let pending = Transfer {
                sender: "Claude".into(),
                from: vec![end("Claude", Some("claude-opus-4-6"))],
                to: end("OpenCode", None),
                state: TransferState::Pending,
                shared: None,
                attempts: 0,
            };
            h.transfers.insert(6, pending);
            h.prompts.insert(1, prompt("Codex", "gpt-5.4", "high"));
            h.prompts.insert(3, prompt("Claude", "claude-sonnet-4-6", "high"));
            h.prompts.insert(5, prompt("Claude", "claude-opus-4-6", "high"));
        }
        tx.settle();
    });
    settle(rt);
    Ok(id)
}

/// The next send carried the context to `OpenCode`, so the row names every
/// model whose prompts it shared, as T3's committed row does.
fn sent(rt: &mut Runtime<Studio>, id: i64) {
    rt.update(move |s, tx| {
        if let Some(h) = s.data.histories.get_mut(&id) {
            h.messages.push(message(7, "user", "Summarize what changed for the release notes."));
            h.messages.push(message(8, "assistant", "Panes now reopen with their own draft, cursor and selection, and a regression test covers split panes."));
            let row = Transfer {
                sender: "Claude".into(),
                from: vec![
                    end("Codex", Some("gpt-5.4")),
                    end("Claude", Some("claude-sonnet-4-6")),
                    end("Claude", Some("claude-opus-4-6")),
                ],
                to: end("OpenCode", None),
                state: TransferState::Answered,
                shared: Some(Shared {
                    messages: 6,
                    bytes: 2_410,
                    files: 1,
                }),
                attempts: 2,
            };
            h.transfers.insert(6, row);
        }
        tx.settle();
    });
    settle(rt);
}

/// The send that carried the context failed, so the row turns red.
fn failed(rt: &mut Runtime<Studio>, id: i64) {
    rt.update(move |s, tx| {
        s.active.provider = "Claude".into();
        if let Some(h) = s.data.histories.get_mut(&id) {
            h.messages.truncate(3);
            h.messages.push(message(
                4,
                "error",
                "Claude Code is signed out. Sign in from Settings, Providers, then send again.",
            ));
            h.transfers.clear();
            let mut row = sample_transfer("Codex", "Claude");
            row.state = TransferState::Failed;
            h.transfers.insert(2, row);
        }
        tx.settle();
    });
    settle(rt);
}

pub fn handoff_samples(
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    let dir = tempfile::tempdir()?;
    fixture(&dir, "black")?;
    let mut rt = conversation(&dir, (980., 820.))?;
    let id = moved(&mut rt)?;
    for key in ["handoff-2-label", "handoff-6-label", "model-switch-5"] {
        anyhow::ensure!(rt.find(key).is_some(), "Missing {key}");
    }
    capture(&mut rt, "handoff", 980, 820)?;
    sent(&mut rt, id);
    anyhow::ensure!(rt.find("handoff-6-from-2").is_some(), "Missing a source");
    capture(&mut rt, "handoff-sent", 980, 820)?;
    failed(&mut rt, id);
    anyhow::ensure!(rt.find("handoff-6").is_none(), "Stale pending row");
    capture(&mut rt, "handoff-failed", 980, 820)
}
