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
    for (i, (provider, _, _)) in TASKS.iter().enumerate().rev() {
        let id = store.thread(1, provider, None)?;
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

fn dialogue() -> Vec<omarchycode::Message> {
    [
        (1, "user", "Can we reopen the last workspace without losing unsent drafts?"),
        (2, "assistant", "Yes. The window already remembers its open projects, but the composer only keeps its text in memory. I’ll save each draft alongside its pane in `workspace.json`."),
        (3, "user", "Keep the cursor position too. Add a regression test for split panes."),
        (4, "assistant", "Done. Each pane now restores its **draft, cursor and selection** independently.\n\nI updated `session.rs` to save the selection with the text. Older workspaces still open with the cursor at the end of the draft.\n\n```rust\nlet mut draft = TextEdit::new(saved.text);\ndraft.set_selection(saved.anchor, saved.cursor);\n```\n\nThe regression test reopens two panes with different drafts and checks both selections."),
    ].into_iter().map(|(id,role,body)| omarchycode::Message{id,role:role.into(),body:body.into(),edited:false,can_redo:false,version:0}).collect()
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
        tx.settle();
    });
    rt.frame(0.);
    Ok(rt)
}

pub fn render(gpu: &Gpu, renderer: &mut Renderer, dir: &Path) -> Result<()> {
    let mut capture =
        |rt: &mut Runtime<Studio>, name: &str, width: u32, height: u32| -> Result<()> {
            let target = Offscreen::new(&gpu.device, width, height);
            renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, rt);
            write_png(
                &dir.join(format!("{name}.png")),
                width,
                height,
                &target.read(&gpu.device),
            )?;
            Ok(())
        };
    for theme in ["system", "black"] {
        let root = tempfile::tempdir()?;
        let (store, ids) = fixture(&root, theme)?;
        let mut rt = conversation(&root, (1420., 900.))?;
        capture(&mut rt, &format!("chat-{theme}"), 1420, 900)?;
        drop(rt);
        store.save_layout(&ids)?;
        let mut panes = conversation(&root, (1420., 900.))?;
        parallel(&mut panes)?;
        capture(&mut panes, &format!("panes-{theme}"), 1420, 900)?;
        drop(panes);
        if theme != "black" {
            continue;
        }
        store.save_layout(ids.get(..1).context("Missing first sample")?)?;
        let mut rt = conversation(&root, (1420., 900.))?;
        inspector(&mut rt)?;
        capture(&mut rt, "inspector", 1420, 900)?;
        click(&mut rt, "inspector")?;
        rt.update(|s, tx| {
            s.show(Panel::Settings, tx);
            tx.settle();
        });
        rt.frame(0.);
        capture(&mut rt, "providers", 1420, 900)?;
        click(&mut rt, "category-3")?;
        capture(&mut rt, "usage", 1420, 900)?;
        click(&mut rt, "category-2")?;
        click(&mut rt, "edit-Claude")?;
        capture(&mut rt, "edit-provider", 1420, 900)?;
        click(&mut rt, "close-panel")?;
        click(&mut rt, "category-1")?;
        capture(&mut rt, "settings", 1420, 900)?;
        click(&mut rt, "close-panel")?;
        click(&mut rt, "new")?;
        capture(&mut rt, "new", 1420, 900)?;
        click(&mut rt, "pane-1/providers")?;
        capture(&mut rt, "chooser", 1420, 900)?;
        drop(rt);
        let mut small = conversation(&root, (680., 640.))?;
        capture(&mut small, "compact", 680, 640)?;
        click(&mut small, "settings-bar")?;
        capture(&mut small, "compact-providers", 680, 640)?;
    }
    Ok(())
}

fn inspector(rt: &mut Runtime<Studio>) -> Result<()> {
    click(rt, "inspector")?;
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
    Ok(())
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
