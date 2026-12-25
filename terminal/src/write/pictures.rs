//! Pictures of the box in the states a person meets. See `shots`.
use super::{Memory, draw, height, insert};
use crate::{
    draw::Area,
    model::{Ask, Need, Pane, State, Write},
    samples, shots,
};

fn shoot(pane: &Pane, (w, h): (u16, u16), theme: &str, name: &str) {
    let look = shots::look(theme);
    let (mut canvas, _) = shots::blank(w, h, &look);
    let whole = Area::new(0, 0, w, h);
    let low = height(pane, whole.w, h);
    let area = whole.top(h.saturating_sub(low)).1;
    draw(&mut canvas, area, pane, true, &look);
    shots::save(&canvas, name);
}

const LONG: &str = "Read the port from the environment, and keep 3000 as the default.\n\nThe places I know of are @src/server.ts and @deploy/run.sh, but there may be more. 日本語も少し 👩‍💻\n\n1. Look for every use of the port\n2. Change them in one commit\n3. Say so in the README, with $clean-readme";

fn written(words: &str) -> Pane {
    let mut pane = Pane {
        queue: Vec::new(),
        started: None,
        ..samples::pane()
    };
    pane.card.state = State::Idle;
    insert(&mut pane, words);
    pane
}

#[test]
fn the_box() {
    let wide = (96, 16);
    shoot(&written(""), wide, "dark", "write-empty");
    shoot(&samples::pane(), wide, "dark", "write-working");
    for theme in ["dark", "black", "light"] {
        let name = format!("write-tall-{theme}");
        shoot(&samples::pane(), (96, 26), theme, &name);
    }
    let mut full = written(LONG);
    full.write.files = vec!["notes/ports.md".to_owned(), "plan.png".to_owned()];
    full.write.mark = Some(33);
    full.write.at = 5;
    shoot(&full, (96, 36), "dark", "write-long");
    shoot(&full, (96, 36), "light", "write-long-light");
    shoot(&full, (40, 12), "dark", "write-small");
    let new = Pane {
        entries: Vec::new(),
        older: false,
        write: Write {
            memory: Memory::default(),
            ..Write::default()
        },
        ..written("")
    };
    shoot(&new, (120, 14), "dark", "write-new");
    shoot(&new, (60, 24), "dark", "write-new-narrow");
    shoot(&new, (40, 12), "dark", "write-new-small");
}

#[test]
fn the_question() {
    shoot(&samples::asking(), (96, 16), "dark", "ask");
    shoot(&samples::asking(), (96, 16), "light", "ask-light");
    shoot(&samples::asking(), (40, 12), "dark", "ask-small");
    let lines: Vec<String> = (1..=30)
        .map(|n| format!("install -m 644 build/part-{n}.conf /etc/orchard/part-{n}.conf"))
        .collect();
    let root = Pane {
        ask: samples::asking().ask.map(|ask| Ask {
            need: Need::Root,
            ..ask
        }),
        ..samples::asking()
    };
    for theme in ["dark", "black", "light"] {
        shoot(&root, (96, 26), theme, &format!("ask-tall-{theme}"));
    }
    let long = Pane {
        ask: Some(Ask {
            what: lines.join("\n"),
            why: "The service reads its settings from there.".to_owned(),
            need: Need::Root,
            ..Ask::default()
        }),
        ..samples::asking()
    };
    shoot(&long, (96, 24), "dark", "ask-long");
    shoot(&long, (40, 12), "dark", "ask-long-small");
}
