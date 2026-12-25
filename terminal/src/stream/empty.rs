//! A thread in which nothing was said yet.
use super::{View, title};
use crate::draw::{Area, Canvas, Ink, columns};

const WORDS: &str = "What should we work on?";

/// The bird of the app, two rows of it in every line.
const BIRD: [&str; 12] = [
    "....ppppp...",
    "...ppppppp..",
    "..rrrpppppp.",
    ".rrrlwwwpppp",
    ".bbrlwkwllpp",
    "bbbklwwwlllp",
    "bbbkklllllll",
    "bb.gllllllgg",
    ".b..glllgggg",
    "....gggggggg",
    ".....ggggggg",
    ".......ggggg",
];

fn color(dot: u8) -> Option<u32> {
    Some(match dot {
        b'p' => 0x00a6_9afa,
        b'g' => 0x0077_c952,
        b'l' => 0x00b4_e95e,
        b'r' => 0x00fa_5359,
        b'k' => 0x0013_1319,
        b'b' => 0x00ff_e4b9,
        b'w' => 0x00ff_f2cd,
        _ => return None,
    })
}

/// Half blocks. Where the bird is not, the terminal shows.
fn bird(canvas: &mut Canvas, area: Area) {
    for (y, rows) in (0_u16..).zip(BIRD.chunks(2)) {
        let [high, low] = rows else { continue };
        for (x, (high, low)) in (0_u16..).zip(high.bytes().zip(low.bytes())) {
            let place = area.line(y).left(x).1.left(1).0;
            match (color(high), color(low)) {
                (Some(high), Some(low)) => canvas.put(place, "▀", Ink::new(high).on(low)),
                (Some(high), None) => canvas.put(place, "▀", Ink::new(high)),
                (None, Some(low)) => canvas.put(place, "▄", Ink::new(low)),
                (None, None) => continue,
            };
        }
    }
}

/// The part of a line in the middle that is this wide.
fn middle(line: Area, wide: u16) -> Area {
    let wide = wide.min(line.w);
    let left = line.w.saturating_sub(wide) / 2;
    line.left(left).1.left(wide).0
}

/// Fills the place where a conversation will be. What can be chosen stands on
/// the box below. False when something was said already.
pub fn draw(canvas: &mut Canvas, area: Area, view: &View<'_>) -> bool {
    if !title::blank(view.pane) {
        return false;
    }
    let look = view.look;
    let high: u16 = if area.h >= 12 && area.w >= 24 { 7 } else { 0 };
    let used = high.saturating_add(1);
    if area.h < used || area.w < columns(WORDS) {
        return true;
    }
    let (_, mut room) = area.top(area.h.saturating_sub(used) / 2);
    if high > 0 {
        bird(canvas, middle(room.top(6).0, 12));
        room = room.top(high).1;
    }
    let line = middle(room.line(0), columns(WORDS));
    canvas.put(line, WORDS, Ink::new(look.text).bold());
    true
}
