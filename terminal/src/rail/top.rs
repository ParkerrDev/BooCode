//! Above the list: the app's name, the search, and how the list is sorted.
use crate::{
    act::{Act, Over},
    draw::{Area, Canvas, Icon, Ink, Look, columns},
    model::Rail,
};

/// The search has a border of its own in a window this high.
const ROOMY: u16 = 32;

/// Draws it at the top of `body` and returns the lines it took.
pub fn draw(canvas: &mut Canvas, body: Area, rail: &Rail, look: &Look) -> u16 {
    let roomy = body.h >= ROOMY;
    let room = body.left(2).1;
    canvas.put(room.line(0), "BooCode", Ink::new(look.text).bold());
    let mut tools = body.line(0);
    let palette = Act::Over(Over::Palette);
    tool(canvas, &mut tools, Icon::Rail, Act::ToggleRail, look);
    if !roomy {
        tool(canvas, &mut tools, Icon::New, NEW, look);
        tool(canvas, &mut tools, Icon::Search, palette, look);
        tabs(canvas, body.line(1), rail, look);
        return if body.h >= 16 { 3 } else { 2 };
    }
    let (_, rest) = body.top(2);
    let (search, below) = rest.top(3);
    let (_, search) = search.left(1);
    let (search, new) = search.left(search.w.saturating_sub(4));
    let inner = canvas.frame(search, "", Ink::new(look.line));
    let inner = inner.inside(1, 0);
    let muted = Ink::new(look.muted);
    canvas.put(inner, &format!("{} Search", Icon::Search.words()), muted);
    if inner.w >= 20 {
        canvas.put_right(inner, "ctrl+k", Ink::new(look.faint));
    }
    canvas.zone(search, palette);
    let mut new = new.line(1);
    tool(canvas, &mut new, Icon::New, NEW, look);
    tabs(canvas, below.line(0), rail, look);
    7
}

const NEW: Act = Act::New { project: None };

/// One picture at the right end of `line`, which gets shorter by it.
fn tool(canvas: &mut Canvas, line: &mut Area, icon: Icon, act: Act, look: &Look) {
    let (rest, place) = line.left(line.w.saturating_sub(3));
    canvas.put(place.left(1).1, icon.words(), Ink::new(look.muted));
    canvas.zone(place, act);
    *line = rest;
}

fn tabs(canvas: &mut Canvas, line: Area, rail: &Rail, look: &Look) {
    let mut room = line.left(1).1;
    for (words, recent) in [("Projects", false), ("Recent", true)] {
        let (tab, rest) = room.left(columns(words).saturating_add(2));
        let ink = if rail.recent == recent {
            Ink::new(look.text).bold()
        } else {
            Ink::new(look.muted)
        };
        canvas.put(tab.left(1).1, words, ink);
        canvas.zone(tab, Act::Recent(recent));
        room = rest;
    }
}
