//! A grid of cells to draw on. A cell holds what a person sees as one
//! character, which can be several characters of text.
use super::{
    area::{Area, Ink},
    look::Look,
    paint::{self, Depth},
};
use crate::act::Act;
use anyhow::Result;
use std::{io::Write, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// The second half of a wide character.
pub(super) const HALF: char = '\0';

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cell {
    pub symbol: char,
    /// All of it, when it takes more than one character.
    pub whole: Option<Arc<str>>,
    pub link: Option<Arc<str>>,
    pub ink: Ink,
    pub ground: u32,
}

impl Cell {
    /// The second half of the wide character at its left.
    pub fn half(&self) -> bool {
        self.symbol == HALF
    }

    pub fn words(&self, out: &mut String) {
        match &self.whole {
            Some(whole) => out.push_str(whole),
            None if self.half() => {}
            None => out.push(self.symbol),
        }
    }
}

/// A frame being drawn. Places that react to the mouse are found last first,
/// so what is drawn on top is also clicked first.
#[derive(Clone)]
pub struct Canvas {
    pub area: Area,
    pub(super) ground: u32,
    pub(super) cells: Vec<Cell>,
    zones: Vec<(Area, Act)>,
    /// Where the terminal's own cursor goes, which input methods follow.
    pub cursor: Option<(u16, u16)>,
}

/// What a person sees as one character, and its columns: one or two.
fn glyphs(words: &str) -> impl Iterator<Item = (&str, u16)> {
    words.graphemes(true).filter_map(|cluster| {
        if cluster.chars().any(|c| matches!(c, '\n' | '\t')) {
            return Some((" ", 1));
        }
        if cluster.chars().any(char::is_control) {
            return None;
        }
        match cluster.width() {
            0 => None,
            1 => Some((cluster, 1)),
            _ => Some((cluster, 2)),
        }
    })
}

/// Columns these words take on a canvas.
pub fn columns(words: &str) -> u16 {
    glyphs(words).fold(0, |sum, (_, width)| sum.saturating_add(width))
}

impl Canvas {
    pub fn new(w: u16, h: u16, color: u32, ground: u32) -> Self {
        let blank = Cell {
            symbol: ' ',
            whole: None,
            link: None,
            ink: Ink::new(color),
            ground,
        };
        let count = usize::from(w).saturating_mul(usize::from(h));
        Self {
            area: Area::new(0, 0, w, h),
            ground,
            cells: vec![blank; count],
            zones: Vec::new(),
            cursor: None,
        }
    }

    fn cell(&mut self, x: u16, y: u16) -> Option<&mut Cell> {
        if !self.area.holds(x, y) {
            return None;
        }
        let row = usize::from(y).saturating_mul(usize::from(self.area.w));
        self.cells.get_mut(row.saturating_add(usize::from(x)))
    }

    /// Blanks what is left of a wide character when one half is drawn over.
    fn split(&mut self, x: u16, y: u16) {
        let half = self.cell(x, y).is_some_and(|c| c.half());
        let before = x.checked_sub(1).filter(|_| half);
        let after = x.checked_add(1).filter(|_| !half);
        let after = after.filter(|x| self.cell(*x, y).is_some_and(|c| c.half()));
        for x in before.into_iter().chain(after) {
            if let Some(cell) = self.cell(x, y) {
                cell.symbol = ' ';
                cell.whole = None;
            }
        }
    }

    pub fn fill(&mut self, area: Area, ground: u32) {
        let right = area.right().min(self.area.w);
        for y in area.y..area.bottom().min(self.area.h) {
            for x in area.x..right {
                self.split(x, y);
                if let Some(cell) = self.cell(x, y) {
                    let ink = Ink::new(cell.ink.color);
                    *cell = Cell {
                        symbol: ' ',
                        whole: None,
                        link: None,
                        ink,
                        ground,
                    };
                }
            }
        }
    }

    /// Another ground under what is already drawn.
    pub fn tint(&mut self, area: Area, ground: u32) {
        for y in area.y..area.bottom().min(self.area.h) {
            for x in area.x..area.right().min(self.area.w) {
                if let Some(cell) = self.cell(x, y) {
                    cell.ground = ground;
                }
            }
        }
    }

    /// Makes what is drawn here a link, in terminals that know links.
    pub fn link(&mut self, area: Area, url: &str) {
        let web = url.starts_with("https://") || url.starts_with("http://");
        if !web || url.len() > 2000 || !url.bytes().all(|b| b.is_ascii_graphic()) {
            return;
        }
        let url: Arc<str> = Arc::from(url);
        for y in area.y..area.bottom().min(self.area.h) {
            for x in area.x..area.right().min(self.area.w) {
                if let Some(cell) = self.cell(x, y) {
                    cell.link = Some(Arc::clone(&url));
                }
            }
        }
    }

    /// Writes one line inside `area` and returns the column after it. Text
    /// that does not fit ends in an ellipsis.
    pub fn put(&mut self, area: Area, words: &str, ink: Ink) -> u16 {
        if area.h == 0 || area.w == 0 {
            return area.x;
        }
        let mut need = 0_u16;
        let cut = glyphs(words).any(|(_, width)| {
            need = need.saturating_add(width);
            need > area.w
        });
        let end = area.right().saturating_sub(u16::from(cut));
        let mut x = area.x;
        for (glyph, width) in glyphs(words) {
            if x.saturating_add(width) > end {
                break;
            }
            self.glyph((x, area.y), (glyph, width), ink);
            x = x.saturating_add(width);
        }
        if cut {
            self.set(x, area.y, '…', ink);
            x = x.saturating_add(1);
        }
        x
    }

    /// The same against the right edge. Returns the column it starts at.
    pub fn put_right(&mut self, area: Area, words: &str, ink: Ink) -> u16 {
        let (_, end) = area.left(area.w.saturating_sub(columns(words)));
        self.put(end, words, ink);
        end.x
    }

    fn glyph(&mut self, (x, y): (u16, u16), (glyph, width): (&str, u16), ink: Ink) {
        let mut chars = glyph.chars();
        let first = chars.next().unwrap_or(' ');
        let next = x.saturating_add(1);
        if width == 2 && !self.area.holds(next, y) {
            self.set(x, y, ' ', ink);
            return;
        }
        self.set(x, y, first, ink);
        if chars.next().is_some()
            && let Some(cell) = self.cell(x, y)
        {
            cell.whole = Some(Arc::from(glyph));
        }
        if width == 2 {
            self.split(next, y);
            let left = self.cell(x, y).cloned();
            if let (Some(left), Some(cell)) = (left, self.cell(next, y)) {
                *cell = Cell {
                    symbol: HALF,
                    whole: None,
                    ..left
                };
            }
        }
    }

    fn set(&mut self, x: u16, y: u16, symbol: char, ink: Ink) {
        self.split(x, y);
        if let Some(cell) = self.cell(x, y) {
            *cell = Cell {
                symbol,
                whole: None,
                link: None,
                ink: Ink {
                    ground: None,
                    ..ink
                },
                ground: ink.ground.unwrap_or(cell.ground),
            };
        }
    }

    /// A box with round corners and an optional name in its top edge. Returns
    /// the room inside.
    pub fn frame(&mut self, area: Area, name: &str, ink: Ink) -> Area {
        if area.w < 2 || area.h < 2 {
            return Area { w: 0, h: 0, ..area };
        }
        let (right, bottom) = (
            area.right().saturating_sub(1),
            area.bottom().saturating_sub(1),
        );
        for x in area.x..right {
            self.set(x, area.y, '─', ink);
            self.set(x, bottom, '─', ink);
        }
        for y in area.y..bottom {
            self.set(area.x, y, '│', ink);
            self.set(right, y, '│', ink);
        }
        self.set(area.x, area.y, '╭', ink);
        self.set(right, area.y, '╮', ink);
        self.set(area.x, bottom, '╰', ink);
        self.set(right, bottom, '╯', ink);
        if !name.is_empty() {
            let place = area.line(0).inside(2, 0);
            self.put(place, &format!(" {name} "), ink.bold());
        }
        area.inside(1, 1)
    }

    /// A line down the left edge of an area.
    pub fn rule(&mut self, area: Area, color: u32) {
        for y in area.y..area.bottom().min(self.area.h) {
            self.set(area.x, y, '│', Ink::new(color));
        }
    }

    /// Shows the lines of a taller canvas from `top` on, its clicks included.
    pub fn show(&mut self, area: Area, page: &Self, top: u16) {
        for y in 0..area.h {
            let from = usize::from(y.saturating_add(top));
            let row = page.rows().nth(from).unwrap_or_default();
            for (x, cell) in (0..area.w).zip(row) {
                let place = (area.x.saturating_add(x), area.y.saturating_add(y));
                self.split(place.0, place.1);
                if let Some(own) = self.cell(place.0, place.1) {
                    own.clone_from(cell);
                }
            }
        }
        for (zone, act) in &page.zones {
            let first = zone.y.max(top);
            let last = zone.bottom().min(top.saturating_add(area.h));
            let zone = Area {
                x: zone.x.saturating_add(area.x),
                y: first.saturating_sub(top).saturating_add(area.y),
                w: zone.w,
                h: last.saturating_sub(first),
            };
            self.zones.push((zone, act.clone()));
        }
    }

    /// Clicking here does this.
    pub fn zone(&mut self, area: Area, act: Act) {
        self.zones.push((area, act));
    }

    pub fn hit(&self, x: u16, y: u16) -> Option<&Act> {
        let mut found = self.zones.iter().rev();
        found.find(|(area, _)| area.holds(x, y)).map(|(_, act)| act)
    }

    /// What is clicked here, with its place.
    pub fn zone_at(&self, x: u16, y: u16) -> Option<(Area, &Act)> {
        let mut found = self.zones.iter().rev();
        found
            .find(|(area, _)| area.holds(x, y))
            .map(|(a, act)| (*a, act))
    }

    /// The same place with the lines above and below that do the same.
    pub fn whole_zone(&self, x: u16, y: u16) -> Option<Area> {
        let (mut whole, act) = self.zone_at(x, y)?;
        let same = |area: Area, y: u16| {
            let found = self
                .zone_at(x, y)
                .filter(|(a, other)| *other == act && a.x == area.x);
            found.map(|(a, _)| a).filter(|a| a.w == area.w)
        };
        for _ in 0..4 {
            if let Some(up) = whole.y.checked_sub(1).and_then(|y| same(whole, y)) {
                whole.h = whole.bottom().saturating_sub(up.y);
                whole.y = up.y;
            }
            if let Some(low) = same(whole, whole.bottom()) {
                whole.h = low.bottom().saturating_sub(whole.y);
            }
        }
        Some(whole)
    }

    /// Lights a place up: its quiet words and lines get brighter. The ground
    /// stays the terminal's own.
    pub fn light(&mut self, area: Area, look: &Look, words: bool) {
        let high = look.soft(look.text, 14);
        for y in area.y..area.bottom().min(self.area.h) {
            for x in area.x..area.right().min(self.area.w) {
                let Some(cell) = self.cell(x, y) else {
                    continue;
                };
                if cell.ground == look.raised {
                    cell.ground = high;
                }
                let color = cell.ink.color;
                let edge = matches!(cell.symbol, '─' | '│' | '╭' | '╮' | '╰' | '╯');
                if edge {
                    cell.ink.color = look.bright(color);
                } else if color == look.line || (color == look.faint && !words) {
                    cell.ink.color = look.muted;
                } else if words && (color == look.faint || color == look.muted) {
                    cell.ink.color = look.text;
                }
            }
        }
    }

    pub(crate) fn rows(&self) -> impl Iterator<Item = &[Cell]> {
        self.cells.chunks(usize::from(self.area.w).max(1))
    }

    /// The words on the screen, one line a row. Tests read this.
    #[cfg(test)]
    pub fn text(&self) -> String {
        let rows = self.rows().map(|row| {
            let mut line = String::new();
            for cell in row {
                cell.words(&mut line);
            }
            line.trim_end().to_owned()
        });
        rows.collect::<Vec<_>>().join("\n")
    }

    /// Writes what is different from the frame before, in one piece that the
    /// terminal shows at once.
    pub fn flush(&self, before: Option<&Self>, out: &mut impl Write) -> Result<()> {
        let bytes = paint::difference(self, before, Depth::here())?;
        if !bytes.is_empty() {
            out.write_all(&bytes)?;
        }
        Ok(())
    }
}
