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

const LONG: &str = "Rework the settings page.

1. Put the accounts in one list, sorted by provider.
2. One add button per provider, only an icon.
3. Show how much is left on each account, and when it resets.

Keep the text short. Nobody reads the descriptions.

Before you finish:
- Test it with four panes open.
- Test it on the phone, light and dark.
- Show me pictures.";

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

/// A thread's list with this many steps behind it.
pub fn tasks(thread: i64, done: usize) -> Vec<Task> {
    [
        "Read how drafts are saved",
        "Keep the cursor position",
        "Test it with split panes",
        "Write the release note",
    ]
    .into_iter()
    .enumerate()
    .zip(1..)
    .map(|((at, title), id)| Task {
        id,
        project: 1,
        thread: Some(thread),
        goal: None,
        broad: false,
        title: title.into(),
        detail: String::new(),
        state: match at.cmp(&done) {
            std::cmp::Ordering::Less => Stage::Done,
            std::cmp::Ordering::Equal => Stage::Doing,
            std::cmp::Ordering::Greater => Stage::Todo,
        },
        finished: None,
        fresh: false,
    })
    .collect()
}

pub fn list(rt: &mut Runtime<Studio>, capture: Capture<'_>) -> Result<()> {
    let pane = rt.state.active.number;
    let thread = rt.state.active.target.thread.context("A thread is open")?;
    for (name, done) in [("tasks-new", 0), ("tasks-going", 2), ("tasks-done", 4)] {
        rt.update(|s, tx| {
            s.data.tasks = [(thread, tasks(thread, done))].into();
            tx.settle();
        });
        rt.frame(1.);
        capture(rt, name, 1420, 900)?;
    }
    rt.update(|s, tx| {
        s.data.tasks.clear();
        tx.settle();
    });
    rt.frame(1.);
    for name in ["tasks-first", "tasks-hidden"] {
        let toggle = crate::tasks::Input::Toggle(pane);
        crate::check::act(rt, crate::Action::Task(toggle));
        rt.frame(1.);
        capture(rt, name, 1420, 900)?;
    }
    Ok(())
}

/// Four panes at work, and what holding Ctrl shows over them.
pub fn cues(rt: &mut Runtime<Studio>, capture: Capture<'_>) -> Result<()> {
    rt.update(|s, tx| {
        let ids: Vec<i64> = s.panes().filter_map(|p| p.target.thread).collect();
        s.data.tasks = ids
            .into_iter()
            .zip([2, 0, 3, 1])
            .map(|(id, done)| (id, tasks(id, done)))
            .collect();
        projects(s);
        tx.settle();
    });
    rt.frame(1.);
    capture(rt, "panes-projects", 1420, 900)?;
    rt.update(|s, tx| {
        s.cues = crate::cues::State::sample();
        tx.settle();
    });
    rt.frame(1.);
    capture(rt, "cues", 1420, 900)?;
    rt.update(|s, tx| {
        s.cues = crate::cues::State::default();
        s.data.tasks.clear();
        tx.settle();
    });
    rt.frame(1.);
    click(rt, "pane-4/close")?;
    crate::check::act(rt, crate::Action::Split);
    click(rt, "pane-4/project-pick")?;
    rt.frame(1.);
    capture(rt, "panes-new", 1420, 900)
}

/// The second and third pane show work from other projects.
fn projects(s: &mut Studio) {
    let Some(first) = s.data.overview.projects.first().cloned() else {
        return;
    };
    for (number, id, name) in [(2, 9_001, "Rocket"), (3, 9_002, "Phone app")] {
        s.data.overview.projects.push(omarchycode::Project {
            id,
            name: name.into(),
            ..first.clone()
        });
        if let Some(pane) = s.pane_mut(number) {
            pane.target.project = id;
        }
    }
}

/// A long prompt in the tall composer, and the menu that `!` opens.
pub fn typing(rt: &mut Runtime<Studio>, capture: Capture<'_>) -> Result<()> {
    let pane = rt.state.active.number;
    rt.update(|s, tx| {
        s.active.draft = rune::TextEdit::new(LONG);
        s.toggle_tall(pane, tx);
        tx.settle();
    });
    rt.frame(1.);
    capture(rt, "prompt-tall", 1420, 900)?;
    rt.update(|s, tx| {
        s.shrink_composer();
        s.active.draft = rune::TextEdit::new("Keep the cursor where it was.");
        tx.settle();
    });
    rt.frame(1.);
    click(rt, &format!("pane-{pane}/prompt"))?;
    rt.paste(" And test it.");
    rt.key(rune::KeyEvent {
        key: rune::Key::Command('z'),
        mods: rune::Mods {
            cmd: true,
            ..rune::Mods::NONE
        },
    });
    rt.frame(1.);
    capture(rt, "prompt-undone", 1420, 900)?;
    let part = "Then um make the the refine button go to the corner I guess.";
    let start = "Fix the login page. ".len();
    let range = start..start.saturating_add(part.len());
    rt.update(|s, tx| {
        s.active.draft = rune::TextEdit::new(format!("Fix the login page. {part}"));
        s.active.draft.set_selection(range.start, range.end);
        s.focus_editor(tx);
        tx.settle();
    });
    rt.frame(1.);
    capture(rt, "refine-part", 1420, 900)?;
    rt.update(|s, tx| {
        s.refine.inline = refine::inline::State::sample(pane, range, part);
        tx.settle();
    });
    rt.frame(1.);
    capture(rt, "refine-part-done", 1420, 900)?;
    rt.update(|s, _| s.refine.inline = refine::inline::State::default());
    rt.update(|s, tx| {
        s.active.draft = rune::TextEdit::default();
        s.act(crate::Action::Show(Panel::Actions), tx);
        s.shell.sample();
        tx.settle();
    });
    rt.frame(1.);
    rt.paste("tv");
    rt.key(rune::KeyEvent::from(rune::Key::Down));
    rt.frame(1.);
    capture(rt, "actions-menu", 1420, 900)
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
