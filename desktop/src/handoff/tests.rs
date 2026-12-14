//! The handoff row against T3 Code's `HandoffRow` (sizes, tones, order and
//! wording), and the picker that starts, moves and cancels a handoff.

use crate::{
    Panel, Studio,
    check::{click, open},
};
use anyhow::{Context, Result, bail, ensure};
use omarchycode::{Endpoint, PromptModel, Shared, Store, Transfer, TransferState};
use rune::{Color, ElementInfo, Runtime};
use std::{sync::atomic::AtomicBool, time::Duration};

fn info(rt: &Runtime<Studio>, key: &str) -> Result<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .with_context(|| format!("no element {key}"))
}

fn text(rt: &Runtime<Studio>, key: &str) -> Result<String> {
    info(rt, key)?
        .text
        .with_context(|| format!("{key} shows no text"))
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

fn same(a: Option<Color>, b: Color) -> bool {
    a.is_some_and(|a| near(a.r, b.r) && near(a.g, b.g) && near(a.b, b.b))
}

fn end(provider: &str, model: Option<&str>) -> Endpoint {
    Endpoint {
        provider: provider.into(),
        model: model.map(Into::into),
    }
}

fn row(from: Vec<Endpoint>, to: Endpoint, state: TransferState) -> Transfer {
    let sender = from.last().map(|e| e.provider.clone()).unwrap_or_default();
    Transfer {
        sender,
        from,
        to,
        state,
        shared: None,
        attempts: 0,
    }
}

/// A Codex thread that moved to Claude, then waits to move to `OpenCode`.
fn timeline() -> Result<(tempfile::TempDir, Runtime<Studio>, i64)> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let id = store.thread(1, "Claude", None)?;
    store.save_layout(&[id])?;
    let mut rt = open(&dir, (980., 820.))?;
    rt.update(move |s, tx| {
        let Some(h) = s.data.histories.get_mut(&id) else {
            return;
        };
        h.messages = crate::samples::dialogue();
        let sent = row(
            vec![end("Codex", Some("gpt-5.4"))],
            end("Claude", Some("claude-sonnet-4-6")),
            TransferState::Answered,
        );
        h.transfers.insert(2, sent);
        let pending = row(
            vec![end("Claude", Some("claude-sonnet-4-6"))],
            end("OpenCode", None),
            TransferState::Pending,
        );
        h.transfers.insert(4, pending);
        tx.settle();
    });
    rt.frame(0.);
    Ok((dir, rt, id))
}

#[test]
fn the_row_has_t3s_sizes_tones_and_wording() -> Result<()> {
    let (_dir, mut rt, id) = timeline()?;
    let colors = rt.state.data.colors;
    // TimelineSystemDivider: py-1 around a WorkLogRow with px-0.5 py-0.5,
    // min-h-6, the icon in a 24 slot and the detail at 70%.
    let outer = info(&rt, "handoff-2")?;
    let line = info(&rt, "handoff-2-line")?;
    ensure!(
        near(outer.inset[1], 4.) && near(outer.inset[3], 4.),
        "{:?}",
        outer.inset
    );
    ensure!(line.inset.iter().all(|v| near(*v, 2.)), "{:?}", line.inset);
    ensure!(line.rect[3] >= 24., "row {} tall", line.rect[3]);
    ensure!(near(info(&rt, "handoff-2-detail")?.opacity, 0.7));
    let label = info(&rt, "handoff-2-label")?;
    ensure!(label.text.as_deref() == Some("Context handoff"));
    let style = label.text_style.context("label style")?;
    ensure!(
        near(style.size, 14.) && near(style.weight, 400.),
        "{style:?}"
    );
    ensure!(same(label.text_color, colors.muted), "label is not muted");
    // Each endpoint: a 14 point logo and the model at medium weight in the
    // provider's color. Codex reads in the foreground, Claude in its orange.
    let codex = info(&rt, "handoff-2-from-0-name")?;
    ensure!(codex.text.as_deref() == Some("GPT-5.4"), "{:?}", codex.text);
    ensure!(near(codex.text_style.context("style")?.weight, 500.));
    ensure!(
        same(codex.text_color, colors.text),
        "Codex is not foreground"
    );
    let claude = info(&rt, "handoff-2-to-name")?;
    ensure!(
        same(claude.text_color, Color::srgb(0x00d9_7757)),
        "Claude is not orange"
    );
    ensure!(
        info(&rt, "handoff-2-to")?
            .label
            .as_deref()
            .is_some_and(|l| l.starts_with("Claude · "))
    );
    // Pending reads "pending", and says what the next send will share.
    ensure!(text(&rt, "handoff-4-label")? == "Context handoff pending");
    let told = info(&rt, "handoff-4-label")?.label.unwrap_or_default();
    ensure!(
        told.contains("Your next send shares up to 32 recent messages"),
        "{told}"
    );
    ensure!(text(&rt, "handoff-4-to-name")? == "OpenCode");
    failed_and_sent(&mut rt, id)
}

/// A failed send turns the icon and label red. A sent row names every model
/// the context covered, comma separated, and how much it shared.
fn failed_and_sent(rt: &mut Runtime<Studio>, id: i64) -> Result<()> {
    let colors = rt.state.data.colors;
    rt.update(move |s, tx| {
        let Some(h) = s.data.histories.get_mut(&id) else {
            return;
        };
        if let Some(t) = h.transfers.get_mut(&2) {
            t.state = TransferState::Failed;
        }
        if let Some(t) = h.transfers.get_mut(&4) {
            t.state = TransferState::Answered;
            t.from.insert(0, end("Codex", Some("gpt-5.4")));
            t.attempts = 2;
            t.shared = Some(Shared {
                messages: 4,
                bytes: 2_100,
                files: 1,
            });
        }
        tx.settle();
    });
    rt.frame(0.);
    ensure!(
        same(info(rt, "handoff-2-label")?.text_color, colors.error),
        "failed is not red"
    );
    ensure!(text(rt, "handoff-2-label")? == "Context handoff");
    ensure!(text(rt, "handoff-4-label")? == "Context handoff");
    let names = [
        text(rt, "handoff-4-from-0-name")?,
        text(rt, "handoff-4-from-1-name")?,
    ];
    ensure!(names[0] == "GPT-5.4" && names[1] != names[0], "{names:?}");
    let commas = rt
        .elements()
        .iter()
        .filter(|e| e.text.as_deref() == Some(","))
        .count();
    ensure!(commas == 1, "{commas} commas between two sources");
    let told = info(rt, "handoff-4-label")?.label.unwrap_or_default();
    ensure!(
        told.ends_with(
            "Shared 4 recent messages (3 KiB) and 1 file with OpenCode after 1 failed send."
        ),
        "{told}"
    );
    Ok(())
}

#[test]
fn a_pending_row_shows_only_toward_an_enabled_provider_and_notes_model_switches() -> Result<()> {
    let (_dir, mut rt, id) = timeline()?;
    rt.update(move |s, tx| {
        s.data.overview.providers.retain(|p| p.name != "OpenCode");
        if let Some(h) = s.data.histories.get_mut(&id) {
            let prompt = |model: &str| PromptModel {
                provider: "Claude".into(),
                model: Some(model.into()),
                effort: None,
            };
            h.prompts.insert(1, prompt("claude-sonnet-4-6"));
            h.prompts.insert(3, prompt("claude-opus-4-6"));
        }
        tx.settle();
    });
    rt.frame(0.);
    ensure!(
        rt.find("handoff-4").is_none(),
        "pending row toward a disabled provider"
    );
    ensure!(rt.find("handoff-2").is_some());
    let note = text(&rt, "model-switch-3")?;
    ensure!(note.contains(" → ") && !note.contains("Claude"), "{note}");
    Ok(())
}

/// Handle worker events as they arrive until `done`, without sleeping.
fn settle(rt: &mut Runtime<Studio>, done: impl Fn(&Studio) -> bool) -> Result<()> {
    for _ in 0..64 {
        let idle = !rt.state.pending.write && rt.state.pending.read == crate::RequestState::Idle;
        if idle && done(&rt.state) {
            return Ok(());
        }
        let worker = rt.state.worker.as_ref().context("no worker")?;
        let event = worker.events.recv_timeout(Duration::from_secs(30))?;
        rt.update(move |s, tx| {
            s.receive(event, tx);
            tx.settle();
        });
        rt.frame(0.);
    }
    bail!("The desktop never settled. {:?}", rt.state.note)
}

fn pick(rt: &mut Runtime<Studio>, provider: &str) -> Result<String> {
    rt.update(|s, tx| {
        s.show(Panel::Picker, tx);
        tx.settle();
    });
    rt.frame(0.);
    let tab = info(rt, &format!("tab-{provider}"))?;
    click(rt, &format!("tab-{provider}"))?;
    click(rt, &format!("choose-{provider}"))?;
    let apply = text(rt, "apply-pick")
        .or_else(|_| info(rt, "apply-pick").map(|e| e.label.unwrap_or_default()))?;
    click(rt, "apply-pick")?;
    Ok(format!("{} / {apply}", tab.label.unwrap_or_default()))
}

fn pending_to(s: &Studio) -> Option<String> {
    s.pending_handoff().map(|t| t.to.provider.clone())
}

#[test]
fn the_picker_starts_moves_and_cancels_a_handoff_as_t3s_composer_does() -> Result<()> {
    let dir = tempfile::tempdir()?;
    std::fs::write(
        dir.path().join("providers.json"),
        r#"[{"name":"Echo","command":"cat"},{"name":"Count","command":"wc","args":["-w"]},
           {"name":"Words","command":"wc","args":["-w"]}]"#,
    )?;
    let store = Store::at(dir.path())?;
    let origin = store.thread(1, "Echo", None)?;
    store.run(origin, "first", &AtomicBool::new(false), |_| {})?;
    store.save_layout(&[origin])?;
    let mut rt = open(&dir, (1120., 820.))?;
    rt.state.worker = Some(crate::worker::Worker::new(
        store.clone(),
        std::sync::Arc::new(|| {}),
    ));
    let said = pick(&mut rt, "Count")?;
    ensure!(
        said == "Hand off to Count on a new branch / Hand off",
        "{said}"
    );
    settle(&mut rt, |s| pending_to(s).as_deref() == Some("Count"))?;
    let branch = rt.state.active.target.thread.context("branch")?;
    ensure!(branch != origin && store.thread_by_id(origin)?.provider == "Echo");
    let last = store.messages(branch)?.last().context("reply")?.id;
    ensure!(text(&rt, &format!("handoff-{last}-label"))? == "Context handoff pending");
    // Before a send, another provider moves the same row.
    let said = pick(&mut rt, "Words")?;
    ensure!(said == "Hand off to Words / Hand off", "{said}");
    settle(&mut rt, |s| pending_to(s).as_deref() == Some("Words"))?;
    ensure!(rt.state.active.target.thread == Some(branch));
    ensure!(text(&rt, &format!("handoff-{last}-to-name"))? == "Words");
    // Back to the provider it came from, the row goes away.
    let said = pick(&mut rt, "Echo")?;
    ensure!(said == "Return to Echo / Done", "{said}");
    settle(&mut rt, |s| {
        s.active.provider == "Echo" && pending_to(s).is_none()
    })?;
    ensure!(
        rt.find(&format!("handoff-{last}")).is_none(),
        "row still shown"
    );
    ensure!(store.thread_by_id(branch)?.provider == "Echo");
    sent_on_the_branch(&mut rt, &store, branch, last)
}

/// A send carries the context, and the row says what it shared.
fn sent_on_the_branch(
    rt: &mut Runtime<Studio>,
    store: &Store,
    branch: i64,
    last: i64,
) -> Result<()> {
    pick(rt, "Count")?;
    settle(rt, |s| pending_to(s).as_deref() == Some("Count"))?;
    store.run(branch, "second", &AtomicBool::new(false), |_| {})?;
    rt.update(|s, _| s.refresh());
    let key = format!("handoff-{last}-label");
    settle(rt, |s| {
        s.data.histories.get(&branch).is_some_and(|h| {
            h.transfers
                .get(&last)
                .is_some_and(|t| t.state == TransferState::Answered)
        })
    })?;
    rt.frame(0.);
    ensure!(text(rt, &key)? == "Context handoff");
    let told = info(rt, &key)?.label.unwrap_or_default();
    ensure!(
        told.ends_with("Shared 2 recent messages (1 KiB) with Count."),
        "{told}"
    );
    ensure!(text(rt, &format!("handoff-{last}-from-0-name"))? == "Echo");
    Ok(())
}
