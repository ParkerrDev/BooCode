//! The phone's pages, laid out like T3 Code's app: flat rows, glass bars and
//! grouped cards.
use crate::{Page, State, aside::Tab};
use rune::{Cx, Drag, Edge, El, Phase, ScrollSpec, SwipeEdge, Transition, col, el};

#[path = "../../../assets/figures.rs"]
mod figures;
#[expect(dead_code, reason = "The phone draws some of the desktop's icons.")]
#[path = "../../../assets/icons.rs"]
mod icons;
#[path = "../../../assets/brand.rs"]
mod logo;
#[path = "../../../assets/marks.rs"]
mod marks;

mod apple;
mod chat;
mod composer;
mod computers;
mod drafts;
mod home;
mod over;
mod pulls;
#[cfg(any(test, feature = "samples"))]
pub mod samples;
mod settings;
mod sheets;
mod style;
mod tools;
mod usage;
mod welcome;
mod writer;

use icons::Icon;
use style::Style;

/// How far a finger travels from the left edge to go back.
const SWIPE: f32 = 70.;

// UIKit needs a stationary clipping box even while Rune translates the list.
fn viewport(list: El) -> El {
    col()
        .role("group")
        .a11y_clip()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .shrink()
        .child(list.a11y_omit_bounds())
}

fn scroll(key: &str, stick_bottom: bool) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .grow(1.0)
        .shrink()
        .scroll(ScrollSpec { stick_bottom })
}

/// The room the clock, the keyboard and the home indicator leave.
#[derive(Clone, Copy)]
struct Room {
    top: f32,
    bottom: f32,
    keyboard: bool,
    width: f32,
    height: f32,
}

fn page(s: &State, ui: &Style<'_>, room: Room) -> El {
    match s.page {
        Page::Connect => ui.welcome(s, room),
        Page::Projects => match s.aside.tab {
            Tab::Threads => ui.threads(s, room),
            Tab::Pulls => ui.pulls(s, room),
            Tab::Usage => ui.usage(s, room),
            Tab::Settings => ui.settings(s, room),
        },
        Page::Start | Page::Chat if s.writing() => ui.writing(s, room),
        Page::Start => ui.start(s, room),
        Page::Chat => ui.chat(s, room),
        _ => ui.tool(s, room),
    }
}

/// Pages one step in slide over the ones they came from.
fn name(s: &State) -> (&'static str, bool) {
    match s.page {
        Page::Connect => ("page-welcome", false),
        Page::Projects => ("page-home", false),
        Page::Start | Page::Chat if s.writing() => ("page-writing", true),
        Page::Start => ("page-start", true),
        Page::Chat => ("page-chat", true),
        _ => ("page-tool", true),
    }
}

pub fn screen(s: &State, cx: &mut Cx<State>) -> El {
    let ui = Style::new(cx, s);
    let [top, right, bottom, left] = cx.safe_area();
    let keyboard = cx.keyboard_inset();
    let room = Room {
        top,
        bottom: bottom.max(keyboard),
        keyboard: keyboard > bottom,
        width: cx.window_size().0 - left - right,
        height: cx.window_size().1,
    };
    let (key, inner) = name(s);
    ui.dress(s, key);
    let mut view = col()
        .key(key)
        .w_full()
        .h_full()
        .pl(left)
        .pr(right)
        .fill(ui.screen)
        .child(page(s, &ui, room));
    view = if !s.aside.lively {
        view.transition(Transition::none())
    } else if inner {
        view.transition(Transition::move_edge(Edge::Trailing))
    } else {
        view.transition(Transition::opacity())
    };
    if inner {
        view = view.on_edge_drag(SwipeEdge::Left, 24., |s: &mut State, d: &mut Drag, tx| {
            if d.phase == Phase::Up && !d.cancelled() && d.dx > SWIPE && !s.busy {
                tx.blur();
                s.back();
            }
        });
    }
    el().w_full()
        .h_full()
        .fill(ui.screen)
        .child(view.pin(Some(0.), Some(0.), Some(0.), Some(0.)))
        .children(ui.sheet(s, room))
}
