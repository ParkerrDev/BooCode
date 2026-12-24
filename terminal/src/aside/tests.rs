use super::{draw, key, rows, scroll};
use crate::{
    act::Act,
    model::{Card, Focus, Screen, Side, TaskState},
    samples, shots,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn press(screen: &mut Screen, code: KeyCode) -> Option<Act> {
    key(&mut screen.aside, KeyEvent::new(code, KeyModifiers::NONE))
}

fn picture(screen: &Screen, (w, h): (u16, u16), theme: &str, name: &str) -> String {
    let look = shots::look(theme);
    let (mut canvas, area) = shots::blank(w, h, &look);
    draw(&mut canvas, area, screen, &look);
    if !name.is_empty() {
        shots::save(&canvas, &format!("aside-{name}-{theme}"));
    }
    canvas.text()
}

#[test]
fn it_shows_what_the_thread_has() {
    let mut screen = samples::screen();
    for (h, theme) in [(60, "dark"), (35, "light"), (24, "black"), (12, "dark")] {
        picture(&screen, (36, h), theme, &h.to_string());
    }
    let text = picture(&screen, (36, 60), "dark", "");
    for words in [
        "~/code/orchard",
        "port-env",
        "#42",
        "open",
        "+18",
        "-4",
        "2/4",
        "2 running",
        "resets in",
    ] {
        assert!(text.contains(words), "{words} in\n{text}");
    }
    screen.focus = Focus::Aside;
    screen.aside.closed = vec![Side::Place, Side::Usage];
    let text = picture(&screen, (36, 35), "dark", "folded");
    assert!(
        text.contains("▸ Changes") && !text.contains("server.ts"),
        "{text}"
    );
    let text = picture(&samples::empty(), (36, 24), "dark", "empty");
    assert!(!text.contains("Tasks"), "{text}");
}

#[test]
fn the_keys_stop_only_where_something_happens() {
    let mut screen = samples::screen();
    screen.focus = Focus::Aside;
    picture(&screen, (36, 14), "dark", "");
    let mut acts = Vec::new();
    for _ in 0..40 {
        acts.extend(press(&mut screen, KeyCode::Enter));
        let text = picture(&screen, (36, 14), "dark", "");
        assert!(text.contains('▌'), "{text}");
        press(&mut screen, KeyCode::Down);
    }
    acts.dedup();
    assert_eq!(
        acts.first(),
        Some(&Act::Link("https://example.com/orchard/pull/42".to_owned()))
    );
    assert!(acts.contains(&Act::File(2)));
    assert!(acts.contains(&Act::Section(Side::Tasks)));
    assert!(acts.contains(&Act::Open {
        thread: 21,
        beside: false
    }));
    press(&mut screen, KeyCode::Home);
    assert!(picture(&screen, (36, 14), "dark", "keys").contains("~/code/orchard"));
}

#[test]
fn agents_stand_below_what_started_them() {
    let mut screen = samples::screen();
    let text = picture(&screen, (36, 60), "dark", "");
    let names: Vec<&str> = text
        .lines()
        .skip_while(|l| !l.contains("Agents"))
        .skip(1)
        .take(4)
        .collect();
    let order = [
        "Check the deploy",
        "Read run.sh",
        "Find every",
        "Run the tests",
    ];
    for (line, words) in names.iter().zip(order) {
        assert!(line.contains(words), "{words} in {line}");
    }
    // A long chain and a circle both end.
    let agent = |id, parent| Card {
        id,
        parent: Some(parent),
        title: format!("t{id}"),
        ..Card::default()
    };
    screen.aside.agents = (2..200).map(|id| agent(id, id - 1)).collect();
    screen
        .aside
        .agents
        .extend([agent(300, 301), agent(301, 300)]);
    picture(&screen, (36, 60), "dark", "deep");
    screen.aside.tasks = (0..90)
        .map(|n| {
            let state = if n < 50 {
                TaskState::Done
            } else {
                TaskState::Waiting
            };
            (format!("Task {n}"), state)
        })
        .collect();
    let text = picture(&screen, (36, 60), "dark", "tasks");
    assert!(
        text.contains("Task 50") && text.contains("78 more"),
        "{text}"
    );
    let all = rows::rows(&screen.aside, rows::Beside::default());
    assert!(all.len() < 80);
}

#[test]
fn the_wheel_stops_at_both_ends() {
    let mut screen = samples::screen();
    let first = picture(&screen, (36, 12), "dark", "");
    scroll(&mut screen.aside, 500);
    let last = picture(&screen, (36, 12), "dark", "");
    assert!(last.contains("96%"), "{last}");
    scroll(&mut screen.aside, -1);
    assert_ne!(picture(&screen, (36, 12), "dark", ""), last);
    scroll(&mut screen.aside, -500);
    assert_eq!(picture(&screen, (36, 12), "dark", ""), first);
}

#[test]
fn no_size_breaks_it() {
    let mut screen = samples::screen();
    screen.focus = Focus::Aside;
    screen.aside.folder = "~/a/very/long/folder/名前/that/does/not/fit".to_owned();
    for w in 0..44 {
        for h in 0..34 {
            picture(&screen, (w, h), "dark", "");
        }
    }
}
