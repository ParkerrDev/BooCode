use super::{draw, key, paste, rows, scroll, turn, typing};
use crate::{
    act::Act,
    model::{Card, Focus, Group, Meter, Rail, Screen, State},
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
fn it_shows_every_state_in_its_project() {
    let mut screen = samples::screen();
    for theme in ["dark", "black", "light"] {
        let text = picture(&screen, (38, 70), theme, "70");
        for words in [
            "BooCode",
            "Search",
            "Projects",
            "Recent",
            "orchard 4",
            "lantern 3",
            "Without threads 1",
            "Snoozed 1",
            "Settled 2",
            "Approval",
            "Failed",
            "Draft",
            "Desk",
            "Studio",
            "2/4",
            "✻",
            "⌬",
            "Check the deploy",
        ] {
            assert!(text.contains(words), "{words} in\n{text}");
        }
        assert!(!text.contains("Upgrade to Node 24"), "{text}");
        assert!(!text.contains("meadow"), "{text}");
    }
    screen.rail.recent = true;
    let text = picture(&screen, (38, 70), "dark", "recent");
    assert!(
        !text.contains("orchard 4") && text.contains("orchard"),
        "{text}"
    );
    assert!(!text.contains("Without threads"), "{text}");
    screen.rail.recent = false;
    screen.focus = Focus::Rail;
    screen.rail.at = 4;
    turn(&mut screen.rail, Group::Settled);
    let text = picture(&screen, (38, 70), "dark", "keys");
    assert!(text.contains("Upgrade to Node 24"), "{text}");
    assert!(text.contains("enter open"), "{text}");
    for (h, theme) in [(45, "dark"), (35, "black"), (24, "light"), (12, "dark")] {
        picture(&screen, (38, h), theme, &h.to_string());
    }
}

/// The terminal's own background shows everywhere, clear or not.
#[test]
fn nothing_here_paints_a_ground() {
    let look = shots::look("dark");
    let mut screen = samples::screen();
    for focus in [Focus::Rail, Focus::Write] {
        screen.focus = focus;
        let (mut canvas, area) = shots::blank(38, 60, &look);
        draw(&mut canvas, area, &screen, &look);
        assert!(canvas.rows().flatten().all(|c| c.ground == look.ground));
    }
}

#[test]
fn facts_leave_in_order_as_it_narrows() {
    let look = shots::look("dark");
    let mut screen = samples::screen();
    let (mut all, area) = shots::blank(48, 14 * 9, &look);
    screen.rail.cards.truncate(2);
    screen.rail.cards.remove(0);
    for (at, w) in (0_u16..).zip([48_u16, 42, 38, 34, 28, 22, 16, 10, 4]) {
        let part = area.top(at * 14).1.top(13).0.left(w).0;
        draw(&mut all, part, &screen, &look);
    }
    shots::save(&all, "rail-narrow");
    let line = |w| {
        let text = picture(&screen, (w, 20), "dark", "");
        let found = text.lines().find(|l| l.contains('✻') || l.contains('⌬'));
        found.unwrap_or_default().to_owned()
    };
    let wide = line(60);
    for fact in ["Desk", "port-env", "2/4", "1 issue", "#42"] {
        assert!(wide.contains(fact), "{fact} in {wide}");
    }
    let near = line(38);
    assert!(!near.contains("issue"), "{near}");
    for fact in ["Desk", "port-", "2/4", "#42"] {
        assert!(near.contains(fact), "{fact} in {near}");
    }
    let small = line(24);
    assert!(small.contains("Desk") && !small.contains("port"), "{small}");
}

#[test]
fn an_empty_meter_never_warns() {
    let look = shots::look("dark");
    let mut screen = samples::screen();
    let empty = |name: &str| Meter {
        account: name.to_owned(),
        window: "week".to_owned(),
        ..Meter::default()
    };
    screen.rail.meters = vec![empty("Claude"), empty("Codex")];
    let (mut canvas, area) = shots::blank(38, 40, &look);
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
    picture(&screen, (38, 24), "dark", "");
    press(&mut screen, KeyCode::Home);
    let mut seen = Vec::new();
    for _ in 0..20 {
        let row = (screen.rail.at, screen.rail.on);
        if seen.last() == Some(&row) {
            break;
        }
        seen.push(row);
        let text = picture(&screen, (38, 24), "dark", "");
        assert!(text.contains('▌'), "{text}");
        press(&mut screen, KeyCode::Down);
    }
    // Ten cards and agents that show, and the names of three folded groups.
    assert_eq!(seen.len(), 13, "{seen:?}");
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
    let orchard = Group::project("orchard");
    screen.rail.at = 0;
    screen.rail.on = None;
    assert_eq!(press(&mut screen, KeyCode::Left), Some(Act::Group(orchard)));
    turn(&mut screen.rail, orchard);
    assert_eq!(
        press(&mut screen, KeyCode::Char('n')),
        Some(Act::New { project: Some(1) })
    );
    assert_eq!(
        press(&mut screen, KeyCode::Right),
        Some(Act::Group(orchard))
    );
    turn(&mut screen.rail, orchard);
    press(&mut screen, KeyCode::Down);
    assert_eq!(screen.rail.at, 0);
    assert_eq!(press(&mut screen, KeyCode::Tab), Some(Act::Recent(true)));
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
    picture(&screen, (38, 24), "dark", "rename");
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
    picture(&screen, (38, 35), "dark", "");
    press(&mut screen, KeyCode::End);
    press(&mut screen, KeyCode::Up);
    press(&mut screen, KeyCode::Up);
    for _ in 0..40 {
        press(&mut screen, KeyCode::PageUp);
    }
    let text = picture(&screen, (38, 35), "dark", "500");
    assert!(text.contains('▌'), "{text}");
    scroll(&mut screen.rail, 40);
    let moved = picture(&screen, (38, 35), "dark", "");
    assert_ne!(moved, text);
    scroll(&mut screen.rail, i32::MAX);
    picture(&screen, (38, 35), "light", "end");
    let text = picture(&samples::empty(), (38, 24), "dark", "empty");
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
    let list = |cards: &[Card]| Rail {
        cards: cards.to_vec(),
        ..Rail::default()
    };
    let cards = [card(1, 2), card(2, 1), card(3, 3), card(4, 99), card(5, 4)];
    let tree = rows::tree(&list(&cards));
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
    let tree = rows::tree(&list(&cards));
    assert_eq!(tree.groups, [(Group::Loose, vec![0])]);
}
