//! The conversation drawn on a canvas and read back.
use super::{Cache, View, draw, key};
use crate::{
    act::{Act, Over},
    draw::Canvas,
    model::{Card, Entry, Pane, Step, StepKind},
    samples, shots,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::time::{Duration, Instant};

struct Lab {
    pane: Pane,
    cache: Cache,
    size: (u16, u16),
    theme: &'static str,
    focused: bool,
    sides: (bool, bool),
}

impl Lab {
    fn new(pane: Pane, w: u16, h: u16) -> Self {
        Self {
            pane,
            cache: Cache::default(),
            size: (w, h),
            theme: "black",
            focused: false,
            sides: (true, true),
        }
    }

    fn frame(&mut self) -> Canvas {
        let look = shots::look(self.theme);
        let (mut canvas, area) = shots::blank(self.size.0, self.size.1, &look);
        let view = View {
            pane: &self.pane,
            look: &look,
            beat: 3,
            now: self
                .pane
                .started
                .map(|s| s.checked_add(Duration::from_secs(78)).unwrap_or(s)),
            focused: self.focused,
            sides: self.sides,
        };
        self.pane.back = draw(&mut canvas, area, &view, &mut self.cache);
        canvas
    }

    fn text(&mut self) -> String {
        self.frame().text()
    }

    /// Does what the engine would do.
    fn act(&mut self, act: Option<&Act>) {
        match act {
            Some(Act::Scroll(rows)) => {
                let by = usize::try_from(rows.unsigned_abs()).unwrap_or_default();
                self.pane.back = if *rows > 0 {
                    self.pane.back.saturating_add(by)
                } else {
                    self.pane.back.saturating_sub(by)
                };
            }
            Some(Act::Latest) => self.pane.back = 0,
            Some(Act::More { message, step }) => self.cache.more(*message, *step),
            Some(Act::Fold { message, step }) => {
                for entry in &mut self.pane.entries {
                    if let Entry::Steps { id, steps, open } = entry
                        && id == message
                    {
                        match step.and_then(|at| steps.get_mut(at)) {
                            Some(step) => step.open = !step.open,
                            None => *open = !*open,
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn press(&mut self, code: KeyCode) -> Option<Act> {
        let act = key(
            &self.pane,
            &mut self.cache,
            KeyEvent::new(code, KeyModifiers::NONE),
        );
        self.act(act.as_ref());
        act
    }
}

fn reply(body: &str) -> Pane {
    Pane {
        entries: vec![Entry::Reply {
            id: 1,
            body: body.to_owned(),
        }],
        ..Pane::default()
    }
}

/// A thread in which nothing was said yet.
fn new() -> Pane {
    Pane {
        entries: Vec::new(),
        older: false,
        started: None,
        here: "Desk".to_owned(),
        card: Card {
            title: "New thread".to_owned(),
            project: "orchard".to_owned(),
            ..Card::default()
        },
        ..samples::pane()
    }
}

/// The rows of a reply, without the title and the blank rows above.
fn drawn(body: &str, w: u16) -> String {
    let text = Lab::new(reply(body), w, 60).text();
    text.trim_matches('\n').to_owned()
}

const RICH: &str = include_str!("tests/rich.md");
/// Escape sequences, controls, turned text and odd widths.
const HOSTILE: &str = "\u{1b}[31mred\u{1b}[0m \u{1b}]0;title\u{7}after \u{1b}]8;;https://x.test\u{1b}\\link\u{1b}]8;;\u{1b}\\ \u{9b}2Jcleared \u{202e}turned \u{0}nul\u{8} \u{1b}Pq#0;2;0;0;0\u{1b}\\done\n\n```\n\u{1b}[2J\u{1b}[Hcode\u{7}\n```\n\n| a\u{1b}[1m | b |\n|---|---|\n| \u{1b}[5mx | &#27;[31m &#x202e; |\n";

#[test]
fn pictures() {
    for (theme, w, h) in [
        ("dark", 110, 84),
        ("light", 84, 84),
        ("black", 60, 50),
        ("dark", 40, 50),
    ] {
        let mut lab = Lab::new(samples::pane(), w, h);
        lab.theme = theme;
        lab.pane.here = "Desk".to_owned();
        lab.sides = (w > 100, w > 100);
        shots::save(&lab.frame(), &format!("stream-{theme}-{w}"));
    }
    for (theme, w, h) in [("dark", 100, 30), ("light", 60, 14), ("dark", 40, 9)] {
        let mut lab = Lab::new(new(), w, h);
        lab.theme = theme;
        shots::save(&lab.frame(), &format!("stream-new-{theme}-{w}"));
    }
    let mut lab = Lab::new(samples::pane(), 100, 34);
    lab.focused = true;
    let _ = lab.frame();
    for _ in 0..14 {
        let _ = lab.press(KeyCode::Up);
        let _ = lab.frame();
    }
    shots::save(&lab.frame(), "stream-keys");
    let (from, to) = (
        find(&mut lab, "from PORT"),
        find(&mut lab, "is not a number\")"),
    );
    lab.cache.press(from.0, from.1, 1);
    let _ = lab.cache.drag(to.0, to.1);
    lab.pane.entries.push(Entry::Notice {
        words: "The program ended before it answered.".to_owned(),
        bad: true,
    });
    shots::save(&lab.frame(), "stream-selected");
    let mut lab = Lab::new(reply(RICH), 84, 78);
    let _ = lab.frame();
    lab.cache.pointed = Some(0);
    shots::save(&lab.frame(), "stream-rich");
    shots::save(&Lab::new(reply(RICH), 40, 90).frame(), "stream-rich-narrow");
}

#[test]
fn nothing_steers_the_terminal() {
    let step = Step {
        kind: StepKind::Command,
        title: HOSTILE.to_owned(),
        output: HOSTILE.to_owned(),
        open: true,
        failed: true,
        ..Step::default()
    };
    let mut pane = reply(HOSTILE);
    pane.card.title = HOSTILE.to_owned();
    pane.card.project = "\u{1b}[31mred".to_owned();
    pane.started = Some(Instant::now());
    pane.entries.extend([
        Entry::Said {
            id: 2,
            body: HOSTILE.to_owned(),
            files: vec!["a/\u{1b}[31mb.txt".to_owned()],
        },
        Entry::Steps {
            id: 3,
            steps: vec![step.clone(), step],
            open: true,
        },
        Entry::Handoff("\u{1b}[31mmodel".to_owned()),
        Entry::Notice {
            words: HOSTILE.to_owned(),
            bad: true,
        },
    ]);
    let mut lab = Lab::new(pane, 60, 90);
    let canvas = lab.frame();
    let text = canvas.text();
    let odd = |c: char| (c.is_control() && c != '\n') || matches!(c, '\u{202a}'..='\u{202e}');
    assert!(!text.contains(odd), "{text}");
    for words in ["[31m", "]0;title", "2Jcleared", "#0;2", "[H"] {
        let shown = text.replace("&#27;[31m", "");
        assert!(!shown.contains(words), "{words} in {text}");
    }
    assert!(
        text.contains("red after link cleared turned nul done"),
        "{text}"
    );
    let all = lab.cache.slots.len().saturating_sub(1);
    let end = super::select::Spot {
        slot: all,
        row: 0,
        column: 0,
    };
    let words = lab
        .cache
        .between(&lab.pane, super::select::Spot::default(), end);
    assert!(!words.contains(odd));
}

/// However a reply arrives, it looks as if it had come at once.
#[test]
fn a_growing_reply_ends_the_same() {
    let long = "word ".repeat(9000);
    let code = format!("```js\n{}\n```\nafter", "let a=1;".repeat(4000));
    let mut table = "| a | b |\n|---|---|\n".to_owned();
    for n in 0..450 {
        for words in ["| ", &n.to_string(), " | row number |\n"] {
            table.push_str(words);
        }
    }
    let bodies = [RICH, HOSTILE, &long, &code, &table, "a\r\nb\r\n\r\n- c\r\n"];
    for body in bodies {
        for (step, w) in [(1_usize, 50), (7, 33), (999, 80)] {
            let step = if body.len() > 5000 {
                step.max(997)
            } else {
                step
            };
            let mut lab = Lab::new(reply(""), w, 400);
            lab.pane.started = Some(Instant::now());
            let mut at = 0;
            while at < body.len() {
                at = body.ceil_char_boundary(at.saturating_add(step));
                lab.pane.entries = reply(body.get(..at).unwrap_or_default()).entries;
                let _ = lab.frame();
            }
            lab.pane.started = None;
            let grown = lab.text();
            let whole = Lab::new(reply(body), w, 400).text();
            let bare = |text: &str| text.trim_matches('\n').to_owned();
            let (grown, whole) = (bare(&grown), bare(&whole));
            let mut lines = grown.lines().zip(whole.lines());
            let odd = lines.find(|(a, b)| a != b);
            assert_eq!(odd, None, "{step} {w}");
        }
    }
}

/// Rows that were drawn do not change while more text arrives, apart from
/// the paragraph that is being written.
#[test]
fn streaming_does_not_jump() {
    let mut last = 0_usize;
    let mut back = 0_usize;
    for (at, _) in RICH.char_indices().skip(1) {
        let mut lab = Lab::new(reply(RICH.get(..at).unwrap_or_default()), 90, 100);
        lab.pane.started = Some(Instant::now());
        let _ = lab.frame();
        let rows = lab.cache.slots.first().map_or(0, |s| s.doc.rows.len());
        if rows < last {
            back = back.max(last.saturating_sub(rows));
        }
        last = rows;
    }
    // A blank row before a block may come before the block is known.
    assert!(back <= 1, "{back} rows went away again");
    for (part, shown) in [
        ("so **bold wor", "so bold wor"),
        ("run `npm te", "run npm te"),
        ("text\n\n``", "text"),
        ("```rust\nlet a", " │ let a "),
        ("see [the guide](https://exa", "see the guide"),
        ("| Where | Be", "Where │ Be\n ──────┼───"),
        ("| Where | Before |\n|--", "Where │ Before\n ──────┼───────"),
    ] {
        let mut lab = Lab::new(reply(part), 40, 30);
        lab.pane.started = Some(Instant::now());
        let text = lab.text();
        let text = text.trim_matches('\n').trim_end_matches("Working 1m 18s");
        assert!(text.contains(shown), "{part}: {text}");
        assert!(!text.contains(['`', '*', '[']), "{part}: {text}");
    }
}

const BOXED: &str = "text

╭─────────────────────────────────────── copy ─╮
│ x                                            │
│                                              │
│   y                                          │
╰──────────────────────────────────────────────╯

text";

#[test]
fn markdown_reads_well() {
    let cases = [
        ("a * b * c and 2*3*4", "a * b * c and 234"),
        ("snake_case_name and __init__", "snake_case_name and init"),
        ("**a *b* c** \\*not\\* &amp; &lt;b&gt;", "a b c *not* & <b>"),
        ("a\nb  \nc<br>d", "a b\nc\nd"),
        ("`a|b` and ``x ` y``", "a|b and x ` y"),
        (
            "1. a\n2. b\n   more\n\n   para",
            "1. a\n2. b more\n\n   para",
        ),
        ("- a\n  1. b\n- c", "• a\n  1. b\n• c"),
        ("Title\n===\nwords", "Title\nwords"),
        ("> a\n> b\n\nc", "│ a b\n\nc"),
        ("text\n```\nx\n\n  y\n```\ntext", BOXED),
        ("# One\ntext\n\n\n\ntext", "One\ntext\n\ntext"),
        ("| a |\n|---|\n| b \\| c |", "a\n─────\nb | c"),
        ("-not a list\n#nor a head", "-not a list #nor a head"),
        (
            "![a picture](x.png) (https://a.test/b_(c)).",
            "a picture (https://a.test/b_(c)).",
        ),
    ];
    for (body, shown) in cases {
        let text = drawn(body, 50);
        let lines = text.lines().map(str::trim_end).collect::<Vec<_>>();
        assert_eq!(
            lines.join("\n"),
            format!(" {}", shown.replace('\n', "\n ")).replace("\n \n", "\n\n"),
            "{body}"
        );
    }
}

/// Every width, down to nothing, and nothing over the edge.
#[test]
fn it_wraps_at_any_width() {
    let odd = format!(
        "{} 日本語の長い文章がここに続きます。{} 👩‍💻👨‍👩‍👧‍👦🇯🇵 e\u{301}e\u{301}\ta\tb\n\n- {}\n\n```\n\t{}\n```\n\n{RICH}",
        "x".repeat(300),
        "語".repeat(90),
        "y".repeat(200),
        "日z".repeat(80),
    );
    let mut pane = reply(&odd);
    pane.entries.extend(samples::entries());
    pane.started = Some(Instant::now());
    pane.older = true;
    for w in 0..130 {
        for h in [0, 1, 2, 5, 40] {
            let mut lab = Lab::new(pane.clone(), w, h);
            let _ = lab.frame();
            lab.pane.back = 100_000;
            let _ = lab.frame();
            let width = lab.cache.width;
            for slot in lab.cache.slots.iter().filter(|_| width > 12) {
                // Notes of its own are cut by the canvas.
                let own = slot.key.message().is_none();
                let noted = |at: usize| slot.doc.presses.iter().any(|(row, _)| *row == at);
                let rows = slot.doc.rows.iter().enumerate();
                for (_, row) in rows.filter(|(at, _)| !own && !noted(*at)) {
                    let pieces = slot.doc.pieces(row);
                    let wide: u16 = pieces.iter().map(|p| p.width(&slot.doc.text)).sum();
                    let words: Vec<&str> = pieces.iter().map(|p| p.words(&slot.doc.text)).collect();
                    assert!(wide <= width, "{wide} in {width}: {words:?}");
                }
            }
        }
    }
}

fn find(lab: &mut Lab, words: &str) -> (u16, u16) {
    let text = lab.text();
    let row = text.lines().position(|l| l.contains(words)).unwrap_or(999);
    let line = text.lines().nth(row).unwrap_or_default();
    let at = line.find(words).unwrap_or_default();
    let x = crate::draw::columns(line.get(..at).unwrap_or_default());
    (x, u16::try_from(row).unwrap_or_default())
}

fn dragged(body: &str, w: u16, from: &str, to: &str) -> String {
    let mut lab = Lab::new(reply(body), w, 60);
    let (a, b) = (find(&mut lab, from), find(&mut lab, to));
    lab.cache.press(a.0, a.1, 1);
    let end =
        b.0.saturating_add(crate::draw::columns(to))
            .saturating_sub(1);
    let _ = lab.cache.drag(end, b.1);
    lab.cache.selection(&lab.pane).unwrap_or_default()
}

#[test]
fn what_is_copied_is_what_was_written() {
    let body = "The port comes from `PORT` and nothing else, so the words of this line wrap.\n\n- one\n- two with **bold** words\n\n```sh\nif true; then\n\techo aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n\n  fi\n```\n\n| a | b |\n|---|---|\n| 1 | **2** |\n| 3 | 4 |\n\nend";
    assert_eq!(
        dragged(body, 30, "The port", "wrap."),
        "The port comes from PORT and nothing else, so the words of this line wrap."
    );
    assert_eq!(
        dragged(body, 60, "one", "bold words"),
        "one\n- two with bold words"
    );
    assert_eq!(
        dragged(body, 30, "if true", "fi"),
        "if true; then\n\techo aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n\n  fi"
    );
    assert_eq!(
        dragged(body, 60, "a │ b", "4"),
        "| a | b |\n|---|---|\n| 1 | **2** |\n| 3 | 4 |"
    );
    assert_eq!(dragged(body, 60, "3 │ 4", "4"), "3 4");
    assert_eq!(dragged("日本語です", 60, "本", "語"), "本語");
}

#[test]
fn clicks_take_a_word_and_a_line() {
    let body =
        "Look at src/main.rs. It is a line that wraps around at this width, twice even.\n\nnext";
    let mut lab = Lab::new(reply(body), 34, 30);
    let at = find(&mut lab, "main");
    lab.cache.press(at.0, at.1, 2);
    assert_eq!(
        lab.cache.selection(&lab.pane).as_deref(),
        Some("src/main.rs")
    );
    lab.cache.press(at.0, at.1, 3);
    let line = body.lines().next();
    assert_eq!(lab.cache.selection(&lab.pane).as_deref(), line);
    // A selection stays on its words when older messages come in above.
    lab.pane.entries.insert(0, Entry::Handoff("x".to_owned()));
    let _ = lab.frame();
    assert_eq!(lab.cache.selection(&lab.pane).as_deref(), line);
    assert_eq!(
        lab.press(KeyCode::Char('q')),
        Some(Act::Quote(line.unwrap_or_default().to_owned()))
    );
    lab.cache.press(at.0, at.1, 1);
    assert!(!lab.cache.selects());
}

/// Messages of a few lines, every third one with a step.
fn many(count: i64) -> Pane {
    let body = |n: i64| format!("Reply {n}.\n\n{RICH}");
    let entries = (0..count).map(|n| match n % 3 {
        0 => Entry::Said {
            id: n.saturating_add(1),
            body: format!("Question {n}"),
            files: Vec::new(),
        },
        1 => Entry::Steps {
            id: n.saturating_add(1),
            steps: vec![
                Step {
                    title: format!("cmd {n}"),
                    output: "out\n".repeat(40),
                    kind: StepKind::Command,
                    ..Step::default()
                };
                3
            ],
            open: false,
        },
        _ => Entry::Reply {
            id: n.saturating_add(1),
            body: body(n),
        },
    });
    Pane {
        entries: entries.collect(),
        ..Pane::default()
    }
}

#[test]
fn the_view_holds_still() {
    let mut lab = Lab::new(many(60), 80, 30);
    lab.pane.started = Some(Instant::now());
    let _ = lab.frame();
    lab.act(Some(&Act::Scroll(50)));
    let body = |text: &str| text.lines().take(29).map(str::to_owned).collect::<Vec<_>>();
    let before = lab.text();
    assert!(before.contains("↓ latest"));
    let below = lab.pane.back;
    lab.pane.entries.push(Entry::Reply {
        id: 900,
        body: "new\n\nwords".to_owned(),
    });
    let after = lab.text();
    assert_eq!(body(&before), body(&after));
    assert!(after.contains("new messages below"));
    assert!(lab.pane.back > below);
    // Older messages come in above.
    let mut older = many(20).entries;
    for entry in &mut older {
        if let Entry::Said { id, .. } | Entry::Reply { id, .. } | Entry::Steps { id, .. } = entry {
            *id = id.saturating_sub(5000);
        }
    }
    older.append(&mut lab.pane.entries);
    lab.pane.entries = older;
    assert_eq!(body(&after), body(&lab.text()));
    // Up and down again is the same place.
    for (rows, times) in [(7, 20), (-7, 20)] {
        for _ in 0..times {
            lab.act(Some(&Act::Scroll(rows)));
            let _ = lab.frame();
        }
    }
    assert_eq!(body(&after), body(&lab.text()));
    // Another width keeps the words at the top.
    lab.act(Some(&Act::Latest));
    assert!(lab.text().contains("Working"));
    assert_eq!(lab.pane.back, 0);
}

#[test]
fn opening_a_step_keeps_its_line() {
    let mut lab = Lab::new(many(8), 80, 30);
    let _ = lab.frame();
    lab.pane.entries.push(Entry::Reply {
        id: 90,
        body: "short\n\nand\n\nthree".to_owned(),
    });
    let at = find(&mut lab, "Ran 3 commands");
    lab.act(Some(&Act::Fold {
        message: 8,
        step: None,
    }));
    assert_eq!(find(&mut lab, "Ran 3 commands"), at);
    lab.act(Some(&Act::Fold {
        message: 8,
        step: Some(1),
    }));
    let text = lab.text();
    assert_eq!(find(&mut lab, "Ran 3 commands"), at, "{text}");
    assert!(text.contains("28 more lines"), "{text}");
    lab.act(Some(&Act::More {
        message: 8,
        step: Some(1),
    }));
    let _ = lab.frame();
    lab.act(Some(&Act::Latest));
    assert!(lab.text().contains("Show less"));
    lab.act(Some(&Act::Fold {
        message: 8,
        step: Some(1),
    }));
    lab.act(Some(&Act::Fold {
        message: 8,
        step: None,
    }));
    assert_eq!(find(&mut lab, "Ran 3 commands"), at);
}

#[test]
fn keys_walk_the_messages() {
    let mut lab = Lab::new(many(9), 80, 30);
    lab.focused = true;
    let _ = lab.frame();
    let mut seen = std::collections::BTreeSet::new();
    let mut tops = 0;
    for _ in 0..400 {
        let act = lab.press(KeyCode::Up);
        let _ = lab.frame();
        if let Some(Act::Copy(words)) = lab.press(KeyCode::Char('c')) {
            seen.insert(words.lines().next().unwrap_or_default().to_owned());
        }
        if act == Some(Act::Scroll(i32::MAX)) {
            tops = 1;
            break;
        }
    }
    assert_eq!(tops, 1, "the first message was not reached");
    for words in ["Question 0", "Reply 2.", "Question 6", "Reply 8.", "cmd 1"] {
        assert!(seen.contains(words), "{words} in {seen:?}");
    }
    assert_eq!(
        lab.press(KeyCode::Char('r')),
        Some(Act::Reuse { message: 1 })
    );
    assert_eq!(
        lab.press(KeyCode::Char('f')),
        Some(Act::Fork {
            thread: 0,
            message: 1
        })
    );
    let _ = lab.press(KeyCode::Down);
    assert_eq!(
        lab.press(KeyCode::Enter),
        Some(Act::Fold {
            message: 2,
            step: None
        })
    );
    let _ = lab.frame();
    let _ = lab.press(KeyCode::Down);
    assert_eq!(
        lab.press(KeyCode::Char('o')),
        Some(Act::Fold {
            message: 2,
            step: Some(0)
        })
    );
    for _ in 0..400 {
        let _ = lab.press(KeyCode::Down);
        let _ = lab.frame();
    }
    assert_eq!(lab.pane.back, 0);
}

#[test]
fn links_and_buttons_answer_the_mouse() {
    let mut lab = Lab::new(samples::pane(), 84, 70);
    let at = find(&mut lab, "the guide");
    let link = Act::Link("https://example.com/ports".to_owned());
    assert_eq!(lab.frame().hit(at.0, at.1), Some(&link));
    let at = find(&mut lab, "const port");
    lab.cache.press(at.0, at.1, 1);
    let at = find(&mut lab, " copy ");
    let canvas = lab.frame();
    let Some(Act::Copy(code)) = canvas.hit(at.0, at.1) else {
        return assert_eq!(canvas.text(), "a button");
    };
    assert!(code.starts_with("const port") && code.ends_with("server.listen(port);"));
    let at = find(&mut lab, "fork");
    let fork = Act::Fork {
        thread: 2,
        message: 103,
    };
    assert_eq!(lab.frame().hit(at.0, at.1), Some(&fork));
    let at = find(&mut lab, "Earlier messages");
    assert_eq!(lab.frame().hit(at.0, at.1), Some(&Act::Older));
}

/// Scraps of marks in every order: whatever they make, it is the same when
/// it arrives piece by piece.
#[test]
fn scraps_of_marks_are_harmless() {
    const SCRAPS: [&str; 34] = [
        "\n",
        "\n\n",
        "- ",
        "  - ",
        "1. ",
        "> ",
        "```",
        "```sh\n",
        "~~~",
        "| ",
        " | ",
        "|---|---|\n",
        "**",
        "*",
        "_",
        "`",
        "``",
        "[a](b)",
        "[",
        "](",
        ")",
        "# ",
        "---\n",
        "===",
        "\t",
        "    ",
        "word ",
        "日本",
        "\\",
        "<br>",
        "&amp;",
        "https://a.test/x",
        "- [x] ",
        "\u{1b}[1m",
    ];
    let mut seed = 7_u32;
    for round in 0..1500_u32 {
        let mut body = String::new();
        let mut cuts = Vec::new();
        for _ in 0..round % 40 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let at = usize::try_from(seed >> 16).unwrap_or_default();
            body.push_str(SCRAPS.get(at % SCRAPS.len()).copied().unwrap_or_default());
            cuts.push(body.len());
        }
        let mut lab = Lab::new(reply(""), 30, 90);
        lab.pane.started = Some(Instant::now());
        for cut in cuts {
            lab.pane.entries = reply(body.get(..cut).unwrap_or_default()).entries;
            drop(lab.frame());
        }
        lab.pane.started = None;
        let whole = Lab::new(reply(&body), 30, 90).text();
        assert_eq!(lab.text(), whole, "{body:?}");
    }
}

#[test]
fn a_long_message_folds() {
    let body = "line\n".repeat(40);
    let pane = Pane {
        entries: vec![Entry::Said {
            id: 5,
            body: format!("{body}end"),
            files: Vec::new(),
        }],
        ..Pane::default()
    };
    let mut lab = Lab::new(pane, 60, 60);
    assert!(lab.text().contains("Show full message") && !lab.text().contains("│ end"));
    let more = Act::More {
        message: 5,
        step: None,
    };
    assert_eq!(lab.press(KeyCode::Char('o')), Some(more));
    assert!(lab.text().contains("│ end ") && lab.text().contains("Show less"));
}

/// A reply that is done gets another number, and the view stays.
#[test]
fn a_new_number_moves_nothing() {
    let mut lab = Lab::new(many(12), 80, 30);
    lab.pane.started = Some(Instant::now());
    let _ = lab.frame();
    lab.act(Some(&Act::Scroll(20)));
    let before = lab.text();
    if let Some(Entry::Reply { id, .. }) = lab.pane.entries.last_mut() {
        *id = 700;
    }
    assert_eq!(before, lab.text());
}

fn timed(name: &str, times: u32, mut work: impl FnMut()) -> Duration {
    let start = Instant::now();
    for _ in 0..times {
        work();
    }
    let each = start.elapsed().checked_div(times).unwrap_or_default();
    if std::env::var_os("BOO_TIMES").is_some() {
        let line = format!("{name}: {each:?}\n");
        let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
    }
    each
}

/// Budgets are wide, for slow machines and builds without optimization;
/// `BOO_TIMES=1` prints what it took.
#[test]
fn large_conversations_stay_quick() {
    let mut lab = Lab::new(many(5000), 100, 50);
    timed("5000 messages, first frame", 1, || drop(lab.frame()));
    let each = timed("5000 messages, a frame", 50, || drop(lab.frame()));
    assert!(each < Duration::from_millis(60), "{each:?}");
    lab.act(Some(&Act::Scroll(3)));
    timed("5000 messages, a scroll of three rows", 200, || {
        lab.act(Some(&Act::Scroll(3)));
        drop(lab.frame());
    });
    timed("5000 messages, to the first", 1, || {
        lab.act(Some(&Act::Scroll(i32::MAX)));
        drop(lab.frame());
    });
    let whole = RICH.repeat(
        1_000_000_usize
            .checked_div(RICH.len())
            .unwrap_or(1)
            .saturating_add(1),
    );
    let code = format!(
        "```rust\n{}",
        "    let a = b.c(d).unwrap_or_default();\n".repeat(25_000)
    );
    let line = "word ".repeat(200_000);
    for (name, body) in [
        ("text", &whole),
        ("one block of code", &code),
        ("one line", &line),
    ] {
        let mut lab = Lab::new(reply(""), 100, 50);
        lab.pane.started = Some(Instant::now());
        let size = body.floor_char_boundary(1_000_000.min(body.len()).saturating_sub(12_000));
        lab.pane.entries = reply(body.get(..size).unwrap_or_default()).entries;
        timed(&format!("1 MB of {name}, first frame"), 1, || {
            drop(lab.frame());
        });
        let mut at = size;
        let each = timed(&format!("1 MB of {name}, 60 bytes more"), 100, || {
            let next = body.ceil_char_boundary(at.saturating_add(60));
            if let Some(Entry::Reply { body: shown, .. }) = lab.pane.entries.last_mut() {
                shown.push_str(body.get(at..next).unwrap_or_default());
            }
            at = next;
            drop(lab.frame());
        });
        assert!(each < Duration::from_millis(100), "{name} {each:?}");
    }
}

fn asked(body: &str) -> Pane {
    Pane {
        entries: vec![Entry::Said {
            id: 1,
            body: body.to_owned(),
            files: vec!["notes/ports.md".to_owned()],
        }],
        ..Pane::default()
    }
}

/// The columns of a line where something begins and ends.
fn ends(line: &str) -> (u16, u16) {
    let lead = line.len().saturating_sub(line.trim_start().len());
    let wide = crate::draw::columns(line);
    (u16::try_from(lead).unwrap_or_default(), wide)
}

#[test]
fn what_you_wrote_stands_in_a_bubble_at_the_right() {
    let long = "words that go on for a while ".repeat(9);
    for (body, w) in [
        ("hi", 100),
        ("hi", 40),
        ("日本語 👩\u{200d}💻 e\u{301}", 60),
        (long.as_str(), 100),
        (long.as_str(), 40),
        (long.as_str(), 20),
    ] {
        let mut lab = Lab::new(asked(body), w, 40);
        let canvas = lab.frame();
        let text = canvas.text();
        let bubble: Vec<&str> = text.lines().filter(|l| l.contains(['│', '─'])).collect();
        let places: Vec<(u16, u16)> = bubble.iter().map(|l| ends(l)).collect();
        assert!(bubble.len() > 3, "{text}");
        assert!(places.iter().all(|p| Some(p) == places.first()), "{text}");
        let (from, to) = places.first().copied().unwrap_or_default();
        let column = canvas.area.column();
        assert_eq!(to, column.right(), "{text}");
        let wide = to.saturating_sub(from);
        assert!(w < 40 || wide <= column.w * 3 / 4 + 1, "{text}");
        assert!(body.len() > 9 || wide == 14, "{text}");
        // It begins at the top, and nothing is painted behind it.
        assert!(
            text.lines().nth(2).is_some_and(|l| l.contains('╭')),
            "{text}"
        );
        let ground = shots::look("black").ground;
        assert!(canvas.rows().flatten().all(|cell| cell.ground == ground));
    }
}

#[test]
fn no_frame_is_copied() {
    let words = "One line that is long enough to wrap in its bubble.\n\n  two";
    let mut lab = Lab::new(asked(words), 40, 30);
    let (a, b) = (find(&mut lab, "One line"), find(&mut lab, "two"));
    // From the frame at the left to the frame at the right.
    lab.cache.press(a.0.saturating_sub(2), a.1, 1);
    let _ = lab.cache.drag(39, b.1);
    assert_eq!(lab.cache.selection(&lab.pane).as_deref(), Some(words));
    lab.cache.press(a.0, a.1, 3);
    assert_eq!(
        lab.cache.selection(&lab.pane).as_deref(),
        words.lines().next()
    );
    // All of a reply, the tops and bottoms of its boxes included.
    let body = "before\n\n```rust\nlet a = 1;\n\n\tlet b = \"two\";\n```\n\nafter";
    let mut lab = Lab::new(reply(body), 60, 30);
    let end = find(&mut lab, "after");
    lab.cache.press(0, 0, 1);
    let _ = lab.cache.drag(59, end.1);
    assert_eq!(
        lab.cache.selection(&lab.pane).as_deref(),
        Some("before\n\nlet a = 1;\n\n\tlet b = \"two\";\n\nafter")
    );
    let steps = Entry::Steps {
        id: 2,
        steps: vec![Step {
            kind: StepKind::Command,
            title: "ls".to_owned(),
            output: "a.txt\nb.txt".to_owned(),
            open: true,
            ..Step::default()
        }],
        open: true,
    };
    lab.pane.entries = vec![steps];
    let (a, b) = (find(&mut lab, "a.txt"), find(&mut lab, "b.txt"));
    lab.cache.press(0, a.1, 1);
    let _ = lab.cache.drag(59, b.1);
    assert_eq!(
        lab.cache.selection(&lab.pane).as_deref(),
        Some("a.txt\nb.txt")
    );
}

#[test]
fn code_stands_in_a_box_with_its_language() {
    let long = "x".repeat(70);
    let body =
        format!("- one\n  ```sh\n  echo {long}\n  ```\n\n> ```\n> quoted\n> ```\n\n```\nopen");
    for w in [30, 60, 100] {
        let mut lab = Lab::new(reply(&body), w, 40);
        let canvas = lab.frame();
        let text = canvas.text();
        let (_, right) = ends(text.lines().find(|l| l.contains("sh")).unwrap_or_default());
        let boxed = text
            .lines()
            .filter(|l| l.contains(['╭', '╯']) || l.ends_with('│'));
        let boxed: Vec<&str> = boxed.collect();
        assert!(boxed.iter().all(|l| ends(l).1 == right), "{text}");
        for part in ["╭─ sh ─", "│ echo", "│ quoted", "│ open"] {
            assert!(text.contains(part), "{part} in {text}");
        }
        assert_eq!(text.matches('╭').count(), 3, "{text}");
        assert_eq!(text.matches('╰').count(), 3, "{text}");
        assert_eq!(text.matches(" copy ").count(), 3, "{text}");
    }
    // Too narrow for a box, the code still shows.
    let text = Lab::new(reply(&body), 14, 60).text();
    assert!(!text.contains('╭') && text.contains("open"), "{text}");
}

#[test]
fn the_title_says_where_it_works() {
    let mut lab = Lab::new(samples::pane(), 120, 30);
    lab.pane.card.computer = Some("Studio".to_owned());
    let line = |lab: &mut Lab| lab.text().lines().next().unwrap_or_default().to_owned();
    let title = "Read the port from the environment";
    let wide = line(&mut lab);
    let places = ["orchard", "Studio", "port-env", title].map(|w| wide.find(w));
    assert!(
        places.is_sorted() && places.iter().all(Option::is_some),
        "{wide}"
    );
    let mut left = 4;
    for w in (12..120).rev() {
        lab.size.0 = w;
        let now = line(&mut lab);
        let shown = ["port-env", "Studio", "orchard"].map(|w| now.contains(w));
        let count = shown.iter().filter(|s| **s).count();
        assert!(count <= left, "{now}");
        // The branch goes first, the project last.
        assert!(shown.is_sorted(), "{now}");
        assert!(now.contains("Read the"), "{now}");
        left = count;
    }
    assert_eq!(left, 0);
    lab.size.0 = 90;
    lab.sides = (false, false);
    let canvas = lab.frame();
    assert_eq!(canvas.hit(1, 0), Some(&Act::ToggleRail));
    assert_eq!(canvas.hit(88, 0), Some(&Act::ToggleAside));
}

#[test]
fn a_new_thread_offers_its_place() {
    let mut lab = Lab::new(new(), 100, 30);
    let canvas = lab.frame();
    assert!(canvas.text().contains("What should we work on?"));
    for (words, over) in [("orchard", Over::Projects), ("Desk", Over::Computers)] {
        let rows: Vec<u16> = (0..30)
            .filter(|y| (0..100).any(|x| canvas.hit(x, *y) == Some(&Act::Over(over.clone()))))
            .collect();
        assert_eq!(rows, [0], "{words}");
    }
    lab.pane.card.project.clear();
    // The box below says so. The title says what there is.
    assert!(!lab.text().contains("No project"));
    lab.pane.entries = asked("hello").entries;
    let text = lab.text();
    assert!(!text.contains("What should"), "{text}");
    for w in 0..60 {
        for h in 0..20 {
            drop(Lab::new(new(), w, h).frame());
        }
    }
}
