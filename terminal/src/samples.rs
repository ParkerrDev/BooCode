//! An invented screen with every state in it, for tests and pictures.
use crate::{
    model::{
        Aside, Ask, Card, Changed, Entry, Focus, Meter, Page, Pane, PaneKey, Rail, Screen, State,
        Step, StepKind, TaskState, Write,
    },
    pages::{Changes, Kinds, Usage, Used},
};

/// Everything at once: threads in every state, a conversation and its panel.
pub fn screen() -> Screen {
    Screen {
        page: Page::Threads,
        focus: Focus::Write,
        rail: rail(),
        rail_shown: true,
        panes: vec![pane()],
        active: 0,
        zoom: false,
        aside: aside(),
        aside_shown: true,
        beat: 3,
    }
}

/// The same with nothing in it yet.
pub fn empty() -> Screen {
    let mut screen = screen();
    screen.rail.cards.clear();
    screen.rail.meters.clear();
    screen.rail.projects.clear();
    screen.panes.clear();
    screen.aside = Aside::default();
    screen
}

/// The same with this many threads.
pub fn many(count: usize) -> Screen {
    let mut screen = screen();
    let kinds = screen.rail.cards.clone();
    let copies = kinds.iter().cycle().take(count).zip(1..);
    screen.rail.cards = copies
        .map(|(card, id)| Card {
            id,
            parent: None,
            title: format!("{} {id}", card.title),
            ..card.clone()
        })
        .collect();
    screen
}

fn card(id: i64, title: &str, project: &str, state: State, time: &str) -> Card {
    Card {
        id,
        title: title.to_owned(),
        project: project.to_owned(),
        agent: if id % 4 == 1 { "codex" } else { "claude" }.to_owned(),
        branch: Some("master".to_owned()),
        state,
        time: time.to_owned(),
        ..Card::default()
    }
}

pub fn cards() -> Vec<Card> {
    use State::{Failed, Fresh, Idle, Waiting, Working};
    let mut cards = vec![
        Card {
            branch: Some("index-orders".to_owned()),
            pull: Some("#31".to_owned()),
            tasks: Some((3, 5)),
            ..card(1, "Speed up checkout queries", "orchard", Waiting, "9m")
        },
        Card {
            branch: Some("port-env".to_owned()),
            tasks: Some((2, 4)),
            issue: Some("1 issue".to_owned()),
            pull: Some("#42".to_owned()),
            ..card(
                2,
                "Read the port from the environment",
                "orchard",
                Working,
                "1m",
            )
        },
        Card {
            parent: Some(2),
            ..card(3, "Check the deploy scripts", "orchard", Working, "48s")
        },
        Card {
            parent: Some(2),
            ..card(4, "Find every use of the port", "orchard", Idle, "6m")
        },
        Card {
            computer: Some("Studio".to_owned()),
            branch: Some("receipts-dark".to_owned()),
            ..card(5, "Dark mode for receipts", "lantern", Fresh, "14m")
        },
        Card {
            computer: Some("Studio".to_owned()),
            branch: Some("webhooks".to_owned()),
            tasks: Some((1, 6)),
            ..card(6, "Retry failed webhooks", "lantern", Working, "6m")
        },
        card(7, "Run the tests on Node 22", "orchard", Failed, "11m"),
    ];
    cards.extend(quiet());
    cards
}

fn quiet() -> Vec<Card> {
    use State::{Draft, Idle};
    vec![
        Card {
            branch: None,
            ..card(8, "How do tides work?", "", Idle, "1h")
        },
        Card {
            branch: Some("i18n".to_owned()),
            ..card(9, "領収書の日本語訳を直す 🎏", "lantern", Idle, "2h")
        },
        card(10, "Notes for the release", "orchard", Draft, "3h"),
        Card {
            settled: true,
            ..card(11, "Upgrade to Node 24", "orchard", Idle, "5h")
        },
        Card {
            settled: true,
            ..card(12, "Trim the Docker image", "orchard", Idle, "2d")
        },
        Card {
            snoozed: true,
            ..card(13, "Look at the slow test again", "lantern", Idle, "1d")
        },
    ]
}

fn rail() -> Rail {
    Rail {
        computer: "Desk".to_owned(),
        cards: cards(),
        at: 1,
        top: 0,
        meters: meters(),
        projects: [(1, "orchard"), (2, "lantern"), (3, "meadow")]
            .map(|(id, name)| (id, name.to_owned()))
            .into(),
        ..Rail::default()
    }
}

fn meter(account: &str, window: &str, used: f32, resets: Option<&str>) -> Meter {
    Meter {
        account: account.to_owned(),
        window: window.to_owned(),
        used,
        resets: resets.map(str::to_owned),
    }
}

/// `used` runs from 0 to 1.
pub fn meters() -> Vec<Meter> {
    vec![
        meter("Claude", "5h", 0.41, Some("2h")),
        meter("Claude", "week", 0.78, Some("3d")),
        meter("Codex", "5h", 0.0, None),
        meter("Codex", "week", 0.96, Some("19h")),
    ]
}

fn step(kind: StepKind, title: &str, output: &str) -> Step {
    Step {
        kind,
        title: title.to_owned(),
        output: output.to_owned(),
        ..Step::default()
    }
}

fn said(id: i64, body: &str) -> Entry {
    Entry::Said {
        id,
        body: body.to_owned(),
        files: Vec::new(),
    }
}

fn reply(id: i64, body: &str) -> Entry {
    Entry::Reply {
        id,
        body: body.to_owned(),
    }
}

fn steps(id: i64, open: bool) -> Entry {
    Entry::Steps {
        id,
        steps: vec![
            step(
                StepKind::Search,
                "3000",
                "src/server.ts:12\nREADME.md:31\ndeploy/run.sh:4",
            ),
            step(StepKind::Read, "src/server.ts", ""),
            Step {
                added: 2,
                removed: 1,
                ..step(StepKind::Change, "src/server.ts", "")
            },
            Step {
                open,
                ..step(
                    StepKind::Command,
                    "npm test",
                    "42 passed\n0 failed\nDone in 3.1s",
                )
            },
            Step {
                failed: true,
                ..step(StepKind::Command, "npm run lint", "1 problem in run.sh")
            },
        ],
        open,
    }
}

const FIRST: &str = "The port now comes from `PORT`, and **3000 stays the default**:

```ts
const port = Number(process.env.PORT ?? 3000);
if (Number.isNaN(port)) throw new Error(\"PORT is not a number\");
server.listen(port);
```

- The tests pass a port of their own, so they can run side by side
- A value that is not a number stops the server with a clear message

| Where | Before | After |
|---|---|---|
| server | 3000 | `PORT` or 3000 |
| tests | 3000 | any free port |

See [the guide](https://example.com/ports) for how the deploy sets it.";

pub fn entries() -> Vec<Entry> {
    vec![
        Entry::Said {
            id: 101,
            body: "The server always listens on 3000. Read the port from the environment, and keep 3000 as the default.".to_owned(),
            files: vec!["notes/ports.md".to_owned()],
        },
        steps(102, false),
        reply(103, FIRST),
        Entry::Handoff("Claude Opus 5.6".to_owned()),
        said(104, "Does the deploy script need to know? 日本語も少し 👩‍💻"),
        reply(
            105,
            "## The deploy script\n\nIt starts the server without a port, so nothing breaks. I would still pass it on:\n\n1. Read `PORT` in `run.sh`\n2. Hand it to the server\n3. Say so in the README\n\n> One place decides the port, everything else follows it.",
        ),
        steps(106, true),
        Entry::Notice {
            words: "The connection was lost for a moment. It goes on.".to_owned(),
            bad: false,
        },
        said(107, "Add it to the README as well"),
        Entry::Steps {
            id: 108,
            steps: vec![Step {
                running: true,
                ..step(StepKind::Command, "rg -n 3000 README.md docs", "")
            }],
            open: false,
        },
    ]
}

pub fn pane() -> Pane {
    let card = cards().into_iter().nth(1).unwrap_or_default();
    Pane {
        key: PaneKey(1),
        thread: card.id,
        card,
        entries: entries(),
        older: true,
        started: Some(std::time::Instant::now()),
        write: Write::default(),
        queue: vec![
            "Then run the tests once more".to_owned(),
            "And open a pull request".to_owned(),
        ],
        model: "Claude Opus 5.6".to_owned(),
        effort: Some("High".to_owned()),
        access: "Full access".to_owned(),
        context: Some(0.24),
        here: "Desk".to_owned(),
        ..Pane::default()
    }
}

/// The thread that asks before it runs a command.
pub fn asking() -> Pane {
    Pane {
        key: PaneKey(2),
        thread: 1,
        card: cards().into_iter().next().unwrap_or_default(),
        entries: vec![
            said(201, "The checkout page is slow. Find out why."),
            reply(
                202,
                "The query reads every order. An index makes it read nine.",
            ),
        ],
        ask: Some(Ask {
            what: "psql $DATABASE_URL -f migrations/0042_index_orders.sql".to_owned(),
            why: "It adds the index the query needs.".to_owned(),
            ..Ask::default()
        }),
        model: "GPT 6.1 Codex".to_owned(),
        access: "Full access".to_owned(),
        context: Some(0.08),
        here: "Desk".to_owned(),
        ..Pane::default()
    }
}

fn changed(path: &str, added: usize, removed: usize) -> Changed {
    Changed {
        path: path.to_owned(),
        added,
        removed,
    }
}

fn aside() -> Aside {
    let task = |words: &str, state| (words.to_owned(), state);
    Aside {
        folder: "~/code/orchard".to_owned(),
        branch: Some("port-env".to_owned()),
        changed: files(),
        pull: Some((
            "#42".to_owned(),
            "Read the port from the environment".to_owned(),
        )),
        tasks: vec![
            task("Read the port from PORT", TaskState::Done),
            task("Keep 3000 as the default", TaskState::Done),
            task("Say so in the README", TaskState::Running),
            task("Check the deploy scripts", TaskState::Waiting),
        ],
        agents: agents(),
        pull_state: "open".to_owned(),
        pull_link: Some("https://example.com/orchard/pull/42".to_owned()),
        ..Aside::default()
    }
}

/// Agents of the open thread, one of them with an agent of its own.
pub fn agents() -> Vec<Card> {
    use State::{Failed, Idle, Working};
    let own = |parent, card| Card {
        parent: Some(parent),
        ..card
    };
    vec![
        own(
            2,
            card(3, "Check the deploy scripts", "orchard", Working, "48s"),
        ),
        own(3, card(21, "Read run.sh", "orchard", Working, "12s")),
        own(
            2,
            card(4, "Find every use of the port", "orchard", Idle, "6m"),
        ),
        own(
            2,
            card(22, "Run the tests on Node 22", "orchard", Failed, "11m"),
        ),
    ]
}

fn files() -> Vec<Changed> {
    vec![
        changed("src/server.ts", 14, 3),
        changed("README.md", 3, 0),
        changed("deploy/run.sh", 1, 1),
    ]
}

/// A program or a model that was used on most days, at this price for a
/// million tokens.
fn used(at: u32, (name, program): (&str, &str), size: f64, price: f64) -> Used {
    let day = |day: u32| {
        let wave = day.wrapping_mul(37).wrapping_add(at.wrapping_mul(11)) % 23;
        let quiet = day.wrapping_add(at.wrapping_mul(3)).is_multiple_of(7);
        let millions = if quiet { 0 } else { wave.saturating_add(2) };
        let cost = f64::from(millions) * size * price;
        (cost, u64::from(millions).saturating_mul(1_000_000))
    };
    let series: Vec<(f64, u64)> = (0..30).map(day).collect();
    Used {
        name: name.to_owned(),
        program: program.to_owned(),
        cost: Some(series.iter().map(|(cost, _)| cost).sum()),
        tokens: series.iter().map(|(_, tokens)| tokens).sum(),
        series,
    }
}

/// Thirty days of three programs and one that reports no price.
pub fn usage() -> Usage {
    let day = |at: u32| {
        let (month, day) = if at < 8 {
            (11, at.saturating_add(23))
        } else {
            (12, at.saturating_sub(7))
        };
        format!("2026-{month}-{day:02}")
    };
    Usage {
        days: 30,
        periods: (0..30).map(day).collect(),
        programs: vec![
            used(1, ("Claude Code", "claude"), 1.0, 1.4),
            used(2, ("Codex", "codex"), 0.6, 1.1),
            used(3, ("OpenCode", "opencode"), 0.3, 0.9),
            Used {
                cost: None,
                ..used(4, ("Grok", "grok"), 0.0, 0.0)
            },
        ],
        models: vec![
            used(1, ("Claude Opus 5.6", "claude"), 1.0, 1.1),
            used(2, ("GPT 6.1 Codex", "codex"), 0.6, 0.9),
            used(3, ("Gemini 4 Pro", "opencode"), 0.3, 0.9),
            used(5, ("Claude Haiku 5.5", "claude"), 0.3, 0.2),
            used(6, ("GPT 6.1 Mini", "codex"), 0.1, 0.2),
            Used {
                cost: None,
                ..used(4, ("Grok 5", "grok"), 0.0, 0.0)
            },
        ],
        threads: 307,
        replies: 1240,
        kinds: Kinds {
            input: 40_100_000,
            cached: 1_210_000_000,
            written: 61_000_000,
            output: 20_300_000,
        },
        meters: meters(),
        ..Usage::default()
    }
}

const DIFF: &str = "diff --git a/src/server.ts b/src/server.ts
index 41c2..9f0e 100644
--- a/src/server.ts
+++ b/src/server.ts
@@ -8,8 +8,13 @@ import { routes } from \"./routes\";
 const app = createApp();
 routes(app);
 
-// The port is fixed.
-const port = 3000;
-app.listen(port);
+// The person can choose the port, 3000 is the default.
+const port = Number(process.env.PORT ?? 3000);
+if (Number.isNaN(port)) {
+  throw new Error(\"PORT is not a number\");
+}
+app.listen(port, () => {
+  console.log(`listening on ${port}`);
+});
 
 export default app;
diff --git a/README.md b/README.md
--- a/README.md
+++ b/README.md
@@ -29,3 +29,6 @@ npm start
 
 The server listens on 3000.
 
+## Port
+
+Set `PORT` to listen somewhere else. 日本語
diff --git a/deploy/run.sh b/deploy/run.sh
--- a/deploy/run.sh
+++ b/deploy/run.sh
@@ -1,4 +1,4 @@
 #!/bin/sh
 set -eu
 
-npm start
+PORT=\"${PORT:-3000}\" npm start
";

pub fn changes() -> Changes {
    Changes {
        title: "Read the port from the environment".to_owned(),
        files: files(),
        diff: DIFF.to_owned(),
        ..Changes::default()
    }
}
