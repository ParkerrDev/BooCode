use super::{draw, key, paste, rows, scroll, turn, typing};
use crate::{
    act::Act,
    model::{Card, Focus, Group, Meter, Screen, State},
    samples, shots,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn press(screen: &mut Screen, code: KeyCode) -> Option<Act> {
    key(&mut screen.rail, KeyEvent::new(code, KeyModifiers::NONE))
}

fn picture(screen: &Screen, (w, h): (u16, u16), theme: &str, name: &str) -> String {
    let look = shots::look(theme);
    let (mut canvas, area) = shots::blank(w, h, &look);
    draw(&mut canvas, area, screen, &look);
    if !name.is_empty() {
        shots::save(&canvas, &format!("rail-{name}-{theme}"));
    }
    let text = canvas.text();
    assert!(text.lines().count() <= usize::from(h));
    text
}

#[test]
fn it_shows_every_state_in_its_group() {
    let mut screen = samples::screen();
    for theme in ["dark", "black", "light"] {
        let text = picture(&screen, (34, 60), theme, "60");
        for words in [
            "Desk",
            "Needs you",
            "Working",
            "Recent",
            "▸ Snoozed 1",
            "▸ Settled 2",
        ] {
            assert!(text.contains(words), "{words} in\n{text}");
        }
        assert!(text.contains("lantern · Studio"), "{text}");
        assert!(text.contains("Draft"), "{text}");
        assert!(!text.contains("Upgrade to Node 24"), "{text}");
    }
    screen.focus = Focus::Rail;
    screen.rail.at = 4;
    turn(&mut screen.rail, Group::Settled);
    let text = picture(&screen, (34, 60), "dark", "keys");
    assert!(text.contains("▾ Settled 2"), "{text}");
    assert!(text.contains("Upgrade to Node 24"), "{text}");
    assert!(text.contains("enter open"), "{text}");
    for (h, theme) in [(35, "dark"), (24, "light"), (12, "dark")] {
        picture(&screen, (34, h), theme, &h.to_string());
    }
}

#[test]
fn facts_leave_in_order_as_it_narrows() {
    let look = shots::look("dark");
    let mut screen = samples::screen();
    let (mut all, area) = shots::blank(44, 9 * 5, &look);
    for (at, w) in (0_u16..).zip([44_u16, 40, 34, 28, 22, 16, 10, 4, 1]) {
        screen.rail.cards.truncate(2);
        screen
            .rail
            .cards
            .drain(..screen.rail.cards.len().min(2) - 1);
        let part = area.top(at * 5).1.top(5).0.left(w).0;
        draw(&mut all, part, &screen, &look);
    }
    shots::save(&all, "rail-narrow");
    let wide = picture(&screen, (60, 20), "dark", "");
    let line = |text: &str| {
        text.lines()
            .find(|l| l.contains("orchard"))
            .map(str::to_owned)
    };
    let wide = line(&wide).unwrap_or_default();
    for fact in ["port-env", "2/4", "1 issue", "#42", "1m"] {
        assert!(wide.contains(fact), "{fact} in {wide}");
    }
    let near = line(&picture(&screen, (34, 20), "dark", "")).unwrap_or_default();
    assert!(
        !near.contains("issue") && near.contains("#42") && near.contains("2/4"),
        "{near}"
    );
    let small = line(&picture(&screen, (18, 20), "dark", "")).unwrap_or_default();
    assert!(small.contains("orchard") && small.contains("1m"), "{small}");
    assert!(!small.contains("port"), "{small}");
}

#[test]
fn an_empty_meter_never_warns() {
    let look = shots::look("dark");
    let colors = [0.0, 0.5, 0.79, 0.8, 0.96].map(|used| look.level(used));
    assert_eq!(
        colors,
        [look.good, look.good, look.good, look.warn, look.bad]
    );
    let mut screen = samples::screen();
    let empty = |name: &str| Meter {
        account: name.to_owned(),
        window: "week".to_owned(),
        ..Meter::default()
    };
    screen.rail.meters = vec![empty("Claude"), empty("Codex")];
    let (mut canvas, area) = shots::blank(34, 40, &look);
    draw(&mut canvas, area, &screen, &look);
    let red = canvas
        .rows()
        .flatten()
        .filter(|c| c.symbol == '━' && c.ink.color != look.line);
    assert_eq!(red.count(), 0);
    assert!(canvas.text().contains("0%"));
}

#[test]
fn the_keys_reach_every_thread_and_fold_groups() {
    let mut screen = samples::screen();
    screen.focus = Focus::Rail;
    picture(&screen, (34, 24), "dark", "");
    press(&mut screen, KeyCode::Home);
    let mut seen = Vec::new();
    for _ in 0..20 {
        let row = (screen.rail.at, screen.rail.on);
        if seen.last() == Some(&row) {
            break;
        }
        seen.push(row);
        let text = picture(&screen, (34, 24), "dark", "");
        assert!(text.contains('▌'), "{text}");
        press(&mut screen, KeyCode::Down);
    }
    // Eleven cards that show, and the names of two folded groups.
    assert_eq!(seen.len(), 12, "{seen:?}");
    assert_eq!(
        press(&mut screen, KeyCode::Enter),
        Some(Act::Group(Group::Settled))
    );
    turn(&mut screen.rail, Group::Settled);
    press(&mut screen, KeyCode::Down);
    assert_eq!(
        press(&mut screen, KeyCode::Enter),
        Some(Act::Open {
            thread: 11,
            beside: false
        })
    );
    assert_eq!(
        press(&mut screen, KeyCode::Char('s')),
        Some(Act::Settle(11))
    );
    assert_eq!(
        press(&mut screen, KeyCode::Left),
        Some(Act::Group(Group::Settled))
    );
    press(&mut screen, KeyCode::Home);
    assert_eq!(
        press(&mut screen, KeyCode::Left),
        Some(Act::Group(Group::Needs))
    );
    turn(&mut screen.rail, Group::Needs);
    assert_eq!(
        press(&mut screen, KeyCode::Right),
        Some(Act::Group(Group::Needs))
    );
    turn(&mut screen.rail, Group::Needs);
    press(&mut screen, KeyCode::Down);
    assert_eq!(screen.rail.at, 0);
}

#[test]
fn a_title_changes_where_it_stands() {
    let mut screen = samples::screen();
    screen.focus = Focus::Rail;
    press(&mut screen, KeyCode::Char('r'));
    assert!(typing(&screen.rail));
    for _ in 0..3 {
        let word = KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL);
        key(&mut screen.rail, word);
    }
    for c in "日👩‍💻".chars() {
        press(&mut screen, KeyCode::Char(c));
    }
    press(&mut screen, KeyCode::Backspace);
    paste(&mut screen.rail, "本\n語");
    picture(&screen, (34, 24), "dark", "rename");
    let done = press(&mut screen, KeyCode::Enter);
    let title = "Read the port 日本 語".to_owned();
    assert_eq!(
        done,
        Some(Act::Rename {
            thread: 2,
            title: title.clone()
        })
    );
    assert_eq!(
        screen.rail.cards.get(1).map(|c| c.title.clone()),
        Some(title)
    );
    press(&mut screen, KeyCode::Char('r'));
    assert_eq!(press(&mut screen, KeyCode::Esc), Some(Act::Redraw));
    assert!(!typing(&screen.rail));
}

#[test]
fn a_long_list_scrolls_and_an_empty_one_offers_a_start() {
    let mut screen = samples::many(500);
    screen.focus = Focus::Rail;
    picture(&screen, (34, 35), "dark", "");
    press(&mut screen, KeyCode::End);
    press(&mut screen, KeyCode::Up);
    press(&mut screen, KeyCode::Up);
    for _ in 0..40 {
        press(&mut screen, KeyCode::PageUp);
    }
    let text = picture(&screen, (34, 35), "dark", "500");
    assert!(text.contains('▌'), "{text}");
    scroll(&mut screen.rail, 40);
    let moved = picture(&screen, (34, 35), "dark", "");
    assert_ne!(moved, text);
    scroll(&mut screen.rail, i32::MAX);
    picture(&screen, (34, 35), "light", "end");
    let text = picture(&samples::empty(), (34, 24), "dark", "empty");
    assert!(text.contains("New thread"), "{text}");
}

#[test]
fn no_size_breaks_it() {
    for screen in [samples::screen(), samples::empty(), samples::many(40)] {
        for w in 0..40 {
            for h in 0..30 {
                picture(&screen, (w, h), "dark", "");
            }
        }
    }
}

#[test]
fn agents_that_name_each_other_still_show() {
    let card = |id, parent| Card {
        id,
        parent: Some(parent),
        title: format!("t{id}"),
        ..Card::default()
    };
    let cards = [card(1, 2), card(2, 1), card(3, 3), card(4, 99), card(5, 4)];
    let tree = rows::tree(&cards);
    let leads: usize = tree.groups.iter().map(|(_, all)| all.len()).sum();
    let agents: usize = tree.agents.values().map(Vec::len).sum();
    assert_eq!((leads, agents), (4, 1));
    let cards = [
        Card {
            id: 1,
            ..Card::default()
        },
        Card {
            state: State::Waiting,
            ..card(2, 1)
        },
    ];
    let tree = rows::tree(&cards);
    assert_eq!(tree.groups, [(Group::Needs, vec![0])]);
}
