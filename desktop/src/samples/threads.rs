//! Sidebar rows in every state, their menus, and the question before a delete.
use super::{conversation, fixture};
use crate::{
    Studio,
    check::click,
    threads::{Input, Shelf, clock},
};
use anyhow::{Context, Result};
use omarchycode::{
    Edits, FirstRequest, Tool, ToolState, Work,
    meter::{Carried, Compacted, Compaction, Metrics, ModelRequest, ReplyMeter},
    statistics::Tokens,
    story::{Happened, Kind},
    threads::{Facts, Place},
};
use rune::Runtime;

type Capture<'a> = dyn FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()> + 'a;

fn settle(rt: &mut Runtime<Studio>) {
    for _ in 0..6 {
        rt.frame(0.05);
    }
}

fn ago(now: i64, seconds: i64) -> i64 {
    now.saturating_sub(seconds)
}

fn states(now: i64) -> [Facts; 8] {
    let at = |minutes: i64| Facts {
        active: Some(ago(now, minutes.saturating_mul(60))),
        replied: true,
        ..Facts::default()
    };
    [
        at(2),
        Facts {
            started: Some(ago(now, 252).saturating_mul(1_000)),
            side: 2,
            ..at(4)
        },
        Facts {
            unread: true,
            pull: Some("open".into()),
            ..at(18)
        },
        Facts {
            approval: true,
            ..at(1)
        },
        Facts {
            pull: Some("merged".into()),
            issues: 1,
            ..at(190)
        },
        Facts {
            snoozed: Some(now),
            wake: Some(now.saturating_add(10_800)),
            ..at(600)
        },
        at(4_000),
        Facts {
            settled: Some(now),
            ..at(9_000)
        },
    ]
}

/// When and where each sample thread was last at work.
pub(super) fn dress(s: &mut Studio) {
    let now = clock::unix();
    let sidebar = &mut s.data.sidebar;
    let ages = [2, 14, 47, 190, 1_500, 2_900, 4_400, 9_000];
    let branches = [
        ("/work/harbor", "master", false),
        ("/work/harbor-keys", "fix/shortcuts", true),
        ("/work/harbor-frame", "perf/first-frame", true),
        ("/work/harbor", "master", false),
        ("/work/harbor", "master", false),
        ("/work/atlas", "master", false),
        ("/work/atlas-search", "feat/offline-search", true),
        ("/work/atlas", "master", false),
    ];
    let threads = s.data.overview.threads.iter_mut();
    for (t, (minutes, (root, branch, worktree))) in threads.zip(ages.into_iter().zip(branches)) {
        let facts = Facts {
            active: Some(ago(now, i64::from(minutes).saturating_mul(60))),
            replied: true,
            ..Facts::default()
        };
        sidebar.threads.insert(t.id, facts);
        t.folder = Some(root.into());
        let place = Place {
            branch: branch.into(),
            worktree,
        };
        sidebar.places.insert(root.into(), place);
    }
}

fn fill(s: &mut Studio) {
    let now = clock::unix();
    s.threads.now = now;
    let sidebar = &mut s.data.sidebar;
    let place = |branch: &str, worktree| Place {
        branch: branch.into(),
        worktree,
    };
    let threads = s.data.overview.threads.iter_mut();
    for (i, (t, facts)) in threads.zip(states(now)).enumerate() {
        sidebar.threads.insert(t.id, facts);
        let (root, place, status) = match i {
            1 => ("/work/harbor-keys", place("fix/shortcuts", true), "running"),
            2 => (
                "/work/harbor-frame",
                place("perf/first-frame", true),
                "idle",
            ),
            6 => ("/work/atlas", place("master", false), "failed"),
            _ if i >= 5 => ("/work/atlas", place("master", false), "idle"),
            _ => ("/work/harbor", place("master", false), "idle"),
        };
        t.folder = Some(root.into());
        t.status = status.into();
        t.pull = matches!(i, 2 | 4).then(|| {
            format!(
                "https://github.com/harbor/app/pull/{}",
                i.saturating_add(120)
            )
        });
        sidebar.places.insert(root.into(), place);
    }
}

pub(super) fn thread_samples(capture: &mut Capture<'_>) -> Result<()> {
    let dir = tempfile::tempdir()?;
    fixture(&dir, "black")?;
    let mut rt = conversation(&dir, (1420., 900.))?;
    rt.update(|s, tx| {
        fill(s);
        for (at, done) in [(0, 2), (3, 4)] {
            if let Some(t) = s.data.overview.threads.get(at) {
                s.data.tasks.insert(t.id, super::beside::tasks(t.id, done));
            }
        }
        tx.settle();
    });
    let ids: Vec<i64> = rt
        .state
        .data
        .overview
        .threads
        .iter()
        .map(|t| t.id)
        .collect();
    let id = |n: usize| ids.get(n).copied().context("Missing sample thread");
    click(&mut rt, "shelf-snoozed")?;
    click(&mut rt, "shelf-settled")?;
    settle(&mut rt);
    capture(&mut rt, "threads", 1420, 900)?;
    rt.update(|s, tx| {
        s.away_sample();
        s.thread_input(Input::Shelf(Shelf::Snoozed), tx);
        s.thread_input(Input::Shelf(Shelf::Settled), tx);
        tx.settle();
    });
    settle(&mut rt);
    capture(&mut rt, "threads-devices", 1420, 900)?;
    anyhow::ensure!(rt.find("away-laptop-4").is_some(), "no thread elsewhere");
    rt.update(|s, tx| {
        s.data.elsewhere.clear();
        s.thread_input(Input::Shelf(Shelf::Snoozed), tx);
        s.thread_input(Input::Shelf(Shelf::Settled), tx);
        tx.settle();
    });
    menus(&mut rt, id(2)?, capture)?;
    dialog(&mut rt, id(1)?, capture)?;
    click(&mut rt, "recent-order")?;
    rt.update(|s, tx| {
        s.thread_input(Input::Shelf(Shelf::Snoozed), tx);
        tx.settle();
    });
    settle(&mut rt);
    capture(&mut rt, "threads-recent", 1420, 900)?;
    everywhere(&mut rt, capture)?;
    expert(&mut rt, capture)
}

/// Every computer's threads in one list, chats and drafts among them, and
/// what the top bar opens.
fn everywhere(rt: &mut Runtime<Studio>, capture: &mut Capture<'_>) -> Result<()> {
    rt.update(|s, tx| {
        s.away_sample();
        let last = s.data.overview.projects.last().map(|p| p.id);
        s.data.loose.extend(last);
        let here = s.active.target;
        s.select(crate::Target::blank(here.project), tx);
        s.active.draft.insert("Try a lighter hinge for the lid");
        s.select(here, tx);
        tx.settle();
    });
    settle(rt);
    click(rt, "details")?;
    settle(rt);
    capture(rt, "details", 1420, 900)?;
    click(rt, "details")?;
    click(rt, "pane-1/menu")?;
    settle(rt);
    capture(rt, "title-menu", 1420, 900)?;
    rt.update(|s, tx| {
        s.close_thread_menus();
        s.data.elsewhere.clear();
        s.drafts.clear();
        tx.settle();
    });
    Ok(())
}

fn metrics(now: i64) -> Metrics {
    let used = |uncached, cached, output| Tokens {
        uncached,
        cached,
        output,
        cache_write: 1_840,
        reasoning: 0,
    };
    let request = |reply, number, tokens, (elapsed, first): (i64, i64)| ModelRequest {
        reply,
        number,
        model: Some("claude-sonnet-4-6".into()),
        at: now.saturating_sub(300_i64.saturating_sub(i64::from(number).saturating_mul(20))),
        elapsed_ms: Some(elapsed),
        first_ms: Some(first),
        writing_ms: Some(elapsed.saturating_sub(first)),
        tokens,
    };
    let reply = |context, tokens: Tokens, writing| ReplyMeter {
        elapsed_ms: 12_700,
        first_ms: Some(1_900),
        writing_ms: Some(writing),
        written: Some(tokens.output),
        context: Some(context),
        window: Some(200_000),
        carried: Carried {
            tools: Some(18),
            servers: Some(2),
            skills: Some(6),
        },
        requests: 2,
        tokens: Some(tokens),
        cost_micros: Some(84_000),
    };
    Metrics {
        replies: [
            (2, reply(168_400, used(2_100, 160_000, 610), 9_800)),
            (4, reply(36_900, used(4_800, 60_200, 1_240), 21_400)),
        ]
        .into(),
        requests: vec![
            request(2, 1, used(2_100, 160_000, 610), (11_700, 1_900)),
            request(4, 1, used(3_100, 28_400, 420), (9_100, 1_200)),
            request(4, 2, used(1_700, 31_800, 820), (15_300, 1_800)),
        ],
        compactions: vec![Compaction {
            reply: Some(4),
            at: now.saturating_sub(240),
            facts: Compacted {
                cause: Some("auto".into()),
                elapsed_ms: Some(61_400),
                before: Some(168_400),
                after: Some(31_500),
            },
        }],
    }
}

/// The panel beside a thread, and the numbers under its replies.
fn expert(rt: &mut Runtime<Studio>, capture: &mut Capture<'_>) -> Result<()> {
    let thread = rt.state.active.target.thread.context("Missing thread")?;
    rt.update(move |s, tx| {
        if let Some(history) = s.data.histories.get_mut(&thread) {
            history.metrics = metrics(clock::unix());
            history.firsts.insert(
                2,
                FirstRequest {
                    tokens: 24_600,
                    lean: false,
                },
            );
        }
        tx.settle();
    });
    crate::check::beside(rt, crate::side::Tab::Tokens);
    settle(rt);
    capture(rt, "expert", 1420, 900)?;
    timeline(rt, thread, capture)
}

fn calls() -> Vec<Tool> {
    let done = ToolState::Completed;
    let items = [
        ("Read", done, "/work/harbor/session.rs", "", ""),
        ("Read", done, "/work/harbor/queue.rs", "", ""),
        ("Read", done, "/work/harbor/README.md", "", ""),
        (
            "TodoWrite",
            done,
            "✓ Find the lock\n◉ Fix it\n○ Test it",
            "",
            "",
        ),
        (
            "Bash",
            ToolState::Failed,
            "cargo test session",
            "running 3 tests\ntest keeps_order ... FAILED\n\nfailures:\n    keeps_order",
            "",
        ),
        (
            "Edit",
            done,
            "/work/harbor/session.rs",
            "",
            " fn next(&mut self) {\n-    self.queue.pop()\n+    self.queue.pop_front()\n }",
        ),
        (
            "Agent",
            done,
            "Check the other callers",
            "None depend on the order.",
            "",
        ),
        ("WebFetch", done, "https://doc.rust-lang.org/std/", "", ""),
        ("Bash", done, "cargo test session", "3 passed", ""),
    ];
    let tools = (1_u32..).zip(items);
    tools
        .map(|(number, (name, state, input, output, diff))| {
            let mut tool = Tool::new(name, state).carry(input, output).changed(diff);
            tool.number = number;
            tool.elapsed_ms = Some(number.saturating_pow(2).saturating_mul(170));
            tool
        })
        .collect()
}

fn story(now: i64) -> Vec<Happened> {
    let event = |id, kind, title: &str, detail: &str| Happened {
        id,
        after: Some(4),
        kind,
        title: title.into(),
        detail: detail.into(),
        at: now.saturating_sub(120).saturating_add(id),
    };
    vec![
        event(1, Kind::ActionRan, "Ran Action count-lines", "142 lines"),
        event(
            2,
            Kind::Improvement,
            "Self-improvement run checked this reply",
            "It verified the reply as an example for name-branch.",
        ),
        event(3, Kind::ActionLearned, "Learned Action name-branch", ""),
        event(
            4,
            Kind::SkillCreated,
            "Created skill queue-order",
            "# Queue order",
        ),
        event(5, Kind::SkillUndone, "Rolled back skill queue-order", ""),
    ]
}

/// Tool calls, changed lines and what `BooCode` did, in the conversation.
fn timeline(rt: &mut Runtime<Studio>, thread: i64, capture: &mut Capture<'_>) -> Result<()> {
    click(rt, "side")?;
    rt.update(move |s, tx| {
        let now = clock::unix();
        if let Some(history) = s.data.histories.get_mut(&thread) {
            history.story = story(now);
            history.times = [(3, now.saturating_sub(320)), (4, now.saturating_sub(200))].into();
            let turn = "ab".repeat(16);
            let edits = Edits {
                added: 1,
                removed: 1,
            };
            history.edits.insert(turn.clone(), edits);
            if let Some(reply) = history.messages.iter_mut().find(|m| m.id == 4) {
                reply.body = "Fixed. The queue keeps its order again.".into();
                reply.work = Some(Work {
                    turn,
                    elapsed_ms: 72_000,
                    tools: 9,
                    issues: 1,
                });
            }
        }
        s.work.show(4, calls());
        tx.settle();
    });
    settle(rt);
    for (key, opened) in [
        ("calls-4-0-group", "calls-4-1"),
        ("story-2", "story-2-body"),
    ] {
        click(rt, key)?;
        settle(rt);
        anyhow::ensure!(rt.find(opened).is_some(), "{key} did not open");
        click(rt, key)?;
        settle(rt);
        anyhow::ensure!(rt.find(opened).is_none(), "{key} did not close");
    }
    click(rt, "calls-4-4")?;
    settle(rt);
    click(rt, "calls-4-5")?;
    settle(rt);
    capture(rt, "timeline", 1420, 900)
}

fn menus(rt: &mut Runtime<Studio>, id: i64, capture: &mut Capture<'_>) -> Result<()> {
    click(rt, &format!("thread-more-{id}"))?;
    settle(rt);
    click(rt, "thread-menu-snooze")?;
    settle(rt);
    capture(rt, "thread-menu", 1420, 900)?;
    anyhow::ensure!(rt.find("thread-submenu").is_some(), "Missing snooze menu");
    click(rt, "thread-menu-rename")?;
    settle(rt);
    capture(rt, "thread-rename", 1420, 900)?;
    rt.update(|s, tx| {
        s.thread_input(Input::Cancel, tx);
        s.thread_input(Input::Project(Some(1)), tx);
        tx.settle();
    });
    settle(rt);
    capture(rt, "project-menu", 1420, 900)
}

fn dialog(rt: &mut Runtime<Studio>, id: i64, capture: &mut Capture<'_>) -> Result<()> {
    rt.update(move |s, tx| {
        s.thread_input(Input::Ask(id), tx);
        tx.settle();
    });
    settle(rt);
    capture(rt, "thread-delete", 1420, 900)?;
    click(rt, "thread-delete-cancel")
}
