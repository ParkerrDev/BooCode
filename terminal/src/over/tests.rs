//! Searching, moving and choosing in every kind of box.
use super::{
    Row, Sheet, access, commands, hover, key, keys, menu, paste, queue, rename, shortcut, snooze,
    wheel,
};
use crate::{
    act::{Act, Over, Waiting},
    model::{Card, PaneKey},
    shots,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use omarchycode::Reach;

const NONE: KeyModifiers = KeyModifiers::NONE;

fn press(sheet: &mut Sheet, code: KeyCode) -> Option<Act> {
    key(sheet, KeyEvent::new(code, NONE))
}

fn type_in(sheet: &mut Sheet, words: &str) {
    for c in words.chars() {
        press(sheet, KeyCode::Char(c));
    }
}

fn show(sheet: &Sheet, w: u16, h: u16) -> crate::draw::Canvas {
    let look = shots::look("dark");
    let (mut canvas, _) = shots::blank(w, h, &look);
    super::draw(&mut canvas, sheet, &look);
    canvas
}

fn many(count: usize) -> Vec<Row> {
    let one = |n: usize| {
        Row::new(
            format!("src/part{n}.rs"),
            Act::Put(format!("@src/part{n}.rs ")),
        )
    };
    (0..count).map(one).collect()
}

/// One of each kind.
pub fn all() -> Vec<Sheet> {
    let pane = PaneKey(1);
    let words = ["First".to_owned(), "Second one".to_owned()];
    vec![
        Sheet::new(Over::Palette, commands(Some(1), pane)),
        Sheet::new(Over::Files, many(300)),
        Sheet::new(Over::Skills, Vec::new()),
        Sheet::new(Over::Attach, Vec::new()),
        access(Reach::Computer),
        snooze(1, 1_798_034_400, 3600),
        rename(1, "Read the port"),
        queue(&words, &[]),
        menu(&Card::default(), None).from(Some((30, 8))),
        menu(&Card::default(), Some((1, "Hello", true))).from(Some((2, 2))),
        keys(Some(1), pane),
    ]
}

#[test]
fn no_box_is_larger_than_the_screen() {
    for sheet in all() {
        for w in 0..90 {
            for h in 0..30 {
                show(&sheet, w, h);
                let area = super::place::plan(&sheet, crate::draw::Area::new(0, 0, w, h)).area;
                assert!(area.right() <= w && area.bottom() <= h, "{:?}", sheet.kind);
            }
        }
    }
}

#[test]
fn the_chosen_row_is_always_shown() {
    for mut sheet in all() {
        for _ in 0..sheet.rows.len().min(60) {
            let label = sheet.chosen().map(|row| row.label.clone());
            let start: String = label.unwrap_or_default().chars().take(16).collect();
            let text = show(&sheet, 40, 12).text();
            assert!(text.contains(&start), "{start} in {text}");
            press(&mut sheet, KeyCode::Down);
        }
    }
}

#[test]
fn typing_finds_counts_and_chooses() {
    let mut sheet = Sheet::new(Over::Files, many(300));
    assert!(show(&sheet, 80, 24).text().contains("300"));
    type_in(&mut sheet, "part29");
    let text = show(&sheet, 80, 24).text();
    assert!(
        text.contains("@part29") && text.contains("11 of 300"),
        "{text}"
    );
    press(&mut sheet, KeyCode::Down);
    let act = press(&mut sheet, KeyCode::Enter);
    assert_eq!(act, Some(Act::Put("@src/part290.rs ".to_owned())));
    type_in(&mut sheet, "qqqq");
    let text = show(&sheet, 80, 24).text();
    assert!(text.contains("Nothing matches part29qqqq") && text.contains("0 of 300"));
}

#[test]
fn closing_a_list_leaves_what_was_typed() {
    let mut sheet = Sheet::new(Over::Skills, Vec::new());
    assert_eq!(press(&mut sheet, KeyCode::Esc), Some(Act::CloseOver));
    assert_eq!(
        press(&mut sheet, KeyCode::Backspace),
        Some(Act::Put(String::new()))
    );
    type_in(&mut sheet, "5");
    let put = |words: &str| Some(Act::Put(words.to_owned()));
    assert_eq!(press(&mut sheet, KeyCode::Char(' ')), put("$5 "));
    assert_eq!(press(&mut sheet, KeyCode::Esc), put("$5"));
}

#[test]
fn new_rows_keep_the_choice() {
    let mut sheet = Sheet::new(Over::Files, many(10));
    sheet.at = 4;
    let mut rows = many(10);
    rows.insert(0, Row::new("new", Act::Redraw));
    sheet.fill(rows);
    assert_eq!(sheet.at, 5);
    sheet.fill(many(2));
    assert_eq!(sheet.at, 1);
    sheet.rows.clear();
    assert!(sheet.chosen().is_none());
    show(&sheet, 80, 24);
}

#[test]
fn the_pointer_and_the_wheel_choose() {
    let mut sheet = access(Reach::Computer);
    assert_eq!(sheet.at, 1);
    let canvas = show(&sheet, 80, 24);
    let text = canvas.text();
    let line = text.lines().position(|l| l.contains("Sudo access"));
    let y = line.and_then(|n| u16::try_from(n).ok()).unwrap_or(0);
    assert!(hover(&mut sheet, 40, y));
    assert_eq!(sheet.at, 2);
    assert_eq!(canvas.hit(40, y), Some(&Act::Access("sudo".to_owned())));
    assert_eq!(canvas.hit(0, 0), Some(&Act::CloseOver));
    wheel(&mut sheet, -9);
    assert_eq!(sheet.at, 0);
}

#[test]
fn names_paths_and_waiting_messages() {
    let mut sheet = rename(7, "Old name");
    press(&mut sheet, KeyCode::Char('!'));
    let title = "Old name!".to_owned();
    assert_eq!(
        press(&mut sheet, KeyCode::Enter),
        Some(Act::Rename { thread: 7, title })
    );
    let mut sheet = Sheet::new(Over::Attach, Vec::new());
    assert_eq!(press(&mut sheet, KeyCode::Enter), Some(Act::Redraw));
    paste(&mut sheet, "/tmp/a\\ b.png\n");
    let act = press(&mut sheet, KeyCode::Enter);
    assert_eq!(act, Some(Act::Attach("/tmp/a b.png".to_owned())));
    let mut sheet = queue(&["one".to_owned(), "two".to_owned()], &[]);
    press(&mut sheet, KeyCode::Down);
    let what = Waiting::Drop;
    assert_eq!(
        press(&mut sheet, KeyCode::Delete),
        Some(Act::Queued { at: 1, what })
    );
}

#[test]
fn every_key_shown_works_and_no_two_are_the_same() {
    let pane = PaneKey(3);
    let rows = commands(Some(1), pane);
    let mut seen = std::collections::BTreeSet::new();
    let help = super::keys(Some(1), pane);
    let all = help.rows.iter().flat_map(|row| row.hint.split("  "));
    let mut listed = std::collections::BTreeSet::new();
    for key in all {
        assert!(listed.insert(key.to_owned()), "{key} twice in the help");
    }
    for row in rows.iter().filter(|row| !row.hint.is_empty()) {
        assert!(seen.insert(row.hint.clone()), "{} twice", row.hint);
        let (with, name) = match row.hint.split_once('+') {
            Some(("ctrl", name)) => (KeyModifiers::CONTROL, name),
            Some((_, name)) => (KeyModifiers::ALT, name),
            None => (NONE, row.hint.as_str()),
        };
        let code = match (name, name.strip_prefix('f')) {
            ("↑", _) => KeyCode::Up,
            ("↓", _) => KeyCode::Down,
            (_, Some(n)) if !n.is_empty() => KeyCode::F(n.parse().unwrap_or(0)),
            _ => KeyCode::Char(name.chars().next().unwrap_or(' ')),
        };
        let found = shortcut(KeyEvent::new(code, with), Some(1), pane);
        assert_eq!(found.as_ref(), Some(&row.act), "{}", row.hint);
    }
}

#[test]
fn ten_thousand_files_are_searched_at_once() {
    let mut sheet = Sheet::new(Over::Files, many(10_000));
    let start = std::time::Instant::now();
    type_in(&mut sheet, "partt99");
    show(&sheet, 80, 24);
    assert!(start.elapsed().as_secs() < 3);
}

/// What is chosen is the only row with a ground of its own.
#[test]
fn a_box_leaves_the_ground_to_the_terminal() {
    let look = shots::look("dark");
    for sheet in all() {
        let canvas = show(&sheet, 90, 30);
        let own = |row: &&[crate::draw::Cell]| row.iter().any(|c| c.ground != look.ground);
        assert!(canvas.rows().filter(own).count() <= 1, "{:?}", sheet.kind);
    }
}
