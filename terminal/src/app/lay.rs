//! Where everything stands in a window of this size.
use super::saved::MAX_PANES;
use crate::draw::Area;

/// Smaller than this and nothing can be read.
pub const SMALLEST: (u16, u16) = (40, 12);
const RAIL: u16 = 34;
const ASIDE: u16 = 36;
/// From these widths on, the panel and the list have room beside the panes.
const WITH_ASIDE: u16 = 110;
const WITH_RAIL: u16 = 80;
/// Panes stand side by side from this width on.
const BESIDE: u16 = 100;
/// Lines a pane needs above another one.
const LOW: u16 = 10;

/// What the person wants to see.
#[derive(Clone, Copy, Debug)]
pub struct Wish {
    pub rail: bool,
    pub aside: bool,
    /// Called over the panes, where there is no room beside them.
    pub called: Option<Called>,
    /// Percent of the first column and of the first row.
    pub columns: u16,
    pub rows: u16,
    pub zoom: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Called {
    Rail,
    Aside,
}

impl Default for Wish {
    fn default() -> Self {
        Self {
            rail: true,
            aside: true,
            called: None,
            columns: 50,
            rows: 50,
            zoom: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    pub rail: Option<Area>,
    pub aside: Option<Area>,
    /// The number of each pane that can be seen.
    pub panes: Vec<(usize, Area)>,
    /// The list or the panel covers the panes.
    pub over: bool,
}

pub fn fits(w: u16, h: u16) -> bool {
    w >= SMALLEST.0 && h >= SMALLEST.1
}

/// Whether there is room beside the panes, for the list and for the panel.
pub fn room(w: u16) -> (bool, bool) {
    (w >= WITH_RAIL, w >= WITH_ASIDE)
}

pub fn places((w, h): (u16, u16), wish: Wish, count: usize, active: usize) -> Places {
    let whole = Area::new(0, 0, w, h);
    let (for_rail, for_aside) = room(w);
    let mut found = Places::default();
    let mut middle = whole;
    if wish.rail && for_rail {
        let (rail, rest) = middle.left(RAIL);
        found.rail = Some(rail);
        middle = rest;
    }
    if wish.aside && for_aside {
        let (rest, aside) = middle.left(middle.w.saturating_sub(ASIDE));
        found.aside = Some(aside);
        middle = rest;
    }
    found.panes = panes(middle, wish, count, active);
    match wish.called {
        Some(Called::Rail) if !for_rail => {
            found.rail = Some(whole.left(RAIL.min(w.saturating_sub(4))).0);
            found.over = true;
        }
        Some(Called::Aside) if !for_aside => {
            let from = w.saturating_sub(ASIDE.min(w.saturating_sub(4)));
            found.aside = Some(whole.left(from).1);
            found.over = true;
        }
        _ => {}
    }
    found
}

fn panes(room: Area, wish: Wish, count: usize, active: usize) -> Vec<(usize, Area)> {
    let total = u16::try_from(count.min(MAX_PANES)).unwrap_or_default();
    let cols = if room.w >= BESIDE && total >= 2 { 2 } else { 1 };
    let rows = total.div_ceil(cols);
    if wish.zoom || total <= 1 || room.h < rows.saturating_mul(LOW) {
        return vec![(active, room)];
    }
    let mut all = Vec::new();
    for i in 0..total {
        let (Some(col), Some(row)) = (i.checked_rem(cols), i.checked_div(cols)) else {
            break;
        };
        let (x, w) = span(room.w, col, cols, wish.columns, 40);
        let (y, h) = span(room.h, row, rows, wish.rows, LOW);
        let alone = i.saturating_add(1) == total && col == 0;
        let area = Area {
            x: room.x.saturating_add(x),
            y: room.y.saturating_add(y),
            w: if alone { room.w } else { w },
            h,
        };
        all.push((usize::from(i), area));
    }
    all
}

/// Where part `index` of `count` starts, and how long it is.
fn span(total: u16, index: u16, count: u16, ratio: u16, min: u16) -> (u16, u16) {
    if count == 2 && total >= min.saturating_mul(2) {
        let size = u32::from(total).saturating_mul(u32::from(ratio)) / 100;
        let split = u16::try_from(size)
            .unwrap_or(total / 2)
            .clamp(min, total.saturating_sub(min));
        if index == 0 {
            (0, split)
        } else {
            (split, total.saturating_sub(split))
        }
    } else {
        let part = total.checked_div(count).unwrap_or_default();
        let start = index.saturating_mul(part);
        let length = if index.saturating_add(1) == count {
            total.saturating_sub(start)
        } else {
            part
        };
        (start, length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_tile_the_terminal_without_gaps_and_clamp_on_shrink() {
        for length in [18, 49, 100, 125, 381, 65535] {
            for ratio in [0, 20, 50, 80, 100] {
                let (start, width) = span(length, 0, 2, ratio, 28);
                let (next, last) = span(length, 1, 2, ratio, 28);
                assert_eq!(start, 0);
                assert_eq!(width, next);
                assert_eq!(width.checked_add(last), Some(length));
                if length >= 56 {
                    assert!(width >= 28 && last >= 28);
                }
            }
        }
    }

    /// Every cell belongs to one part, at every size.
    #[test]
    fn nothing_overlaps_and_nothing_is_left_over() {
        for w in (40..=260).step_by(7) {
            for h in (12..=90).step_by(6) {
                for count in 1..=MAX_PANES {
                    let found = places((w, h), Wish::default(), count, 0);
                    let own = found.panes.iter().map(|(_, area)| *area);
                    let all = own.chain(found.rail).chain(found.aside);
                    let cells: u32 = all.map(|a| u32::from(a.w) * u32::from(a.h)).sum();
                    assert_eq!(cells, u32::from(w) * u32::from(h), "{w}x{h} with {count}");
                }
            }
        }
    }

    #[test]
    fn the_sides_leave_a_narrow_window_and_can_be_called_over_it() {
        let at = |w, wish| places((w, 30), wish, 1, 0);
        let wish = Wish::default();
        assert!(at(110, wish).aside.is_some() && at(110, wish).rail.is_some());
        assert!(at(109, wish).aside.is_none() && at(80, wish).rail.is_some());
        assert_eq!(at(79, wish).panes, [(0, Area::new(0, 0, 79, 30))]);
        let called = Wish {
            called: Some(Called::Aside),
            ..wish
        };
        let found = at(40, called);
        assert!(found.over && found.aside == Some(Area::new(4, 0, 36, 30)));
        assert_eq!(found.panes, at(40, wish).panes);
        // With room for it beside the panes it never covers them.
        assert!(!at(200, called).over);
    }

    #[test]
    fn low_windows_show_the_pane_in_use_alone() {
        let found = places((90, 19), Wish::default(), 2, 1);
        assert_eq!(found.panes.iter().map(|p| p.0).collect::<Vec<_>>(), [1]);
        assert_eq!(places((90, 20), Wish::default(), 2, 1).panes.len(), 2);
        assert_eq!(places((240, 60), Wish::default(), 4, 0).panes.len(), 4);
    }
}
