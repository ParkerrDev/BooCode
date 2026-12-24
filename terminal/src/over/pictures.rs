//! Pictures of every kind of box, over an empty screen. See `shots`.
use super::{Row, Sheet, access, commands, keys, menu, paste, queue, rename, snooze};
use crate::{
    act::{Act, Over},
    model::{PaneKey, State},
    samples, shots,
};
use omarchycode::Reach;

fn shoot(sheet: &Sheet, (w, h): (u16, u16), theme: &str, name: &str) {
    let look = shots::look(theme);
    let (mut canvas, _) = shots::blank(w, h, &look);
    super::draw(&mut canvas, sheet, &look);
    shots::save(&canvas, name);
}

fn palette() -> Sheet {
    let threads = samples::cards().into_iter().map(|card| {
        let state = match card.state {
            State::Working => "working",
            State::Waiting => "asks you",
            _ => "",
        };
        let act = Act::Open {
            thread: card.id,
            beside: false,
        };
        let row = Row::new(card.title, act).detail(card.project);
        row.hint(state).group("Threads")
    });
    let rows = threads.chain(
        commands(Some(1), PaneKey(1))
            .into_iter()
            .map(|row| row.group("Commands")),
    );
    Sheet::new(Over::Palette, rows.collect())
}

fn models() -> Sheet {
    let model = |group: &str, name: &str, detail: &str| {
        let act = Act::Model {
            provider: group.to_owned(),
            model: Some(name.to_owned()),
        };
        Row::new(name, act).detail(detail).group(group)
    };
    let rows = vec![
        model("Claude", "Opus 5.6", "").on(true).hint("default"),
        model("Claude", "Sonnet 5.6", ""),
        model("Claude", "Haiku 5.5", ""),
        model("Codex", "GPT 6.1 Codex", "").hint("default"),
        model("Codex", "GPT 6.1", ""),
        model("OpenCode", "Gemini 4 Pro", "through a key"),
    ];
    let notes = [
        ("Claude", "5h 59% left, week 22% left"),
        ("Codex", "week 4% left"),
    ];
    let notes = notes.map(|(name, left)| (name.to_owned(), left.to_owned()));
    Sheet::new(Over::Models, rows).notes(notes.to_vec())
}

fn skills() -> Sheet {
    let skill = |name: &str, about: &str| Row::new(name, Act::Put(name.to_owned())).detail(about);
    let rows = vec![
        skill(
            "clean-readme",
            "Write or review a README so that a person sees at once what the project does and how to start it.",
        ),
        skill("release", "Prepare a release."),
        skill(
            "safe-refactor",
            "Restructure code and prove that it does the same as before.",
        ),
    ];
    Sheet::new(Over::Skills, rows)
}

#[test]
fn every_box() {
    let (wide, small) = ((110, 34), (40, 12));
    let mut found = palette();
    paste(&mut found, "port");
    let mut nothing = palette();
    paste(&mut nothing, "zebra crossing");
    let cards = samples::cards();
    let card = cards.first().cloned().unwrap_or_default();
    let waiting = samples::pane().queue;
    let boxes = [
        ("palette", palette()),
        ("palette-find", found),
        ("palette-nothing", nothing),
        ("models", models()),
        ("skills", skills()),
        ("access", access(Reach::Computer)),
        ("snooze", snooze(1, 1_798_034_400, 3600)),
        ("rename", rename(1, "Read the port from the environment")),
        ("queue", queue(&waiting, &[])),
        ("menu", menu(&card, None).from(Some((20, 8)))),
        (
            "menu-message",
            menu(&card, Some((1, "Hello", true))).from(Some((90, 30))),
        ),
        ("keys", keys(Some(1), PaneKey(1))),
        ("files-none", Sheet::new(Over::Files, Vec::new())),
    ];
    for (name, sheet) in boxes {
        shoot(&sheet, wide, "dark", &format!("over-{name}"));
        shoot(&sheet, small, "dark", &format!("over-{name}-small"));
    }
    shoot(&palette(), wide, "light", "over-palette-light");
    shoot(&models(), (80, 24), "black", "over-models-black");
}
