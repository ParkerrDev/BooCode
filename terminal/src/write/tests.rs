//! Editing against a plain reference, the keys, and what the box shows.
use super::{
    edit::{Cut, Full, Step},
    height, key, may_allow, mouse, paste, put,
    text::{each, width},
    wrap::{at_column, column_of, rows},
};
use crate::{
    act::{Act, Over, Waiting},
    draw::{Area, Canvas, Icon, columns},
    model::{Ask, Entry, Need, Pane, State, Write},
    shots,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use omarchycode::MAX_PROMPT_BYTES;

const NONE: KeyModifiers = KeyModifiers::NONE;
const CTRL: KeyModifiers = KeyModifiers::CONTROL;
const ALT: KeyModifiers = KeyModifiers::ALT;

/// The same numbers every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let sides = u64::try_from(sides.max(1)).unwrap_or(1);
        usize::try_from(self.0.checked_rem(sides).unwrap_or(0)).unwrap_or(0)
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> Option<T> {
        from.get(self.roll(from.len())).copied()
    }
}

const WORDS: [&str; 16] = [
    "a",
    "port",
    " ",
    "\n",
    "é",
    "e\u{301}",
    "日本",
    "👩‍💻",
    "🇨🇭",
    "👍🏽",
    "\t",
    ".",
    "  ",
    "ß\n\n",
    "\u{200d}",
    "x_1",
];

const STEPS: [Step; 12] = [
    Step::Left,
    Step::Right,
    Step::WordLeft,
    Step::WordRight,
    Step::Home,
    Step::End,
    Step::LineStart,
    Step::LineEnd,
    Step::Up,
    Step::Down,
    Step::First,
    Step::Last,
];

const CUTS: [Cut; 7] = [
    Cut::Left,
    Cut::Right,
    Cut::WordLeft,
    Cut::WordRight,
    Cut::Chunk,
    Cut::LineStart,
    Cut::LineEnd,
];

fn edges(text: &str) -> Vec<usize> {
    let starts = each(text).map(|(at, _)| at);
    starts.chain([text.len()]).collect()
}

/// The reference: plain text, and a cut or an insert done by hand.
fn by_hand(before: &Write, words: &str) -> String {
    let (from, to) = before.chosen().unwrap_or((before.at, before.at));
    let head: String = before.text.bytes_to(from);
    let tail: String = before.text.bytes_from(to);
    head + words + &tail
}

trait Bytes {
    fn bytes_to(&self, at: usize) -> String;
    fn bytes_from(&self, at: usize) -> String;
}

impl Bytes for String {
    fn bytes_to(&self, at: usize) -> String {
        let bytes = self.bytes().take(at).collect();
        String::from_utf8(bytes).unwrap_or_default()
    }

    fn bytes_from(&self, at: usize) -> String {
        let bytes = self.bytes().skip(at).collect();
        String::from_utf8(bytes).unwrap_or_default()
    }
}

/// One random change or move. True when it was an insert.
fn random(write: &mut Write, dice: &mut Dice) -> bool {
    match dice.roll(10) {
        0..=3 => {
            let words = dice.pick(&WORDS).unwrap_or("a");
            let hand = by_hand(write, words);
            assert_eq!(write.insert(words), Ok(()));
            assert_eq!(write.text, hand);
            return true;
        }
        4 | 5 => {
            let letter = dice.pick(&['o', ' ', '日', 'z', '\u{301}']);
            let letter = letter.unwrap_or('o');
            let hand = by_hand(write, &letter.to_string());
            assert_eq!(write.letter(letter), Ok(()));
            assert_eq!(write.text, hand);
            return true;
        }
        6 => {
            let before = write.clone();
            write.cut(dice.pick(&CUTS).unwrap_or(Cut::Left));
            if before.chosen().is_some() {
                assert_eq!(write.text, by_hand(&before, ""));
            }
            assert!(write.text.len() <= before.text.len());
        }
        _ => {
            let text = write.text.clone();
            let select = dice.roll(3) == 0;
            write.go(dice.pick(&STEPS).unwrap_or(Step::Left), select);
            assert_eq!(write.text, text, "moving changes nothing");
        }
    }
    false
}

#[test]
fn random_edits_stay_on_characters_and_undo_returns_exactly() {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    for round in 0..300 {
        let mut write = Write::default();
        // Every text there was, in order, without repeats.
        let mut seen = vec![String::new()];
        for _ in 0..80 {
            random(&mut write, &mut dice);
            let edges = edges(&write.text);
            assert!(edges.contains(&write.at), "round {round}: {write:?}");
            if let Some((from, to)) = write.chosen() {
                assert!(edges.contains(&from) && edges.contains(&to) && from < to);
            }
            if seen.last() != Some(&write.text) {
                seen.push(write.text.clone());
            }
        }
        let end = write.text.clone();
        // Undo goes back over texts that were there, down to the empty box.
        let mut at = seen.len();
        let mut steps = 0_usize;
        while write.undo() {
            steps = steps.saturating_add(1);
            let found = seen.iter().take(at).rposition(|text| *text == write.text);
            assert!(found.is_some(), "round {round}: a text that never was");
            at = found.unwrap_or(0).saturating_add(1);
            assert!(edges(&write.text).contains(&write.at));
        }
        assert_eq!(write.text, "");
        for _ in 0..steps {
            assert!(write.redo());
        }
        assert_eq!(write.text, end);
        assert!(!write.redo());
    }
}

#[test]
fn each_insert_and_cut_is_undone_to_the_byte() {
    let mut dice = Dice(77);
    let mut write = Write::default();
    for _ in 0..4000 {
        let before = (write.text.clone(), write.at, write.mark);
        let inserted = random(&mut write, &mut dice);
        if write.text == before.0 || (inserted && write.chosen().is_some()) {
            continue;
        }
        let after = write.text.clone();
        // A letter can belong to the word before it: then more goes away.
        assert!(write.undo());
        if write.text == before.0 {
            assert_eq!((write.at, write.mark), (before.1, before.2));
        } else {
            assert!(before.0.len() > write.text.len());
        }
        assert!(write.redo());
        assert_eq!(write.text, after);
    }
}

#[test]
fn rows_hold_all_of_the_text_and_fit() {
    let mut dice = Dice(5);
    for _ in 0..400 {
        let text: String = (0..dice.roll(60))
            .filter_map(|_| dice.pick(&WORDS))
            .collect();
        let room = dice.roll(30).saturating_add(2);
        let rows = rows(&text, room);
        let mut out = String::new();
        for row in &rows {
            let words = text.get(row.start..row.end).unwrap_or("?");
            out.push_str(words);
            if !row.soft && row.end < text.len() {
                out.push('\n');
            }
            let fits = width(words.trim_end()) <= room.max(4);
            assert!(fits, "{words:?} in {room} of {text:?}");
            for (at, _) in each(words).filter(|(_, c)| width(c) > 0) {
                let at = row.start.saturating_add(at);
                assert_eq!(at_column(&text, *row, column_of(&text, *row, at)), at);
            }
        }
        assert_eq!(out, text);
    }
}

#[test]
fn a_word_is_one_step_back_and_a_family_is_one_character() {
    let mut write = Write::default();
    for c in "read the".chars() {
        assert_eq!(write.letter(c), Ok(()));
    }
    write.undo();
    assert_eq!(write.text, "read ");
    write.undo();
    assert_eq!(write.text, "");
    write.redo();
    assert_eq!(write.insert("👨‍👩‍👧é🇨🇭"), Ok(()));
    write.go(Step::Left, false);
    write.go(Step::Left, false);
    write.cut(Cut::Left);
    assert_eq!(write.text, "read é🇨🇭");
}

#[test]
fn a_message_has_a_limit_and_says_so() {
    let mut pane = Pane::default();
    let full = "a".repeat(MAX_PROMPT_BYTES);
    assert_eq!(paste(&mut pane, &full), Some(Act::Redraw));
    let said = press(&mut pane, KeyCode::Char('b'), NONE);
    assert!(matches!(said, Some(Act::Say(words)) if words.contains("128 KB")));
    assert_eq!(pane.write.text.len(), MAX_PROMPT_BYTES);
    assert_eq!(
        pane.write.insert("é"),
        Err(Full(MAX_PROMPT_BYTES.saturating_add(2)))
    );
    press(&mut pane, KeyCode::Backspace, NONE);
    assert_eq!(
        press(&mut pane, KeyCode::Char('b'), NONE),
        Some(Act::Redraw)
    );
}

fn press(pane: &mut Pane, code: KeyCode, with: KeyModifiers) -> Option<Act> {
    key(pane, KeyEvent::new(code, with))
}

fn type_in(pane: &mut Pane, words: &str) {
    for c in words.chars() {
        press(pane, KeyCode::Char(c), NONE);
    }
}

fn show(pane: &Pane, w: u16, h: u16) -> Canvas {
    let look = shots::look("dark");
    let (mut canvas, _) = shots::blank(w, h, &look);
    let low = height(pane, w, h).min(h);
    let area = Area::new(0, h.saturating_sub(low), w, low);
    super::draw(&mut canvas, area, pane, true, &look);
    canvas
}

fn talked() -> Pane {
    Pane {
        entries: vec![Entry::Said {
            id: 1,
            body: "Read the port".to_owned(),
            files: Vec::new(),
        }],
        model: "Claude Opus 5.6".to_owned(),
        effort: Some("High".to_owned()),
        access: "Full access".to_owned(),
        context: Some(0.24),
        ..Pane::default()
    }
}

#[test]
fn enter_sends_and_tab_queues_only_while_it_works() {
    let mut pane = talked();
    assert_eq!(press(&mut pane, KeyCode::Enter, NONE), None);
    type_in(&mut pane, "go");
    let send = |queue| Some(Act::Send { queue });
    assert_eq!(press(&mut pane, KeyCode::Enter, NONE), send(false));
    assert_eq!(press(&mut pane, KeyCode::Tab, NONE), None);
    pane.card.state = State::Working;
    assert_eq!(press(&mut pane, KeyCode::Tab, NONE), send(true));
    for with in [ALT, KeyModifiers::SHIFT] {
        press(&mut pane, KeyCode::Enter, with);
    }
    press(&mut pane, KeyCode::Char('j'), CTRL);
    assert_eq!(pane.write.text, "go\n\n\n");
}

#[test]
fn up_brings_the_last_message_back_only_into_an_empty_box() {
    let mut pane = talked();
    type_in(&mut pane, "x");
    press(&mut pane, KeyCode::Up, NONE);
    assert_eq!((pane.write.text.as_str(), pane.write.at), ("x", 0));
    press(&mut pane, KeyCode::Delete, NONE);
    press(&mut pane, KeyCode::Up, NONE);
    assert_eq!(pane.write.text, "Read the port");
}

#[test]
fn the_keys_of_a_shell_work_and_free_keys_go_on() {
    let mut pane = talked();
    for c in ['k', 'b', 'w', 'a', 'z'] {
        assert_eq!(press(&mut pane, KeyCode::Char(c), CTRL), None);
    }
    type_in(&mut pane, "read the port");
    assert_eq!(press(&mut pane, KeyCode::Char('k'), CTRL), None);
    press(&mut pane, KeyCode::Char('w'), CTRL);
    assert_eq!(pane.write.text, "read the ");
    press(&mut pane, KeyCode::Char('a'), CTRL);
    press(&mut pane, KeyCode::Right, ALT);
    press(&mut pane, KeyCode::Char('k'), ALT);
    assert_eq!(pane.write.text, "read");
    press(&mut pane, KeyCode::Char('u'), CTRL);
    assert_eq!(pane.write.text, "");
    press(&mut pane, KeyCode::Char('z'), CTRL);
    assert_eq!(pane.write.text, "read");
    press(&mut pane, KeyCode::Char('a'), ALT);
    let copied = press(&mut pane, KeyCode::Char('c'), CTRL);
    assert_eq!(copied, Some(Act::Copy("read".to_owned())));
    assert_eq!(press(&mut pane, KeyCode::Char('c'), CTRL), None);
    // Holding a key until the box is empty does not close or zoom the pane.
    for c in ['w', 'w', 'z', 'z', 'z', 'z', 'z', 'z', 'z', 'z', 'z', 'z'] {
        assert_eq!(press(&mut pane, KeyCode::Char(c), CTRL), Some(Act::Redraw));
    }
    super::take(&mut pane);
    assert_eq!(press(&mut pane, KeyCode::Char('w'), CTRL), None);
}

#[test]
fn a_sign_opens_its_list_and_the_choice_takes_its_place() {
    let mut pane = talked();
    type_in(&mut pane, "see ");
    let files = press(&mut pane, KeyCode::Char('@'), NONE);
    assert_eq!(files, Some(Act::Over(Over::Files)));
    put(&mut pane, "@src/main.rs ");
    assert_eq!(pane.write.text, "see @src/main.rs ");
    type_in(&mut pane, "me");
    let mail = press(&mut pane, KeyCode::Char('@'), NONE);
    assert_eq!(mail, Some(Act::Redraw), "an address is plain text");
    let path = press(&mut pane, KeyCode::Char('/'), NONE);
    assert_eq!(path, Some(Act::Redraw));
    let mut pane = talked();
    let commands = press(&mut pane, KeyCode::Char('/'), NONE);
    assert_eq!(commands, Some(Act::Over(Over::Commands)));
    put(&mut pane, "");
    assert_eq!(pane.write.text, "");
    let help = press(&mut pane, KeyCode::Char('?'), NONE);
    assert_eq!(help, Some(Act::Over(Over::Keys)));
}

#[test]
fn a_dropped_path_is_a_file_and_the_rest_is_text() {
    let mut pane = talked();
    let paths = [
        ("/tmp/a\\ b.png\n", "/tmp/a b.png"),
        ("'/tmp/a b.png' ", "/tmp/a b.png"),
        ("file:///tmp/a%20b.png", "/tmp/a b.png"),
        ("~/notes.md", "~/notes.md"),
        ("C:\\notes.md", "C:\\notes.md"),
    ];
    for (words, path) in paths {
        let found = paste(&mut pane, words);
        assert_eq!(found, Some(Act::Attach(path.to_owned())));
    }
    assert_eq!(pane.write.text, "");
    for words in ["/a b", "one\r\ntwo\u{1b}[31m", "// note", "/tmp/a\n/tmp/b"] {
        assert_eq!(paste(&mut pane, words), Some(Act::Redraw));
    }
    assert_eq!(pane.write.text, "/a bone\ntwo[31m// note/tmp/a\n/tmp/b");
}

#[test]
fn the_box_grows_to_a_third_and_the_cursor_is_in_it() {
    let mut pane = talked();
    assert_eq!(height(&pane, 60, 30), 5);
    type_in(&mut pane, "日本 ");
    let canvas = show(&pane, 60, 30);
    assert_eq!(canvas.cursor, Some((9, 26)));
    for _ in 0..40 {
        press(&mut pane, KeyCode::Char('j'), CTRL);
    }
    assert_eq!(height(&pane, 60, 30), 12);
    let canvas = show(&pane, 60, 30);
    assert_eq!(canvas.cursor, Some((4, 26)));
    assert!(canvas.text().contains("41 of 41"));
    press(&mut pane, KeyCode::Home, CTRL);
    assert_eq!(show(&pane, 60, 30).cursor, Some((4, 19)));
}

#[test]
fn a_click_places_the_cursor_and_a_drag_selects() {
    let mut pane = talked();
    type_in(&mut pane, "read 日本 now");
    show(&pane, 40, 12);
    let at = |kind, column| MouseEvent {
        kind,
        column,
        row: 9,
        modifiers: NONE,
    };
    let left = MouseButton::Left;
    assert!(mouse(&mut pane, at(MouseEventKind::Down(left), 8)).is_some());
    assert_eq!(pane.write.at, 5);
    mouse(&mut pane, at(MouseEventKind::Drag(left), 12));
    assert_eq!(pane.write.chosen_text(), Some("日本"));
    mouse(&mut pane, at(MouseEventKind::Up(left), 12));
    assert_eq!(mouse(&mut pane, at(MouseEventKind::Drag(left), 2)), None);
}

#[test]
fn files_and_waiting_messages_can_be_taken_away() {
    let mut pane = talked();
    pane.write.files = vec!["/a/one.md".to_owned(), "/a/two.md".to_owned()];
    pane.queue = (1..=5).map(|n| format!("Message {n}")).collect();
    let canvas = show(&pane, 60, 30);
    let text = canvas.text();
    assert!(text.contains("Message 2") && text.contains("and 3 more"));
    let hits = |y: u16| {
        let acts = (0..60).filter_map(|x| canvas.hit(x, y).cloned());
        acts.collect::<Vec<_>>()
    };
    let drop = Act::Queued {
        at: 1,
        what: Waiting::Drop,
    };
    let line = |words| find(&canvas, words).map_or(0, |(_, y)| y);
    assert!(hits(line("Message 2")).contains(&drop));
    assert!(hits(line("two.md")).contains(&Act::Detach(1)));
    assert!(text.contains('┴'), "the messages stand on the box");
    assert!(show(&pane, 40, 12).text().contains("Queued 5"));
    assert_eq!(
        press(&mut pane, KeyCode::Backspace, NONE),
        Some(Act::Detach(1))
    );
}

/// The place of the first cell on the canvas that shows this.
fn find(canvas: &Canvas, words: &str) -> Option<(u16, u16)> {
    let text = canvas.text();
    let (y, line) = (0..).zip(text.lines()).find(|(_, l)| l.contains(words))?;
    let before = line.split(words).next().unwrap_or_default();
    Some((columns(before), y))
}

fn acts(canvas: &Canvas, words: &str) -> Option<Act> {
    let (x, y) = find(canvas, words)?;
    canvas.hit(x, y).cloned()
}

#[test]
fn access_is_spelled_out_until_the_first_message() {
    let mut pane = talked();
    let full = Icon::Full.words();
    let over = |over| Some(Act::Over(over));
    let later = show(&pane, 76, 24);
    assert!(!later.text().contains("Full access"), "{}", later.text());
    assert_eq!(acts(&later, full), over(Over::Access));
    assert!(later.text().contains("24% context"));
    pane.entries.clear();
    pane.card.project = "orchard".to_owned();
    pane.here = "Desk".to_owned();
    for (w, h) in [(110, 30), (76, 24), (60, 24), (40, 12)] {
        let first = show(&pane, w, h);
        let text = first.text();
        assert_eq!(acts(&first, "Full access"), over(Over::Access), "{text}");
        assert_eq!(acts(&first, "Claude Opus"), over(Over::Models), "{text}");
        assert_eq!(acts(&first, "orchard"), over(Over::Projects), "{text}");
        assert_eq!(acts(&first, "Desk"), over(Over::Computers), "{text}");
    }
    pane.access = "Project only".to_owned();
    let text = show(&pane, 76, 24).text();
    assert!(text.contains(&format!("{}  Project only", Icon::Guarded.words())));
}

#[test]
fn what_matters_least_leaves_a_narrow_box_first() {
    let mut pane = talked();
    let order = [
        "24% context".to_owned(),
        Icon::Prompts.words().to_owned(),
        "High".to_owned(),
        Icon::Attach.words().to_owned(),
    ];
    let mut before = order.len();
    for w in (20..=76).rev() {
        let text = show(&pane, w, 24).text();
        let there = order.iter().rev().take_while(|o| text.contains(*o)).count();
        assert!(there <= before, "{w}: {text}");
        before = there;
        let kept = text.contains(Icon::Full.words()) && text.contains('↑');
        assert!(kept && text.contains("Claude"), "{w}: {text}");
    }
    assert_eq!(before, 0);
    pane.model = "A model with a very long name indeed".to_owned();
    let text = show(&pane, 40, 12).text();
    assert!(text.contains("A model with") && text.contains(Icon::Full.words()));
}

#[test]
fn the_button_sends_and_stops_only_while_nothing_is_written() {
    let mut pane = talked();
    let idle = show(&pane, 60, 24);
    assert!(!matches!(acts(&idle, "↑"), Some(Act::Send { .. })));
    pane.card.state = State::Working;
    let runs = show(&pane, 60, 24);
    assert_eq!(acts(&runs, "■"), Some(Act::Stop));
    assert!(!runs.text().contains('↑'));
    type_in(&mut pane, "go on");
    let typed = show(&pane, 60, 24);
    assert_eq!(acts(&typed, "↑"), Some(Act::Send { queue: false }));
    assert!(!typed.text().contains('■'));
}

#[test]
fn a_notice_is_read_whole_in_the_edge_or_above_it() {
    let mut pane = talked();
    let before = height(&pane, 60, 24);
    pane.notice = "Attached plan.md".to_owned();
    assert_eq!(height(&pane, 60, 24), before);
    let text = show(&pane, 60, 24).text();
    assert!(text.lines().last().is_some_and(|l| l.contains("plan.md ─")));
    let long = "This message is a good deal longer than the lower edge of the box is wide";
    long.clone_into(&mut pane.notice);
    assert_eq!(height(&pane, 60, 24), before.saturating_add(2));
    let text = show(&pane, 60, 24).text();
    assert!(
        text.contains("This message") && text.contains("is wide"),
        "{text}"
    );
    pane.ask = asks(1).ask;
    "Not now".clone_into(&mut pane.notice);
    assert!(show(&pane, 60, 24).text().contains("Not now"));
}

/// The terminal's own background shows wherever nothing is chosen.
#[test]
fn nothing_at_rest_has_a_ground() {
    let look = shots::look("dark");
    let mut waiting = talked();
    waiting.queue = vec!["Then the tests".to_owned()];
    waiting.write.files = vec!["/a/one.md".to_owned()];
    waiting.write.files.clear();
    for pane in [talked(), waiting, asks(4), Pane::default()] {
        let canvas = show(&pane, 80, 30);
        assert!(canvas.rows().flatten().all(|c| c.ground == look.ground));
    }
}

fn asks(lines: usize) -> Pane {
    let what: Vec<String> = (1..=lines).map(|n| format!("line {n}")).collect();
    Pane {
        ask: Some(Ask {
            what: what.join("\n"),
            why: "Because.".to_owned(),
            ticket: "one".to_owned(),
            ..Ask::default()
        }),
        ..talked()
    }
}

const YES: Act = Act::Permission { allow: true };
const NO: Act = Act::Permission { allow: false };

#[test]
fn nothing_is_allowed_before_all_of_it_was_shown() {
    let mut pane = asks(40);
    assert_eq!(
        press(&mut pane, KeyCode::Char('1'), NONE),
        Some(Act::Redraw)
    );
    for _ in 0..3 {
        let canvas = show(&pane, 60, 24);
        let zones = (0..24).filter_map(|y| canvas.hit(5, y));
        assert!(!zones.into_iter().any(|act| *act == YES));
        assert!(!may_allow(&pane));
        // Without a drawing in between, more keys show nothing more.
        for _ in 0..9 {
            assert_ne!(press(&mut pane, KeyCode::Enter, NONE), Some(YES));
        }
        assert_eq!(press(&mut pane, KeyCode::Char('2'), NONE), Some(NO));
        pane.write.memory.read.set(super::edit::Read::default());
    }
    for _ in 0..20 {
        show(&pane, 60, 24);
        if may_allow(&pane) {
            break;
        }
        press(&mut pane, KeyCode::PageDown, NONE);
    }
    assert!(show(&pane, 60, 24).text().contains("Because."));
    assert_eq!(press(&mut pane, KeyCode::Char('1'), NONE), Some(YES));
    // Another request starts from nothing, even with the same words.
    if let Some(ask) = &mut pane.ask {
        ask.ticket = "two".to_owned();
    }
    assert_eq!(
        press(&mut pane, KeyCode::Char('1'), NONE),
        Some(Act::Redraw)
    );
}

#[test]
fn every_line_was_on_the_screen_before_yes() {
    for (w, h, lines) in [(40, 12, 9), (60, 24, 70), (24, 14, 30), (100, 40, 25)] {
        let mut pane = asks(lines);
        let mut seen = String::new();
        for _ in 0..200 {
            seen.push_str(&show(&pane, w, h).text());
            if press(&mut pane, KeyCode::Enter, NONE) == Some(YES) {
                break;
            }
        }
        for n in 1..=lines {
            assert!(seen.contains(&format!("line {n}")), "{n} at {w}x{h}");
        }
        assert!(seen.contains("Because."));
        assert!(may_allow(&pane));
    }
}

#[test]
fn what_cannot_be_seen_is_spelled_out() {
    let mut pane = asks(1);
    if let Some(ask) = &mut pane.ask {
        ask.what = "rm a\u{202e}b\u{200b}\u{1b}[8m".to_owned();
    }
    let text = show(&pane, 60, 24).text();
    assert!(text.contains("rm a\\u{202e}b\\u{200b}\\u{1b}[8m"), "{text}");
}

#[test]
fn a_question_mid_sentence_is_not_answered_by_the_sentence() {
    let mut pane = asks(1);
    type_in(&mut pane, "");
    pane.write.text = "I have".to_owned();
    show(&pane, 60, 24);
    assert_eq!(press(&mut pane, KeyCode::Enter, NONE), Some(Act::Redraw));
    assert_eq!(
        press(&mut pane, KeyCode::Char('1'), NONE),
        Some(Act::Redraw)
    );
    assert_eq!(press(&mut pane, KeyCode::Enter, NONE), Some(YES));
    if let Some(ask) = &mut pane.ask {
        ask.need = Need::Password;
    }
    show(&pane, 60, 24);
    assert!(!may_allow(&pane));
}

#[test]
fn the_longest_message_is_quick_to_write_in() {
    let mut pane = talked();
    paste(&mut pane, &"read the port 日本 ".repeat(6000));
    // The quickest of ten letters, since other tests run beside this one.
    // Nothing here has the help of the optimizer.
    let quickest = (0..10).map(|_| {
        let start = std::time::Instant::now();
        type_in(&mut pane, "a");
        press(&mut pane, KeyCode::Up, NONE);
        show(&pane, 80, 24);
        start.elapsed().as_millis()
    });
    let quickest = quickest.min().unwrap_or(u128::MAX);
    assert!(quickest < 800, "{quickest} ms");
}

#[test]
fn any_size_is_drawn() {
    for pane in [talked(), asks(20), Pane::default()] {
        for w in 0..60 {
            for h in 0..16 {
                show(&pane, w, h);
            }
        }
    }
}
