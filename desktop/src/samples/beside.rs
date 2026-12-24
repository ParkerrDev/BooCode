//! The pages for what goes on beside the conversation: storage, the agents'
//! chat, what was typed, refining a prompt, extensions and the marketplace.
use crate::{
    Panel, Studio, check::click, extend, market, refine, settings::Page, storage, talk, typed,
};
use anyhow::{Context, Result};
use omarchycode::{
    Store,
    around::Said,
    leftovers::{Found, Item, Kind, Part, Room, Verdict},
    market::{Offer, Origin, Shop},
    routines::{Job, Routine},
    tasks::{State as Stage, Task},
    typed::{End, Version},
};
use rune::Runtime;

const GB: u64 = 1_000_000_000;

type Capture<'a> = &'a mut dyn FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>;

fn left(at: &str, kind: Kind, verdict: Verdict, why: &str, bytes: u64) -> Item {
    Item {
        path: format!("/home/me/.t3/{at}").into(),
        name: at.into(),
        kind,
        verdict,
        why: why.into(),
        bytes,
        used: 1_700_000_000,
        parts: vec![Part {
            path: format!("/home/me/.t3/{at}/target").into(),
            bytes,
            used: 1_700_000_000,
        }],
    }
}

pub fn found() -> Found {
    let build = |at, bytes| left(at, Kind::Build, Verdict::Safe, "Build files", bytes);
    Found {
        items: vec![
            build("projects/kite", 377_u64.saturating_mul(GB)),
            build("scratch/bench", 41_u64.saturating_mul(GB)),
            left(
                "worktrees/openair",
                Kind::Copy,
                Verdict::Busy,
                "An agent works in it",
                38_u64.saturating_mul(GB),
            ),
            left(
                "scratch/notes",
                Kind::Unsaved,
                Verdict::Look,
                "3 changed files",
                2_u64.saturating_mul(GB),
            ),
        ],
        packed: false,
    }
}

pub fn said() -> Vec<Said> {
    [
        (
            1,
            Some(1),
            "Codex",
            "Benchmarks run until 14:20. Please hold heavy builds.",
        ),
        (
            2,
            Some(2),
            "Claude",
            "Holding my release build. I only edit src/store.rs.",
        ),
        (3, None, "The person", "Good. Finish the benchmark first."),
    ]
    .into_iter()
    .map(|(id, thread, who, body)| Said {
        id,
        project: Some(1),
        thread,
        who: who.into(),
        body: body.into(),
        at: id.saturating_mul(400).saturating_add(1_700_000_000),
    })
    .collect()
}

pub fn versions() -> Vec<Version> {
    [
        (
            3,
            "Add a storage page.\nShow what is safe to clear.\nAsk once.",
            End::Typed,
        ),
        (
            2,
            "Add a storage page.\nShow every folder with its size.",
            End::Cleared,
        ),
        (1, "Add a storage page.", End::Sent),
    ]
    .into_iter()
    .map(|(id, body, end)| Version {
        id,
        project: 1,
        thread: Some(1),
        body: body.into(),
        end,
        at: id.saturating_mul(60).saturating_add(1_700_000_000),
    })
    .collect()
}

/// An offer of what comes with the app.
pub fn bundled(name: &str, about: &str) -> Offer {
    Offer {
        shop: Shop::Extensions,
        id: name.into(),
        name: name.into(),
        about: about.into(),
        by: "BooCode".into(),
        stars: None,
        link: None,
        origin: Origin::Bundled(name.into()),
        have: false,
    }
}

fn routines() -> Vec<Routine> {
    [
        ("Morning brief", "daily 09:00", Job::Prompt("Sum up".into())),
        ("Back up notes", "every 2 hours", Job::Run("backup".into())),
    ]
    .into_iter()
    .zip(1..)
    .map(|((title, when, job), id)| Routine {
        key: format!("own:{id}"),
        id: Some(id),
        title: title.into(),
        when: when.into(),
        project: Some(1),
        job,
        active: true,
        last: Some((1_700_000_000, "Done".into())),
        next: None,
        folder: None,
    })
    .collect()
}

/// A thread's list with one step under way.
fn tasks(thread: i64) -> Vec<Task> {
    [
        ("Read how drafts are saved", Stage::Done),
        ("Keep the cursor position", Stage::Done),
        ("Test it with split panes", Stage::Doing),
        ("Write the release note", Stage::Todo),
    ]
    .into_iter()
    .zip(1..)
    .map(|((title, state), id)| Task {
        id,
        project: 1,
        thread: Some(thread),
        goal: None,
        broad: false,
        title: title.into(),
        detail: String::new(),
        state,
        finished: None,
        fresh: false,
    })
    .collect()
}

pub fn popup(rt: &mut Runtime<Studio>, capture: Capture<'_>) -> Result<()> {
    let pane = rt.state.active.number;
    let thread = rt.state.active.target.thread.context("A thread is open")?;
    rt.update(|s, tx| {
        s.data.tasks = [(thread, tasks(thread))].into();
        tx.settle();
    });
    rt.frame(0.);
    click(rt, &format!("pane-{pane}/tasks-open"))?;
    rt.frame(1.);
    capture(rt, "tasks", 1420, 900)?;
    rt.update(|s, tx| {
        s.close_tasks();
        s.data.tasks.clear();
        tx.settle();
    });
    rt.frame(1.);
    Ok(())
}

pub fn samples(rt: &mut Runtime<Studio>, store: &Store, capture: Capture<'_>) -> Result<()> {
    for name in ["disk-watch", "zen"] {
        let ready = store.look_at(&bundled(name, ""))?;
        store.add_offer(&ready)?;
    }
    let all = store.extensions()?;
    let offers = vec![
        bundled("Blink lights", "Lights blink when an agent is done."),
        bundled("Zen", "Hides everything but the conversation."),
        bundled("Disk watch", "How full the disk is, always in view."),
    ];
    let mut show = |panel, name: &str, section: Option<Page>| -> Result<()> {
        rt.update(|s, tx| {
            s.show(panel, tx);
            s.library_ui.page_mode = true;
            if let Some(section) = section {
                s.set_section(section);
            }
            match panel {
                Panel::Storage => {
                    let room = Room {
                        total: 952_u64.saturating_mul(GB),
                        free: 7_u64.saturating_mul(GB),
                    };
                    s.storage = storage::State::sample(found(), room);
                }
                Panel::Talk => *s.talk = talk::State::sample(said()),
                Panel::Typed => *s.typed = typed::State::sample(versions()),
                Panel::Market => *s.market = market::State::sample(offers.clone()),
                Panel::Refine => {
                    *s.refine = refine::State::sample(
                        "so um can you like add a storage page and uh show what is safe to clear",
                        "Add a storage page that shows what is safe to clear.",
                    );
                }
                _ => *s.extend = extend::State::sample(all.clone(), routines()),
            }
            tx.settle();
        });
        rt.frame(0.);
        rt.frame(0.05);
        capture(rt, name, 1420, 900)
    };
    show(Panel::Storage, "storage", None)?;
    show(Panel::Talk, "agents-chat", None)?;
    show(Panel::Typed, "prompt-history", None)?;
    show(Panel::Refine, "refine", None)?;
    show(Panel::Market, "market", None)?;
    show(Panel::Settings, "extensions", Some(Page::Extensions))?;
    show(Panel::Settings, "routines", Some(Page::Routines))?;
    rt.update(|s, tx| {
        *s.extend = extend::State::default();
        s.panel = None;
        tx.settle();
    });
    rt.frame(0.);
    Ok(())
}
