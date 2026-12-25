//! A number in large digits, two dots to a line.
use crate::draw::{Area, Canvas, Ink};

/// Lines a large number takes.
pub const HIGH: u16 = 3;

/// Five rows of dots, the lowest bit at the right.
fn dots(c: char) -> Option<[u8; 5]> {
    Some(match c {
        '0' => [15, 9, 9, 9, 15],
        '1' => [6, 2, 2, 2, 7],
        '2' => [15, 1, 15, 8, 15],
        '3' => [15, 1, 7, 1, 15],
        '4' => [9, 9, 15, 1, 1],
        '5' => [15, 8, 15, 1, 15],
        '6' => [15, 8, 15, 9, 15],
        '7' => [15, 1, 1, 1, 1],
        '8' => [15, 9, 15, 9, 15],
        '9' => [15, 9, 15, 1, 15],
        '$' => [15, 20, 14, 5, 30],
        'K' => [9, 10, 12, 10, 9],
        'M' => [17, 27, 21, 17, 17],
        'B' => [15, 9, 14, 9, 15],
        'T' => [15, 6, 6, 6, 6],
        '.' => [0, 0, 0, 0, 1],
        ',' => [0, 0, 0, 1, 1],
        _ => return None,
    })
}

fn width(c: char) -> u16 {
    match c {
        '.' | ',' => 1,
        '$' | 'M' => 5,
        _ => 4,
    }
}

pub fn columns(words: &str) -> u16 {
    let each = words.chars().map(|c| width(c).saturating_add(1));
    each.fold(0, u16::saturating_add).saturating_sub(1)
}

/// False when it does not fit or has something else than digits.
pub fn put(canvas: &mut Canvas, area: Area, words: &str, ink: Ink) -> bool {
    let known = words.chars().all(|c| dots(c).is_some());
    if !known || area.h < HIGH || columns(words) > area.w {
        return false;
    }
    let mut room = area;
    for c in words.chars() {
        let rows = dots(c).unwrap_or_default();
        let wide = width(c);
        for line in 0..HIGH {
            let row = |at: u16| rows.get(usize::from(at)).copied().unwrap_or_default();
            let above = row(line.saturating_mul(2));
            let below = row(line.saturating_mul(2).saturating_add(1));
            for x in 0..wide {
                let from = wide.saturating_sub(x.saturating_add(1));
                let bit = 1_u8.checked_shl(u32::from(from)).unwrap_or_default();
                let mark = match (above & bit > 0, below & bit > 0) {
                    (true, true) => "█",
                    (true, false) => "▀",
                    (false, true) => "▄",
                    (false, false) => continue,
                };
                canvas.put(room.line(line).left(x).1.left(1).0, mark, ink);
            }
        }
        room = room.left(wide.saturating_add(1)).1;
    }
    true
}
