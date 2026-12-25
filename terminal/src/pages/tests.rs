use super::{
    Changes, Usage, changes_key,
    diff::{self, Kind, Tone},
    draw_changes, draw_usage, usage_key,
};
use crate::{act::Act, model::Changed, samples, shots};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::fmt::Write as _;

const SIZES: [(u16, u16); 4] = [(200, 60), (120, 35), (80, 24), (40, 12)];

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn usage_text(usage: &Usage, (w, h): (u16, u16), theme: &str, name: &str) -> String {
    let look = shots::look(theme);
    let (mut canvas, area) = shots::blank(w, h, &look);
    draw_usage(&mut canvas, area, usage, &look);
    if !name.is_empty() {
        shots::save(&canvas, &format!("usage-{name}-{theme}"));
    }
    canvas.text()
}

fn changes_text(changes: &Changes, (w, h): (u16, u16), theme: &str, name: &str) -> String {
    let look = shots::look(theme);
    let (mut canvas, area) = shots::blank(w, h, &look);
    draw_changes(&mut canvas, area, changes, &look);
    if !name.is_empty() {
        shots::save(&canvas, &format!("changes-{name}-{theme}"));
    }
    canvas.text()
}

#[test]
fn usage_fits_every_size() {
    let mut usage = samples::usage();
    for size in SIZES {
        for theme in ["dark", "light"] {
            let text = usage_text(&usage, size, theme, &size.0.to_string());
            assert!(
                text.contains("Tokens") && text.contains("esc close"),
                "{text}"
            );
        }
    }
    let text = usage_text(&usage, (200, 60), "dark", "");
    for words in [
        "Claude Opus 5.6",
        "Cost by day",
        "Limits",
        "resets in",
        "Dec 22",
        "Unpriced",
        "partial cost",
    ] {
        assert!(text.contains(words), "{words} in\n{text}");
    }
    assert!(text.contains('█') && text.contains('━'));
    usage.at = Some(4);
    usage_text(&usage, (120, 35), "black", "day");
    usage.tokens = true;
    let text = usage_text(&usage, (120, 35), "dark", "tokens");
    assert!(text.contains("Tokens by day"), "{text}");
    for w in 0..60 {
        for h in 0..40 {
            usage_text(&usage, (w, h), "dark", "");
        }
    }
}

#[test]
fn long_and_empty_times_are_shown() {
    let mut usage = samples::usage();
    usage.days = 90;
    let days = usage.periods.clone();
    usage.periods = days.iter().cycle().take(90).cloned().collect();
    for used in &mut usage.programs {
        used.series = used.series.iter().cycle().take(90).copied().collect();
    }
    usage_text(&usage, (120, 35), "dark", "90");
    usage_text(&usage, (80, 24), "dark", "90-small");
    let text = usage_text(&Usage::default(), (80, 24), "dark", "");
    assert!(text.contains("Reading"), "{text}");
    let none = Usage {
        days: 7,
        meters: samples::meters(),
        ..Usage::default()
    };
    let text = usage_text(&none, (80, 24), "dark", "none");
    assert!(
        text.contains("Nothing was used") && text.contains("Limits"),
        "{text}"
    );
}

#[test]
fn usage_answers_its_keys() {
    let mut usage = samples::usage();
    usage_text(&usage, (80, 24), "dark", "");
    assert_eq!(
        usage_key(&mut usage, press(KeyCode::Char('2'))),
        Some(Act::Days(7))
    );
    assert_eq!(
        usage_key(&mut usage, press(KeyCode::Char('r'))),
        Some(Act::Days(30))
    );
    assert_eq!(usage_key(&mut usage, press(KeyCode::Esc)), None);
    usage_key(&mut usage, press(KeyCode::Left));
    usage_key(&mut usage, press(KeyCode::Left));
    assert_eq!(usage.at, Some(1));
    assert_eq!(
        usage_key(&mut usage, press(KeyCode::Esc)),
        Some(Act::Redraw)
    );
    assert_eq!(usage.at, None);
    let first = usage_text(&usage, (80, 24), "dark", "");
    usage_key(&mut usage, press(KeyCode::End));
    let last = usage_text(&usage, (80, 24), "dark", "end");
    assert_ne!(first, last);
    assert!(last.contains("96%"), "{last}");
    usage_key(&mut usage, press(KeyCode::Up));
    assert_ne!(usage_text(&usage, (80, 24), "dark", ""), last);
}

#[test]
fn changes_fit_every_size() {
    let mut changes = samples::changes();
    for size in SIZES {
        for theme in ["dark", "light"] {
            let text = changes_text(&changes, size, theme, &size.0.to_string());
            assert!(text.contains("server.ts") && text.contains("+18"), "{text}");
        }
    }
    let text = changes_text(&changes, (120, 35), "black", "");
    assert!(
        text.contains("process.env.PORT") && text.contains("README.md"),
        "{text}"
    );
    changes_key(&mut changes, press(KeyCode::Char('n')));
    let text = changes_text(&changes, (80, 24), "black", "next");
    assert!(text.contains("2/3") && text.contains("## Port"), "{text}");
    for w in 0..50 {
        for h in 0..30 {
            changes_text(&changes, (w, h), "dark", "");
        }
    }
    let text = changes_text(&Changes::default(), (80, 24), "dark", "");
    assert!(text.contains("Nothing changed"), "{text}");
}

#[test]
fn reading_on_reaches_the_last_line_of_every_file() {
    let mut changes = samples::changes();
    let mut seen = String::new();
    for _ in 0..40 {
        seen.push_str(&changes_text(&changes, (40, 12), "dark", ""));
        changes_key(&mut changes, press(KeyCode::Char(' ')));
    }
    assert_eq!(changes.at, 2);
    for words in ["export default app;", "Set `PORT` to listen", "npm start"] {
        assert!(seen.contains(words), "{words}");
    }
}

#[test]
fn a_diff_is_read_by_its_counts() {
    let text = "diff --git a/a b.txt b/a b.txt
--- a/a b.txt
+++ b/a b.txt
@@ -3,2 +3,2 @@ top
--- was a comment
+++ is one
 same
diff --git a/other b/other
new file mode 100644
@@ -0,0 +1 @@
+one
\\ No newline at end of file
";
    let lines = diff::lines(text, "a b.txt");
    let kinds: Vec<_> = lines.iter().map(|l| (l.kind, l.number, l.text)).collect();
    assert_eq!(
        kinds,
        [
            (Kind::Jump, None, "top"),
            (Kind::Removed, Some(3), "-- was a comment"),
            (Kind::Added, Some(3), "++ is one"),
            (Kind::Same, Some(4), "same"),
        ]
    );
    let other = diff::lines(text, "other");
    let texts: Vec<_> = other.iter().map(|l| l.text).collect();
    assert_eq!(texts, ["New file", "one"]);
}

#[test]
fn a_line_keeps_every_character() {
    let words = "let x = \"a // b\"; // 日本 'x' it's";
    for path in ["a.rs", "a.md", "a.py", "x"] {
        let tones = diff::tones(path, words);
        let whole: String = tones.iter().map(|(_, part)| *part).collect();
        assert_eq!(whole, words);
    }
    let tones = diff::tones("a.rs", words);
    assert!(tones.contains(&(Tone::Word, "let")));
    assert!(tones.contains(&(Tone::Text, "\"a // b\"")));
    assert!(tones.contains(&(Tone::Comment, "// 日本 'x' it's")));
}

#[test]
fn a_very_large_diff_stays_quick() {
    let mut diff = String::from("diff --git a/big.rs b/big.rs\n@@ -0,0 +1,39000 @@\n");
    for n in 0..39_000 {
        let _ = writeln!(diff, "+    let value_{n} = \"text\";");
    }
    let file = Changed {
        path: "big.rs".to_owned(),
        added: 39_000,
        removed: 0,
    };
    let mut changes = Changes {
        files: vec![file],
        diff,
        ..Changes::default()
    };
    changes_text(&changes, (120, 35), "dark", "");
    changes_key(&mut changes, press(KeyCode::End));
    let started = std::time::Instant::now();
    let text = changes_text(&changes, (120, 35), "dark", "big");
    assert!(text.contains("value_38999"), "{text}");
    assert!(started.elapsed().as_millis() < 1500);
}

/// The terminal's own background shows, and the first line leads back.
#[test]
fn the_pages_leave_the_ground_to_the_terminal() {
    let look = shots::look("dark");
    let (mut canvas, area) = shots::blank(120, 40, &look);
    draw_changes(&mut canvas, area, &samples::changes(), &look);
    assert!(canvas.rows().flatten().all(|c| c.ground == look.ground));
    let back = Act::Page(crate::model::Page::Threads);
    assert_eq!(canvas.hit(1, 0), Some(&back));
    let (mut canvas, area) = shots::blank(120, 40, &look);
    draw_usage(&mut canvas, area, &samples::usage(), &look);
    assert_eq!(canvas.hit(2, 0), Some(&back));
    // Only a part of a bar can stand on the color of the next part.
    let bare = |c: &&crate::draw::Cell| !('\u{2581}'..='\u{2588}').contains(&c.symbol);
    let mut rest = canvas.rows().flatten().filter(bare);
    assert!(rest.all(|c| c.ground == look.ground));
}
