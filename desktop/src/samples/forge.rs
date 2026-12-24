//! Render captures of the Pull requests and Issues pages and of the GitHub
//! account in Settings, with made-up repositories. Nothing here runs `gh`.
use super::{conversation, fixture};
use crate::{
    Action, Panel, Studio,
    forge::{Facet, Input, Menu, Open, Spot, Tab, account},
};
use anyhow::Result;
use omarchycode::github::{
    Method, Verdict,
    forge::{
        Access, Board, Check, CheckState, Commit, Draft, File, Item, Kind, Label, Line, Mark, Note,
        NoteKind, Person, Phase, Remark, Report, Reviewer, Rollup, Source, Trouble,
        Verdict as Decision,
        profile::{Account, Code, Profile},
    },
};
use rune::{Runtime, TextEdit};

const DAY: i64 = 86_400;

fn person(login: &str) -> Person {
    Person {
        login: login.into(),
        avatar: None,
        bot: login.ends_with("bot"),
    }
}

fn label(name: &str, color: u32) -> Label {
    Label {
        name: name.into(),
        color: Some(color),
    }
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|t| i64::try_from(t.as_secs()).ok())
        .unwrap_or_default()
}

/// The time this many seconds before now.
fn ago(seconds: i64) -> i64 {
    now().saturating_sub(seconds)
}

fn pull(number: u64, title: &str, author: &str, change: impl FnOnce(&mut Item)) -> Item {
    let mut item = Item {
        kind: Kind::Pull,
        id: format!("P{number}"),
        repo: "harbor/app".into(),
        number,
        title: title.into(),
        url: format!("https://github.com/harbor/app/pull/{number}"),
        author: Some(person(author)),
        created: ago(6 * DAY),
        updated: ago(i64::try_from(number)
            .unwrap_or_default()
            .saturating_mul(610)),
        base: "main".into(),
        head: "drafts/restore-selection".into(),
        added: number.saturating_mul(3) % 290,
        removed: number % 31,
        files: 4,
        ..Item::default()
    };
    change(&mut item);
    item
}

fn pulls() -> Vec<Item> {
    vec![
        pull(
            128,
            "Restore draft, cursor and selection in split panes",
            "mira",
            |i| {
                i.checks = Some(Rollup::Passing);
                i.verdict = Some(Decision::Approved);
                i.labels = vec![label("editor", 0x001d_76db), label("ready", 0x000e_8a16)];
            },
        ),
        pull(
            131,
            "Load project thumbnails from the cache first",
            "mira",
            |i| {
                i.checks = Some(Rollup::Failing);
                i.labels = vec![label("performance", 0x00fb_ca04)];
            },
        ),
        pull(126, "Trace the first frame on a cold start", "tomas", |i| {
            i.asked = true;
            i.checks = Some(Rollup::Pending);
        }),
        pull(
            119,
            "Search offline when the network is gone",
            "tomas",
            |i| {
                i.asked = true;
                i.conflicting = true;
                i.labels = vec![
                    label("search", 0x00c5_def5),
                    label("offline", 0x00d4_c5f9),
                    label("needs docs", 0x00e9_9695),
                ];
                i.more_labels = 2;
            },
        ),
        pull(122, "Bump the image decoder", "renovate-bot", |i| {
            i.repo = "harbor/site".into();
            i.private = true;
            i.checks = Some(Rollup::Passing);
        }),
        pull(117, "Sketch a new command menu", "ines", |i| {
            i.phase = Phase::Draft;
        }),
        pull(115, "Name every icon button", "ines", |i| {
            i.verdict = Some(Decision::ReviewRequired);
            i.checks = Some(Rollup::Passing);
        }),
    ]
}

fn issue(number: u64, title: &str, author: &str, change: impl FnOnce(&mut Item)) -> Item {
    pull(number, title, author, |i| {
        i.kind = Kind::Issue;
        i.id = format!("I{number}");
        i.url = format!("https://github.com/harbor/app/issues/{number}");
        change(i);
    })
}

fn issues() -> Vec<Item> {
    vec![
        issue(127, "Selection is lost when a pane closes", "tomas", |i| {
            i.labels = vec![label("bug", 0x00d7_3a4a), label("editor", 0x001d_76db)];
            i.assignees = vec![person("mira"), person("ines")];
            i.comments = 4;
        }),
        issue(124, "Offline search misses attachments", "ines", |i| {
            i.labels = vec![label("bug", 0x00d7_3a4a)];
            i.comments = 1;
        }),
        issue(121, "Let the sidebar remember its width", "mira", |i| {
            i.repo = "harbor/site".into();
            i.labels = vec![label("enhancement", 0x00a2_eeef)];
        }),
        issue(110, "Windows build prints a warning", "tomas", |i| {
            i.phase = Phase::Completed;
        }),
        issue(102, "Support a second theme file", "ines", |i| {
            i.phase = Phase::Dropped;
        }),
    ]
}

fn board(rows: Vec<Item>) -> Board {
    let source = |repo: &str, project, name: &str| Source {
        repo: repo.into(),
        project,
        name: name.into(),
        root: format!("/work/{name}"),
    };
    Board {
        viewer: "mira".into(),
        sources: vec![
            source("harbor/app", 1, "Harbor"),
            source("harbor/site", 2, "Atlas"),
        ],
        total: 7,
        rows,
        ..Board::default()
    }
}

fn note(id: &str, author: &str, kind: NoteKind, hours: i64, body: &str) -> Note {
    Note {
        id: id.into(),
        author: Some(person(author)),
        body: body.into(),
        at: ago(hours.saturating_mul(3_600)),
        url: "https://github.com/harbor/app/pull/128#comment".into(),
        kind,
        hidden: false,
    }
}

fn checks() -> Vec<Check> {
    let check = |name: &str, state, detail: &str| Check {
        name: name.into(),
        detail: Some(detail.into()),
        url: Some("https://github.com/harbor/app/actions/runs/1".into()),
        state,
    };
    vec![
        check("test / linux", CheckState::Passed, "Passed in 4m"),
        check("test / windows", CheckState::Failed, "Failed in 6m"),
        check("lint", CheckState::Passed, "Passed in 41s"),
    ]
}

fn report(item: Item) -> Report {
    Report {
        viewer: "ines".into(),
        body: "Each pane now restores its **draft, cursor and selection** on its own.\n\n- `session.rs` saves the selection with the text\n- older workspaces still open with the cursor at the end\n\n```rust\ndraft.set_selection(saved.anchor, saved.cursor);\n```\n<!-- template -->".into(),
        access: Access {
            edit: true,
            close: true,
            merge: true,
            arm: true,
            ..Access::default()
        },
        tip: "a".repeat(40),
        methods: vec![Method::Squash, Method::Merge, Method::Rebase],
        reviewers: vec![
            Reviewer {
                person: person("tomas"),
                outcome: Some(NoteKind::Approved),
            },
            Reviewer {
                person: person("ines"),
                outcome: None,
            },
        ],
        checks: checks(),
        notes: vec![
            note("n1", "tomas", NoteKind::Comment, 30, "Does this also cover a pane that was closed before the restart?"),
            note("n2", "mira", NoteKind::Comment, 28, "Yes, closed panes keep their draft in `workspace.json` too."),
            note("n3", "tomas", NoteKind::Approved, 5, ""),
        ],
        remarks: vec![Remark {
            id: "t1".into(),
            path: "src/session.rs".into(),
            line: Some(42),
            before: false,
            resolved: false,
            outdated: false,
            can_resolve: true,
            notes: vec![note("n4", "tomas", NoteKind::Comment, 6, "The anchor can be past the end when the text was cut. Clamp it?")],
        }],
        commits: vec![
            Commit {
                short: "9f31c2a".into(),
                title: "save the selection with each draft".into(),
                author: Some(person("mira")),
                at: ago(40 * 3_600),
                url: "https://github.com/harbor/app/commit/9f31c2a".into(),
            },
            Commit {
                short: "c07be11".into(),
                title: "open older workspaces with the cursor at the end".into(),
                author: Some(person("mira")),
                at: ago(29 * 3_600),
                url: "https://github.com/harbor/app/commit/c07be11".into(),
            },
        ],
        item,
        ..Report::default()
    }
}

fn patch() -> Vec<Line> {
    let line = |mark, old: u64, new: u64, text: &str| Line {
        mark,
        old: (old > 0).then_some(old),
        new: (new > 0).then_some(new),
        text: text.into(),
    };
    vec![
        line(
            Mark::Hunk,
            0,
            0,
            "@@ -38,5 +38,7 @@ fn restore(saved: &Saved) -> TextEdit {",
        ),
        line(
            Mark::Same,
            38,
            38,
            "fn restore(saved: &Saved) -> TextEdit {",
        ),
        line(
            Mark::Removed,
            39,
            0,
            "    TextEdit::new(saved.text.clone())",
        ),
        line(
            Mark::Added,
            0,
            39,
            "    let mut draft = TextEdit::new(saved.text.clone());",
        ),
        line(Mark::Added, 0, 40, "    let end = saved.text.len();"),
        line(
            Mark::Added,
            0,
            41,
            "    let anchor = saved.anchor.min(end);",
        ),
        line(
            Mark::Added,
            0,
            42,
            "    draft.set_selection(anchor, saved.cursor);",
        ),
        line(Mark::Added, 0, 43, "    draft"),
        line(Mark::Same, 40, 44, "}"),
    ]
}

fn files() -> Vec<File> {
    vec![
        File {
            path: "src/session.rs".into(),
            status: "modified".into(),
            added: 3,
            removed: 1,
            lines: patch(),
            ..File::default()
        },
        File {
            path: "assets/preview.png".into(),
            status: "added".into(),
            ..File::default()
        },
    ]
}

fn show(rt: &mut Runtime<Studio>, change: impl FnOnce(&mut Studio) + 'static) {
    rt.update(|s, tx| {
        change(s);
        tx.settle();
    });
    for _ in 0..4 {
        rt.frame(0.04);
    }
}

fn opened(report: Report) -> Open {
    Open {
        repo: report.item.repo.clone(),
        number: report.item.number,
        report: Some(report),
        newest: true,
        ..Open::default()
    }
}

type Shot<'a> = &'a mut dyn FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>;

pub fn forge_samples(
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<()>,
) -> Result<()> {
    for theme in ["black", "light"] {
        let dir = tempfile::tempdir()?;
        fixture(&dir, theme)?;
        let mut rt = conversation(&dir, (1420., 900.))?;
        show(&mut rt, |s| {
            s.panel = Some(Panel::Pulls);
            s.forge.pulls.board = Some(board(pulls()));
        });
        capture(&mut rt, &format!("pulls-{theme}"), 1420, 900)?;
        show(&mut rt, |s| {
            s.forge.pulls.open = pulls().into_iter().next().map(|i| opened(report(i)));
        });
        capture(&mut rt, &format!("pull-{theme}"), 1420, 900)?;
        if theme == "black" {
            pull_samples(&mut rt, capture)?;
        }
        show(&mut rt, |s| {
            s.panel = Some(Panel::Issues);
            s.forge.issues.board = Some(board(issues()));
            s.forge.issues.open = issues().into_iter().next().map(|i| {
                let mut found = report(i);
                found.linked = pulls().into_iter().take(1).collect();
                found.remarks.clear();
                opened(found)
            });
        });
        capture(&mut rt, &format!("issues-{theme}"), 1420, 900)?;
        account_samples(&mut rt, theme, capture)?;
    }
    small_samples(capture)
}

fn pull_samples(rt: &mut Runtime<Studio>, capture: Shot<'_>) -> Result<()> {
    show(rt, |s| {
        s.forge.pulls.menu = Some(Menu::Filters(Some(Facet::Review)));
    });
    capture(rt, "pull-filters", 1420, 900)?;
    show(rt, |s| s.forge.pulls.menu = Some(Menu::More));
    capture(rt, "pull-more", 1420, 900)?;
    show(rt, |s| {
        s.forge.pulls.menu = None;
        if let Some(open) = &mut s.forge.pulls.open {
            open.tab = Tab::Timeline;
        }
    });
    capture(rt, "pull-timeline", 1420, 900)?;
    show(rt, |s| {
        if let Some(open) = &mut s.forge.pulls.open {
            open.tab = Tab::Code;
            open.files = Some(Ok(files()));
            open.spot = Some(Spot {
                path: "src/session.rs".into(),
                line: 41,
                before: false,
            });
            open.drafts = vec![Draft {
                path: "src/session.rs".into(),
                line: 39,
                before: false,
                body: "Could this stay one line?".into(),
            }];
            open.composer = true;
            open.reviewing = true;
            open.verdict = Some(Verdict::RequestChanges);
            open.summary = TextEdit::new("Close. One edge case is left.");
        }
    });
    capture(rt, "pull-review", 1420, 900)
}

fn account_samples(rt: &mut Runtime<Studio>, theme: &str, capture: Shot<'_>) -> Result<()> {
    let login = |login: &str, active| Account {
        login: login.into(),
        active,
        valid: true,
        variable: None,
    };
    let known = Profile {
        version: Some("2.108.0".into()),
        accounts: vec![login("mira", true), login("mira-work", false)],
        name: Some("Mira Holt".into()),
        avatar: None,
    };
    show(rt, |s| {
        s.panel = Some(Panel::Settings);
        s.section = crate::settings::Page::Source;
        s.forge.account.profile = Some(Ok(known));
    });
    capture(rt, &format!("github-account-{theme}"), 1420, 900)?;
    show(rt, |s| {
        s.forge.account.profile = Some(Ok(Profile {
            version: Some("2.108.0".into()),
            ..Profile::default()
        }));
        s.forge.account.waiting = Some(std::sync::Arc::default());
        s.forge.account.code = Some(Code {
            code: "7K2M-Q9XD".into(),
            url: "https://github.com/login/device",
        });
    });
    capture(rt, &format!("github-sign-in-{theme}"), 1420, 900)?;
    show(rt, |s| s.forge.account = account::State::default());
    Ok(())
}

/// A narrow window, and what a signed-out person sees.
fn small_samples(capture: Shot<'_>) -> Result<()> {
    let dir = tempfile::tempdir()?;
    fixture(&dir, "black")?;
    let mut rt = conversation(&dir, (680., 640.))?;
    show(&mut rt, |s| {
        s.panel = Some(Panel::Pulls);
        s.forge.pulls.error = Some(Trouble::SignedOut);
    });
    capture(&mut rt, "compact-pulls-signed-out", 680, 640)?;
    show(&mut rt, |s| {
        s.forge.pulls.error = None;
        s.forge.pulls.board = Some(board(pulls()));
    });
    capture(&mut rt, "compact-pulls", 680, 640)?;
    rt.update(|s, tx| {
        s.act(
            Action::Forge(Input::Open(Kind::Pull, "harbor/app".into(), 131)),
            tx,
        );
        if let Some(open) = &mut s.forge.pulls.open {
            open.report = pulls().into_iter().nth(1).map(report);
            open.checks = true;
        }
        tx.settle();
    });
    for _ in 0..4 {
        rt.frame(0.04);
    }
    capture(&mut rt, "compact-pull", 680, 640)
}
