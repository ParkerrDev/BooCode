use crate::{
    Panel, Store, Studio,
    check::{click, open},
};
use anyhow::{Context, Result};
use rune::{
    Runtime,
    render::{Gpu, Offscreen, Renderer, write_png},
};
use std::path::Path;
use tempfile::TempDir;

pub(crate) mod analysis;
pub(crate) mod beside;
mod elsewhere;
mod forge;
mod handoff;
#[cfg(test)]
mod kern_reference;
mod settings_pages;
mod threads;
mod usage;
pub mod welcome;
use handoff::sample_transfer;
#[cfg(test)]
pub(crate) use usage::sample_usage_state;

const TASKS: [(&str, &str, &str); 8] = [
    ("Claude", "Restore the last workspace", "Sonnet 4.6"),
    ("Codex", "Review keyboard shortcuts", "GPT-5.4"),
    ("OpenCode", "Trace a slow first frame", "Opus 4.6"),
    ("Codex", "Cache project thumbnails", "GPT-5.4"),
    ("Claude", "Simplify the command menu", "Sonnet 4.6"),
    ("OpenCode", "Audit sync conflicts", "Opus 4.6"),
    ("Claude", "Improve offline search", "Sonnet 4.6"),
    ("Codex", "Add release notes", "GPT-5.4"),
];

fn fixture(dir: &TempDir, theme: &str) -> Result<(Store, Vec<i64>)> {
    let store = Store::at(dir.path())?;
    let mut ids = Vec::new();
    for (i, (provider, title, _)) in TASKS.iter().enumerate().rev() {
        let id = store.thread(1, provider, None)?;
        // A thread that is still blank is discarded once it is left.
        store.rename_thread(id, title)?;
        if i < 4 {
            ids.push(id);
        }
    }
    ids.reverse();
    store.save_layout(ids.get(..1).context("Missing sample")?)?;
    store.save_settings(&omarchycode::Settings {
        theme: theme.into(),
        provider: Some("Codex".into()),
    })?;
    Ok((store, ids))
}

pub(crate) fn dialogue() -> Vec<omarchycode::Message> {
    [
        (1, "user", "Can we reopen the last workspace without losing unsent drafts?"),
        (2, "assistant", "Yes. The window already remembers its open projects, but the composer only keeps its text in memory. I’ll save each draft alongside its pane in `workspace.json`."),
        (3, "user", "Keep the cursor position too. Add a regression test for split panes."),
        (4, "assistant", "Done. Each pane now restores its **draft, cursor and selection** independently.\n\nI updated `session.rs` to save the selection with the text. Older workspaces still open with the cursor at the end of the draft.\n\n```rust\nlet mut draft = TextEdit::new(saved.text);\ndraft.set_selection(saved.anchor, saved.cursor);\n```\n\nThe regression test reopens two panes with different drafts and checks both selections."),
    ].into_iter().map(|(id,role,body)| omarchycode::Message{id,work:None,organization:false,citations:Vec::new(),attachments:Vec::new(),role:role.into(),body:body.into(),edited:false,can_redo:false,version:0}).collect()
}

fn conversation(dir: &TempDir, size: (f32, f32)) -> Result<Runtime<Studio>> {
    let mut rt = open(dir, size)?;
    let active = rt
        .state
        .active
        .target
        .thread
        .context("No sample conversation")?;
    rt.update(|s, tx| {
        let snap = &mut s.data.overview;
        for provider in snap.providers.iter_mut().take(64) {
            provider.peak = None;
            provider.usage = None;
            provider.reset = None;
            provider.valid_until = None;
            provider.usage_status = "No reading".into();
            provider.limits.clear();
            if let Some(used) = match provider.name.as_str() {
                "Codex" => Some(34.),
                "Claude" => Some(62.),
                _ => None,
            } {
                provider.peak = Some(used);
                provider.limits.push(omarchycode::ProviderLimit {
                    label: "Weekly".into(),
                    credit: false,
                    used: Some(used),
                    resets_at: Some("2026-12-16T08:00:00Z".into()),
                });
            }
        }
        if let Some(project) = snap.projects.first_mut() {
            project.name = "Harbor".into();
            let mut second = project.clone();
            second.name = "Atlas".into();
            second.id = 2;
            snap.projects.push(second);
        }
        for (i, (thread, (_, title, model))) in snap.threads.iter_mut().zip(TASKS).enumerate() {
            thread.title = title.into();
            thread.model = Some(model.into());
            if i >= 5 {
                thread.project = 2;
            }
        }
        if let Some(history) = s.data.histories.get_mut(&active) {
            history.messages = dialogue();
        }
        threads::dress(s);
        tx.settle();
    });
    rt.frame(0.);
    rt.frame(0.05);
    Ok(rt)
}

pub fn render(gpu: &Gpu, dir: &Path) -> Result<()> {
    let mut renderers = std::collections::BTreeMap::<u64, Renderer>::new();
    let mut capture =
        |rt: &mut Runtime<Studio>, name: &str, width: u32, height: u32| -> Result<()> {
            let target = Offscreen::new(&gpu.device, width, height);
            // A window and its renderer share one glyph atlas for life. Drawing a
            // window with another's renderer garbles its text and can hang the GPU.
            let renderer = renderers
                .entry(rt.state.serial)
                .or_insert_with(|| Renderer::new(&gpu.device, rune::render::OFFSCREEN_FORMAT));
            renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, rt);
            write_png(
                &dir.join(format!("{name}.png")),
                width,
                height,
                &target.read(&gpu.device),
            )?;
            Ok(())
        };
    for theme in ["vetro", "light"] {
        let root = tempfile::tempdir()?;
        let (_store, _ids) = fixture(&root, theme)?;
        let mut rt = conversation(&root, (1420., 900.))?;
        rt.frame(0.);
        capture(&mut rt, &format!("chat-{theme}"), 1420, 900)?;
    }
    for theme in ["system", "black"] {
        let root = tempfile::tempdir()?;
        let (store, ids) = fixture(&root, theme)?;
        let mut rt = conversation(&root, (1420., 900.))?;
        capture(&mut rt, &format!("chat-{theme}"), 1420, 900)?;
        if theme == "black" {
            chat_samples(&mut rt, &root, &store, &mut capture)?;
        }
        drop(rt);
        if theme == "black" {
            threads::thread_samples(&mut capture)?;
            reference_sample(&mut conversation(&root, (1420., 900.))?, &mut capture)?;
        }
        history_samples(&root, theme, &mut capture)?;
        store.save_layout(&ids)?;
        let mut panes = conversation(&root, (1420., 900.))?;
        parallel(&mut panes)?;
        capture(&mut panes, &format!("panes-{theme}"), 1420, 900)?;
        if theme == "black" {
            beside::cues(&mut panes, &mut capture)?;
        }
        drop(panes);
        if theme != "black" {
            continue;
        }
        store.save_layout(ids.get(..1).context("Missing first sample")?)?;
        page_samples(&root, &store, &mut capture)?;
    }
    Ok(())
}

fn page_samples(
    root: &TempDir,
    store: &Store,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    let mut rt = conversation(root, (1420., 900.))?;
    inspector(&mut rt);
    capture(&mut rt, "inspector", 1420, 900)?;
    click(&mut rt, "side")?;
    beside::list(&mut rt, capture)?;
    pages(&mut rt, capture)?;
    beside::samples(&mut rt, store, capture)?;
    drop(rt);
    beside::typing(&mut conversation(root, (1420., 900.))?, capture)?;
    statistics_samples(root, store, capture)?;
    let mut small = conversation(root, (680., 640.))?;
    capture(&mut small, "compact", 680, 640)?;
    crate::check::act(&mut small, crate::Action::Show(crate::Panel::Settings));
    capture(&mut small, "compact-providers", 680, 640)?;
    small.update(|s, tx| {
        s.set_section(crate::settings::Page::Access);
        s.devices.sample();
        tx.settle();
    });
    small.frame(0.);
    capture(&mut small, "compact-devices", 680, 640)?;
    attach_worker(&mut small, store);
    click(&mut small, "category-usage")?;
    click(&mut small, "usage-metric-tokens")?;
    crate::check::wait_until(&mut small, |s| s.accounts.statistics.ready())?;
    capture(&mut small, "compact-usage", 680, 640)?;
    Ok(())
}

fn chat_samples(
    rt: &mut Runtime<Studio>,
    root: &TempDir,
    store: &Store,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    crate::check::act(rt, crate::Action::Find(crate::find::Input::Open));
    rt.paste("draft");
    rt.frame(0.);
    rt.update(|s, tx| {
        s.sample_find();
        tx.settle();
    });
    rt.frame(0.);
    capture(rt, "find", 1420, 900)?;
    click(rt, "find-close")?;
    compose_samples(rt, capture)?;
    voice_samples(capture)?;
    crate::check::check_stream(|live| capture(live, "live-selection", 1420, 900))?;
    activity_sample(capture)?;
    handoff::handoff_samples(capture)?;
    forge::forge_samples(capture)?;
    settings_pages::settings_samples(capture)?;
    usage::usage_samples(capture)?;
    elsewhere::elsewhere_samples(capture)?;
    crate::check::mac_insets(rt);
    capture(rt, "mac-titlebar", 1420, 900)?;
    let path = root.path().join("workspace.json");
    std::fs::write(&path, r#"{"sidebar":true,"focus":1}"#)?;
    rt.state.active.files.push(store.stage_file(&path)?);
    rt.paste("Can we restore this workspace after an upgrade?");
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    capture(rt, "attachments", 1420, 900)?;
    timeline_sample(rt)?;
    capture(rt, "turns", 1420, 900)
}

/// The thread menu on a thread with a pull request, and a pasted thread link as a chip.
/// Nothing is copied: this runtime would write to the real clipboard.
fn reference_sample(
    rt: &mut Runtime<Studio>,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    let ids: Vec<i64> = rt
        .state
        .data
        .overview
        .threads
        .iter()
        .map(|t| t.id)
        .collect();
    let (Some(&linked), Some(&plain)) = (ids.get(1), ids.get(4)) else {
        anyhow::bail!("Missing sample threads");
    };
    rt.update(move |s, tx| {
        let threads = s.data.overview.threads.iter_mut();
        if let Some(t) = threads.take(64).find(|t| t.id == linked) {
            t.pull = Some("https://github.com/harbor/app/pull/128".into());
        }
        tx.settle();
    });
    let link = rt.state.thread_link(plain).context("Missing workspace")?;
    click(rt, "pane-1/prompt")?;
    rt.paste(format!("Compare with {link} before merging"));
    rt.frame(0.);
    click(rt, &format!("thread-more-{linked}"))?;
    for _ in 0..4 {
        rt.frame(0.04);
    }
    anyhow::ensure!(rt.find("thread-menu-reference").is_some(), "Missing menu");
    capture(rt, "thread-reference", 1420, 900)
}

fn activity_sample(
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    let dir = tempfile::tempdir()?;
    fixture(&dir, "black")?;
    let mut rt = conversation(&dir, (1420., 900.))?;
    let thread = rt.state.active.target.thread.context("Missing thread")?;
    rt.update(|s, tx| {
        if let Some(reply) = s
            .data
            .histories
            .get_mut(&thread)
            .and_then(|h| h.messages.last_mut())
        {
            reply.work = Some(omarchycode::Work {
                issues: 1,
                turn: "a".repeat(32),
                elapsed_ms: 12_700,
                tools: 4,
            });
            s.work.sample(reply.id);
        }
        tx.settle();
    });
    rt.frame(0.);
    anyhow::ensure!(rt.find("calls-4-3").is_some(), "Missing tool call");
    capture(&mut rt, "tool-calls", 1420, 900)
}

fn compose_samples(
    rt: &mut Runtime<Studio>,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    let [x, y, _, _] = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("response-4"))
        .context("Missing sample reply")?
        .rect;
    rt.pointer_down(x + 1., y + 10.);
    rt.pointer_move(x + 544., y + 10.);
    rt.frame(0.04);
    rt.pointer_up(x + 544., y + 10.);
    for _ in 0..6 {
        rt.frame(0.04);
    }
    capture(rt, "cite", 1420, 900)?;
    rt.update(|s, tx| {
        s.speech.sample_voices();
        tx.settle();
    });
    rt.frame(0.04);
    capture(rt, "read-here", 1420, 900)?;
    rt.update(|s, tx| {
        s.speech = crate::speech::State::default();
        tx.settle();
    });
    rt.frame(0.04);
    click(rt, "cite-selection")?;
    rt.frame(0.04);
    capture(rt, "quote", 1420, 900)?;
    click(rt, "quote-1-0-remove")?;
    let fresh = tempfile::tempdir()?;
    fixture(&fresh, "black")?;
    let mut sample = conversation(&fresh, (1420., 900.))?;
    sample.update(|s, tx| {
        if let Some(thread) = s.data.overview.threads.first_mut() {
            thread.title = "New thread".into();
            thread.effort = Some("high".into());
            if let Some(history) = s.data.histories.get_mut(&thread.id) {
                history.messages.clear();
            }
        }
        s.active.organizer = true;
        s.active.draft = rune::TextEdit::new(omarchycode::organize::DRAFT);
        s.active.draft.set_caret(s.active.draft.text.len());
        s.focus_editor(tx);
        tx.settle();
    });
    for _ in 0..4 {
        sample.frame(0.04);
    }
    capture(&mut sample, "organize", 1420, 900)?;
    review_sample(&mut sample)?;
    capture(&mut sample, "organize-review", 1420, 900)
}

fn review_sample(rt: &mut Runtime<Studio>) -> Result<()> {
    rt.update(|s, tx| {
        let targets = [
            ("Workspace", "Restore workspace and drafts"),
            ("Shortcuts", "Review keyboard shortcuts"),
            ("Performance", "Trace slow startup"),
            ("Performance", "Cache project thumbnails"),
            ("Shortcuts", "Simplify the command menu"),
            ("Sync", "Audit sync conflicts"),
            ("Search", "Improve offline search"),
            ("Releases", "Write release notes"),
        ];
        let plan = s
            .data
            .overview
            .threads
            .iter()
            .zip(targets)
            .skip(1)
            .map(|(t, (group, title))| omarchycode::organize::Proposal {
                project: t.project,
                id: t.id,
                before: t.title.clone(),
                previous: String::new(),
                title: title.into(),
                group: group.into(),
            })
            .collect();
        s.show(Panel::Organize, tx);
        s.library_reply(Ok(crate::library::Reply::Preview(plan)));
        tx.settle();
    });
    rt.frame(0.);
    click(rt, "sort-thread-6")?;
    rt.frame(0.05);
    Ok(())
}

fn voice_samples(
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    let folder = tempfile::tempdir()?;
    fixture(&folder, "black")?;
    let mut rt = conversation(&folder, (1420., 900.))?;
    rt.update(|s, tx| {
        s.speech.sample_voices();
        s.show(Panel::Settings, tx);
        s.set_section(crate::settings::Page::Voice);
        tx.settle();
    });
    rt.frame(0.04);
    capture(&mut rt, "voice", 1420, 900)?;
    click(&mut rt, "close-panel")?;
    let thread = rt.state.active.target.thread.context("Sample thread")?;
    let dialogue = dialogue();
    let reply = dialogue.last().context("Sample reply")?;
    rt.state.speech.sample_playback(thread, reply)?;
    rt.update(|_, tx| tx.settle());
    for _ in 0..5 {
        rt.frame(0.04);
    }
    capture(&mut rt, "read-aloud", 1420, 900)
}

fn limits_samples(
    rt: &mut Runtime<Studio>,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    rt.update(|s, tx| {
        s.data.usage = crate::limits::sample_accounts();
        tx.settle();
    });
    rt.frame(0.);
    capture(rt, "usage", 1420, 900)?;
    click(rt, "limit-Weekly-Hydronautica")?;
    capture(rt, "usage-account", 1420, 900)?;
    click(rt, "limits-use-reset")?;
    rt.update(|s, tx| {
        s.accounts.limits.sample_review("Hydronautica");
        tx.settle();
    });
    rt.frame(0.);
    capture(rt, "usage-reset", 1420, 900)?;
    click(rt, "limits-cancel")?;
    Ok(())
}

/// One sample reply's report: Codex counts reasoning and writes no cache,
/// the others write cache; `rate` dollars per unit of `scale` when priced.
fn sample_usage(
    (harness, model): (&str, &str),
    scale: u64,
    rate: Option<f64>,
) -> [omarchycode::statistics::ModelUsage; 1] {
    let codex = harness == "codex";
    let tokens = omarchycode::statistics::Tokens {
        uncached: scale.saturating_mul(4_100),
        cached: scale.saturating_mul(52_000),
        cache_write: if codex {
            0
        } else {
            scale.saturating_mul(2_600)
        },
        output: scale.saturating_mul(1_900),
        reasoning: if codex { scale.saturating_mul(700) } else { 0 },
    };
    let size = f64::from(u32::try_from(scale).unwrap_or(0));
    [omarchycode::statistics::ModelUsage {
        model: Some(model.into()),
        tokens: Some(tokens),
        cost_usd: rate.map(|r: f64| r * size * 0.06),
    }]
}

/// One deterministic month of replies as the providers would report them:
/// Codex without cost, Claude Code and `OpenCode` with it, Brainshell with nothing.
fn seed_usage(store: &Store, now: i64) -> Result<()> {
    let threads = store.snapshot()?.threads;
    let find = |name: &str| threads.iter().find(|t| t.provider == name).map(|t| t.id);
    let mut seed: u64 = 7;
    let sources = [
        ("Codex", "codex", "gpt-5.4", None),
        ("Claude", "claude", "claude-sonnet-4-6", Some(2.8)),
        (
            "OpenCode",
            "opencode",
            "anthropic/claude-opus-4-6",
            Some(11.),
        ),
    ];
    for day in 0..30_i64 {
        for (name, harness, model, rate) in sources {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let quiet = seed.wrapping_shr(61) == 0 && harness != "codex";
            let Some(thread) = find(name).filter(|_| !quiet) else {
                continue;
            };
            let scale = (seed.wrapping_shr(40) % 9).saturating_add(3);
            let rows = sample_usage((harness, model), scale, rate);
            let at = now
                .saturating_sub(day.saturating_mul(86_400))
                .saturating_sub(i64::try_from(seed % 30_000).unwrap_or(0));
            let first = (harness == "codex").then(|| omarchycode::FirstRequest {
                tokens: u64::try_from(day)
                    .unwrap_or(0)
                    .saturating_mul(310)
                    .saturating_add(14_000),
                lean: day % 2 == 0,
            });
            store.record_reply((thread, "Done"), (harness, at), &rows, first)?;
        }
    }
    let shell = store.thread(1, "Brainshell", None)?;
    let hour_ago = now.saturating_sub(3_600);
    store.record_reply((shell, "Done"), ("bs", hour_ago), &[], None)?;
    Ok(())
}

/// Renders start without the worker the app starts with; pages that read
/// the store in the background need one.
fn attach_worker(rt: &mut Runtime<Studio>, store: &Store) {
    rt.state.worker = Some(crate::worker::Worker::new(
        store.clone(),
        std::sync::Arc::new(|| {}),
    ));
}

/// The Usage page's cost and token views, tall enough to show the whole page.
fn statistics_samples(
    root: &TempDir,
    store: &Store,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    seed_usage(store, crate::limits::now())?;
    let rt = &mut conversation(root, (1420., 1400.))?;
    attach_worker(rt, store);
    rt.update(|s, tx| {
        s.show(Panel::Settings, tx);
        tx.settle();
    });
    rt.frame(0.);
    click(rt, "category-usage")?;
    click(rt, "usage-metric-tokens")?;
    crate::check::wait_until(rt, |s| s.accounts.statistics.ready())?;
    capture(rt, "usage-tokens", 1420, 1400)?;
    click(rt, "usage-metric-cost")?;
    capture(rt, "usage-cost", 1420, 1400)?;
    let (x, y) = rt.find("usage-chart-28").context("Missing chart period")?;
    rt.pointer_move(x, y);
    for _ in 0..30 {
        rt.frame(0.05);
    }
    capture(rt, "usage-chart-hover", 1420, 1400)?;
    click(rt, "usage-model-1")?;
    capture(rt, "usage-model", 1420, 1400)?;
    click(rt, "usage-model-1")?;
    click(rt, "usage-breakdown-day")?;
    click(rt, "usage-range-7-days")?;
    crate::check::wait_until(rt, |s| s.accounts.statistics.ready())?;
    capture(rt, "usage-cost-week", 1420, 1400)?;
    click(rt, "usage-breakdown-model")?;
    click(rt, "usage-range-past-24h")?;
    crate::check::wait_until(rt, |s| s.accounts.statistics.ready())?;
    click(rt, "usage-metric-tokens")?;
    capture(rt, "usage-day", 1420, 1400)?;
    click(rt, "usage-metric-limits")?;
    Ok(())
}

fn timeline_sample(rt: &mut Runtime<Studio>) -> Result<()> {
    let id = rt.state.active.target.thread.context("Sample thread")?;
    rt.update(move |s, tx| {
        if let Some(h) = s.data.histories.get_mut(&id) {
            let mut past = Vec::new();
            for turn in 0..8i64 {
                for mut row in dialogue() {
                    row.id = row
                        .id
                        .saturating_sub(36)
                        .saturating_add(turn.saturating_mul(4));
                    past.push(row);
                }
            }
            past.append(&mut h.messages);
            h.messages = past;
            let prompt = h.messages.iter().rposition(|m| m.role == "user");
            if let Some(before) = prompt
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| h.messages.get(i))
            {
                h.transfers
                    .insert(before.id, sample_transfer("Codex", "Claude"));
            }
            if let Some(reply) = h.messages.iter().rev().find(|m| m.role == "assistant") {
                let first = omarchycode::FirstRequest {
                    tokens: 18_432,
                    lean: false,
                };
                h.firsts.insert(reply.id, first);
            }
        }
        tx.settle();
    });
    for _ in 0..3 {
        rt.frame(0.05);
    }
    let (x, y) = rt.find("turns").context("No conversation marks")?;
    rt.pointer_move(x, y - 4.);
    for _ in 0..6 {
        rt.frame(0.05);
    }
    anyhow::ensure!(rt.find("turn-preview").is_some(), "Missing turn preview");
    Ok(())
}

fn history_samples(
    dir: &TempDir,
    theme: &str,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    use omarchycode::recovery::{Entry, Page};
    let mut rt = conversation(dir, (980., 720.))?;
    let folder = "/projects/harbor".to_owned();
    let file = Entry {
        id: 3,
        thread: 1,
        prompt: 3,
        created: 1_797_105_541,
        root: folder.clone(),
        path: "src/session.rs".into(),
        change: "Modified".into(),
    };
    let test = Entry {
        id: 2,
        path: "tests/split_panes.rs".into(),
        change: "Created".into(),
        ..file.clone()
    };
    let first = Entry {
        id: 1,
        prompt: 1,
        created: 1_797_105_382,
        path: "src/workspace.rs".into(),
        ..file.clone()
    };
    rt.update(|s, tx| {
        s.panel = Some(Panel::Recovery);
        s.files_history.page = Some(Page {
            roots: vec![folder.clone()],
            folders: vec![folder],
            entries: vec![file.clone(), test, first],
            warnings: vec![],
            next: None,
        });
        tx.settle();
    });
    rt.frame(0.);
    capture(&mut rt, &format!("files-{theme}"), 980, 720)?;
    rt.update(|s, tx| {
        s.files_history.review = Some(sample_review(file));
        tx.settle();
    });
    rt.frame(0.);
    capture(&mut rt, &format!("file-{theme}"), 980, 720)?;
    rt.state.sample_views()?;
    rt.update(|_, tx| tx.settle());
    rt.frame(0.);
    capture(&mut rt, &format!("github-views-{theme}"), 980, 720)
}

fn sample_review(file: omarchycode::recovery::Entry) -> omarchycode::recovery::FileReview {
    use omarchycode::recovery::{Preview, Side, Version};
    let version = |text: &str, digest: &str| {
        Some(Version {
            mode: 0o644,
            bytes: text.len(),
            text: Some(text.into()),
            digest: digest.into(),
        })
    };
    Preview {
        entry: file,
        before: version(
            "    let draft = TextEdit::new(saved.text);\n",
            "ce5eb62fb9ee",
        ),
        after: version(
            "    let mut draft = TextEdit::new(saved.text);\n    draft.set_selection(saved.anchor, saved.cursor);\n",
            "f870ebe77a66",
        ),
        current: Some(Side::After),
        blocked: None,
    }.into()
}

fn inspector(rt: &mut Runtime<Studio>) {
    crate::check::beside(rt, crate::side::Tab::Changes);
    rt.update(|s, tx| {
        if let Some(project) = s.data.overview.projects.first_mut() {
            project.roots = vec!["/projects/harbor".into()];
        }
        s.update_review(
            1,
            None,
            "/projects/harbor\n## master\n M src/session.rs\n M src/pane.rs\n?? tests/restore.rs\n"
                .into(),
        );
        tx.settle();
    });
    rt.frame(0.);
}

fn parallel(rt: &mut Runtime<Studio>) -> Result<()> {
    let examples = [
        (
            "Restore drafts after a restart.",
            "Drafts now reopen with their **cursor and selection**. I added a two-pane test in `session.rs`.",
        ),
        (
            "Check the keyboard shortcuts on Mac.",
            "The command menu and the new thread action both used `Cmd+N`. I moved the command menu to `Cmd+K`.",
        ),
        (
            "What slowed down the first frame?",
            "The sidebar reads every thumbnail at startup. I’ll load just the visible rows and measure the difference.",
        ),
        (
            "Where should we keep thumbnails?",
            "Use the **system cache directory**. Store a small preview keyed by the image path and modification time.",
        ),
    ];
    rt.update(|s, tx| {
        for (n, (entry, (prompt, reply))) in
            s.data.overview.threads.iter().zip(examples).enumerate()
        {
            let Some(history) = s.data.histories.get_mut(&entry.id) else {
                continue;
            };
            let mut messages = dialogue();
            messages.truncate(2);
            for (m, body) in messages.iter_mut().zip([prompt, reply]) {
                m.body = body.into();
                m.id =
                    m.id.saturating_add(i64::try_from(n).unwrap_or_default().saturating_mul(2));
            }
            history.messages = messages;
        }
        tx.settle();
    });
    rt.frame(0.);
    click(rt, "pane-1/prompt")?;
    rt.paste("Include a test for an empty draft");
    rt.frame(0.);
    Ok(())
}

fn pages(
    rt: &mut Runtime<Studio>,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    rt.update(|s, tx| {
        sample_models(s);
        s.show(Panel::Settings, tx);
        tx.settle();
    });
    rt.frame(0.);
    capture(rt, "providers", 1420, 900)?;
    click(rt, "category-models")?;
    click(rt, "models-Codex")?;
    capture(rt, "models", 1420, 900)?;
    click(rt, "category-accounts")?;
    capture(rt, "accounts", 1420, 900)?;
    click(rt, "category-access")?;
    rt.update(|s, tx| {
        s.devices.sample();
        tx.settle();
    });
    rt.frame(0.);
    capture(rt, "devices", 1420, 900)?;
    click(rt, "category-usage")?;
    limits_samples(rt, capture)?;
    click(rt, "category-providers")?;
    click(rt, "edit-Claude")?;
    capture(rt, "edit-provider", 1420, 900)?;
    click(rt, "close-panel")?;
    click(rt, "category-appearance")?;
    capture(rt, "settings", 1420, 900)?;
    click(rt, "close-panel")?;
    click(rt, "new")?;
    capture(rt, "new", 1420, 900)?;
    project_sample(rt, capture)?;
    preset_samples(rt, capture)?;
    plans_sample(capture)?;
    rt.update(|s, tx| {
        s.show(Panel::Picker, tx);
        tx.settle();
    });
    rt.frame(0.);
    click(rt, "pick-Codex-gpt-6.3-astra")?;
    click(rt, "effort-3")?;
    capture(rt, "chooser", 1420, 900)?;

    rt.update(|s, tx| {
        s.show(Panel::Welcome, tx);
        tx.settle();
    });
    rt.frame(0.);
    welcome_samples(rt, capture)?;
    click(rt, "account-Codex")?;
    rt.update(|s, tx| {
        s.accounts
            .known
            .insert("Codex".into(), Ok(omarchycode::AccountStatus::SignedOut));
        tx.settle();
    });
    rt.frame(0.);
    capture(rt, "sign-in", 1420, 900)?;
    sample_actions(rt)?;
    capture(rt, "actions", 1420, 900)?;
    experiment_samples(rt, capture)
}

/// The first page: with an empty computer, moving from T3 Code, and done.
fn welcome_samples(
    rt: &mut Runtime<Studio>,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    use omarchycode::setup::{After, Done, Found};
    let (found, tools) = welcome::everything();
    let done = Done {
        threads: 49,
        waiting: true,
        ..Done::default()
    };
    let mut page = |rt: &mut Runtime<Studio>, name: &str, found: Found, done: Option<Done>| {
        let tools = tools.clone();
        rt.update(|s, tx| {
            s.welcome.sample(found, tools, done);
            s.devices.sample();
            tx.settle();
        });
        rt.frame(0.);
        capture(rt, name, 1420, 900)
    };
    page(rt, "welcome-done", found.clone(), Some(done))?;
    page(rt, "welcome-start", found, None)?;
    for (name, keys) in welcome::PAGES {
        for key in *keys {
            click(rt, key)?;
        }
        rt.update(|_, tx| tx.settle());
        rt.frame(0.);
        capture(rt, name, 1420, 900)?;
    }
    rt.update(|s, tx| {
        let input = crate::welcome::Input::After(After::Move);
        s.welcome_input(input, tx);
        s.welcome.sample_step();
        tx.settle();
    });
    rt.frame(0.);
    capture(rt, "welcome-busy", 1420, 900)?;
    let tools = Vec::new();
    rt.update(|s, tx| {
        s.welcome.sample(Found::default(), tools, None);
        tx.settle();
    });
    rt.frame(0.);
    capture(rt, "welcome", 1420, 900)
}

fn experiment_samples(
    rt: &mut Runtime<Studio>,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    click(rt, "experiments")?;
    capture(rt, "experiments", 1420, 900)?;
    click(rt, "hermes-replay")?;
    capture(rt, "hermes-replay", 1420, 900)
}

fn sample_actions(rt: &mut Runtime<Studio>) -> Result<()> {
    click(rt, "skip-setup")?;
    crate::check::page(rt, Panel::Actions);
    rt.update(|s, tx| {
        let revision =
            |name: &str, source: &str, status: &str, id: u32| omarchycode::ActionRevision {
                action: name.into(),
                revision: u64::from(id),
                status: status.into(),
                source: Some(source.into()),
                author: None,
                format: None,
                created: Some(1_797_000_000_i64.saturating_add(i64::from(id).saturating_mul(512))),
            };
        let heads = vec![
            revision("count-lines", "Codex", "active", 3),
            revision("count-words", "Claude", "candidate", 2),
        ];
        s.library.log = omarchycode::ActionLog {
            actions: heads,
            history: vec![revision("count-lines", "Claude", "candidate", 1)],
        };
        s.library.root = "~/Projects/Harbor".into();
        let detail = crate::actions::summary(&omarchycode::ActionEvidence {
            operation: "lines".into(),
            examples: 2,
            reads: vec!["lines".into()],
        });
        s.library.inspection = Some((3, Some(detail)));
        tx.settle();
    });
    rt.frame(0.);
    Ok(())
}

fn preset_samples(
    rt: &mut Runtime<Studio>,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    let previous = rt.state.prefs.presets.clone();
    let catalog = rt.state.selector.available.clone();
    rt.update(|s, _| sample_presets(s));
    click(rt, "pane-1/providers")?;
    capture(rt, "presets", 1420, 900)?;
    click(rt, "presets-edit")?;
    click(rt, "preset-0-model")?;
    capture(rt, "preset-editor", 1420, 900)?;
    click(rt, "preset-0-model")?;
    click(rt, "presets-done")?;
    click(rt, "presets-advanced")?;
    rt.update(|s, tx| {
        s.accept_scores(crate::models::scores::Update::Board(Ok(analysis::board())));
        tx.settle();
    });
    rt.frame(0.);
    capture(rt, "picker", 1420, 900)?;
    rt.update(|s, tx| {
        s.dismiss(tx);
        tx.settle();
    });
    rt.frame(0.);
    source_samples(rt, capture)?;
    rt.update(Studio::dismiss);
    analysis::analysis_samples(rt, capture)?;
    rt.update(|s, tx| {
        s.dismiss(tx);
        s.prefs.presets = previous;
        s.selector.available = catalog;
        tx.settle();
    });
    rt.frame(0.);
    Ok(())
}

/// Hugging Face on the model page, and a comparison popup.
fn source_samples(
    rt: &mut Runtime<Studio>,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    use omarchycode::ModelSource;
    crate::check::page(rt, Panel::Models);
    capture(rt, "analysis-page", 1420, 900)?;
    click(rt, "source-HuggingFace")?;
    rt.update(|s, tx| {
        let source = ModelSource::HuggingFace;
        s.accept_listing(source, Ok(crate::models::fixture::listing()));
        tx.settle();
    });
    rt.frame(0.);
    capture(rt, "huggingface-page", 1420, 900)?;
    click(rt, "column-6")?;
    click(rt, "source-row-1")?;
    click(rt, "source-compare")?;
    click(rt, "source-row-0")?;
    capture(rt, "huggingface-compare", 1420, 900)?;
    rt.update(|s, tx| {
        s.selector.sources.reset();
        tx.settle();
    });
    click(rt, "source-Analysis")?;
    Ok(())
}

// The six saved choices from the interaction reference, only in the render fixture.
fn sample_presets(s: &mut Studio) {
    let astra = "gpt-6.3-astra";
    let neon = "google/gemini-4-neon";
    let fable = "claude-fable-5-2";
    for (provider, id, name) in [
        ("OpenCode", neon, "Neon"),
        ("Claude", fable, "Claude Fable 5.2"),
    ] {
        s.selector.available.insert(
            provider.into(),
            vec![crate::picker::Choice {
                provider: provider.into(),
                id: id.into(),
                name: name.into(),
                levels: if provider == "Claude" {
                    vec!["high".into()]
                } else {
                    vec![]
                },
                default: if provider == "Claude" {
                    "high".into()
                } else {
                    String::new()
                },
                ..crate::picker::Choice::default()
            }],
        );
    }
    if let Some(choice) = s
        .selector
        .available
        .get_mut("Codex")
        .and_then(|choices| choices.iter_mut().find(|c| c.id == astra))
    {
        choice.levels.push("ultra".into());
    }
    s.prefs.presets = [
        ("Codex", astra, "low"),
        ("Codex", astra, "medium"),
        ("Codex", astra, "high"),
        ("OpenCode", "google/gemini-4-neon#high", "high"),
        ("Claude", fable, "high"),
        ("Codex", astra, "ultra"),
    ]
    .map(|(provider, id, level)| crate::presets::Preset {
        provider: provider.into(),
        model: id.into(),
        effort: (provider != "OpenCode").then(|| level.into()),
    })
    .to_vec();
}

fn sample_models(s: &mut Studio) {
    let models = [
        "GPT-6.3 Astra",
        "GPT-6.2-Sol",
        "GPT-6.2-Astra",
        "GPT-6.1 Terra",
        "GPT-6.1-Sol",
        "GPT-6-Astra",
    ]
    .map(|label| crate::picker::Choice {
        provider: "Codex".into(),
        id: label.to_ascii_lowercase().replace(' ', "-"),
        name: label.into(),
        levels: ["low", "medium", "high", "xhigh", "max"]
            .map(String::from)
            .to_vec(),
        context: Some(272_000),
        default: "medium".into(),
        ..crate::picker::Choice::default()
    });
    s.selector
        .defaults
        .insert("Codex".into(), ("gpt-6.3-astra".into(), "high".into()));
    s.selector.available.insert("Codex".into(), models.to_vec());
}

/// The new project panel with a name typed, showing where it will go.
fn project_sample(
    rt: &mut Runtime<Studio>,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    rt.update(|s, tx| {
        s.show(Panel::Project, tx);
        s.project_mode(crate::projects::Source::Create, tx);
        s.field.replace_text("~/Dev");
        s.name.replace_text("Lighthouse");
        tx.settle();
    });
    rt.frame(0.);
    capture(rt, "add-project", 1420, 900)?;
    rt.update(|s, tx| {
        s.dismiss(tx);
        tx.settle();
    });
    rt.frame(0.);
    Ok(())
}

/// Two Codex accounts in a saved T3 usage report, for the Plans view.
pub fn plan_cache(home: &Path) -> Result<()> {
    std::fs::create_dir_all(home.join(".t3/userdata"))?;
    let mut profiles = Vec::new();
    let mut sources = Vec::new();
    let mut buckets = Vec::new();
    for (name, cost) in [("Small", 20), ("Large", 32)] {
        let root = home.join(name);
        std::fs::create_dir_all(root.join("sessions"))?;
        profiles.push(serde_json::json!({"name":name,"command":"codex","home":root}));
        let path = root.join("sessions").canonicalize()?;
        sources.push(
            serde_json::json!({"fingerprint":{"provider":"codex","resolvedHomePath":path},
            "status":"ok","malformedRecords":0}),
        );
        buckets.push(
            serde_json::json!({"provider":"codex","sourcePath":path,"day":"2024-01-15",
            "totals":{"uncachedInputTokens":1000,"cachedInputTokens":400,
                "cacheCreationTokens":0,"outputTokens":600},
            "costUsd":cost,"costSource":"modelPriced","unpricedRecords":0}),
        );
    }
    std::fs::write(home.join("providers.json"), serde_json::to_vec(&profiles)?)?;
    let summary = serde_json::json!({
        "contractVersion":6,"sinceDay":"2024-01-01","untilDay":"2024-01-31","timeZone":"UTC",
        "readAt":"2024-02-01T08:00:00Z","sources":sources,"buckets":buckets
    });
    let cache =
        serde_json::json!({"contractVersion":6,"version":1,"entries":[{"summary":summary}]});
    std::fs::write(
        home.join(".t3/userdata/usage-summary-cache-v1.json"),
        serde_json::to_vec(&cache)?,
    )?;
    Ok(())
}

/// Plans ranked after the fees each account really costs.
fn plans_sample(
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    let dir = tempfile::tempdir()?;
    plan_cache(dir.path())?;
    let mut rt = crate::check::open(&dir, (1420., 900.))?;
    rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
    rt.frame(0.);
    crate::check::page(&mut rt, Panel::Models);
    click(&mut rt, "source-plans")?;
    crate::check::wait_until(&mut rt, |s| !s.selector.plans.busy())?;
    click(&mut rt, "plans-usage")?;
    click(&mut rt, "plans-net")?;
    for (account, amount) in [("Large", "30.50"), ("Small", "3.50")] {
        click(&mut rt, &format!("plan-fee-{account}"))?;
        click(&mut rt, "plan-amount")?;
        rt.paste(amount);
        rt.frame(0.);
        click(&mut rt, "plan-save")?;
        crate::check::wait_until(&mut rt, |s| !s.selector.plans.busy())?;
    }
    rt.update(|_, tx| tx.settle());
    rt.frame(1.);
    capture(&mut rt, "plans", 1420, 900)
}
