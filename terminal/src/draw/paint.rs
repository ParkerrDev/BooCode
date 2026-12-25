//! Turns the difference between two canvases into what a terminal reads.
use super::{
    area::Ink,
    canvas::{Canvas, Cell},
};
use anyhow::Result;
use std::{io::Write, sync::OnceLock};
use unicode_width::UnicodeWidthChar;

/// How many colors the terminal has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Depth {
    Full,
    /// The 256 numbered ones.
    Few,
    None,
}

impl Depth {
    /// What this terminal says about itself, read once.
    pub fn here() -> Self {
        static HERE: OnceLock<Depth> = OnceLock::new();
        *HERE.get_or_init(|| {
            let read = |name| std::env::var(name).unwrap_or_default();
            Self::of(&read("NO_COLOR"), &read("COLORTERM"), &read("TERM"))
        })
    }

    pub fn of(without: &str, colors: &str, term: &str) -> Self {
        if !without.is_empty() {
            return Self::None;
        }
        let full = matches!(colors, "truecolor" | "24bit") || term.ends_with("-direct");
        if full { Self::Full } else { Self::Few }
    }
}

const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

fn far(a: [u8; 3], b: [u8; 3]) -> u32 {
    let parts = a.into_iter().zip(b).map(|(a, b)| {
        let gap = u32::from(a.abs_diff(b));
        gap.saturating_mul(gap)
    });
    parts.fold(0, u32::saturating_add)
}

/// The nearest of the 240 numbered colors every terminal shows alike.
pub(crate) fn near(color: u32) -> u8 {
    let [_, r, g, b] = color.to_be_bytes();
    let level = |part: u8| {
        let near = LEVELS.iter().zip(0_u8..);
        let best = near.min_by_key(|(level, _)| level.abs_diff(part));
        best.map_or((0, 0), |(level, at)| (at, *level))
    };
    let ((ri, rl), (gi, gl), (bi, bl)) = (level(r), level(g), level(b));
    let cube = ri
        .saturating_mul(36)
        .saturating_add(gi.saturating_mul(6))
        .saturating_add(bi)
        .saturating_add(16);
    let steps = (0_u8..24).map(|step| {
        let grey = step.saturating_mul(10).saturating_add(8);
        (far([r, g, b], [grey; 3]), step.saturating_add(232))
    });
    match steps.min() {
        Some((gap, grey)) if gap < far([r, g, b], [rl, gl, bl]) => grey,
        _ => cube,
    }
}

/// A raised row must not fall on the same number as the page under it.
fn near_ground(ground: u32, page: u32) -> u8 {
    let (own, under) = (near(ground), near(page));
    if ground == page || own != under {
        return own;
    }
    match own {
        232..=243 => own.saturating_add(1),
        244..=255 => own.saturating_sub(1),
        231 => 254,
        16 => 233,
        _ => own,
    }
}

/// Colors and weight of a cell. The page itself has no color of its own, so
/// the terminal shows what it has there: a picture, or the windows behind it.
fn pen(out: &mut Vec<u8>, cell: &Cell, page: u32, depth: Depth) -> Result<()> {
    let Ink {
        color,
        bold,
        italic,
        under,
        ..
    } = cell.ink;
    write!(out, "\x1b[0")?;
    for (on, code) in [(bold, 1), (italic, 3), (under, 4)] {
        if on {
            write!(out, ";{code}")?;
        }
    }
    match depth {
        Depth::Full => {
            let ground = Some(cell.ground).filter(|g| *g != page);
            for (code, color) in [(38, Some(color)), (48, ground)] {
                let Some(color) = color else { continue };
                let [_, r, g, b] = color.to_be_bytes();
                write!(out, ";{code};2;{r};{g};{b}")?;
            }
            write!(out, "m")?;
        }
        Depth::Few => {
            write!(out, ";38;5;{}", near(color))?;
            if cell.ground != page {
                write!(out, ";48;5;{}", near_ground(cell.ground, page))?;
            }
            write!(out, "m")?;
        }
        Depth::None => write!(out, "m")?,
    }
    Ok(())
}

/// The state of the terminal while a frame is written.
#[derive(Default)]
struct Brush<'a> {
    out: Vec<u8>,
    at: Option<(u16, u16)>,
    looks: Option<(Ink, u32)>,
    link: Option<&'a str>,
}

impl<'a> Brush<'a> {
    fn cell(&mut self, place: (u16, u16), cell: &'a Cell, page: u32, depth: Depth) -> Result<()> {
        if self.out.is_empty() {
            write!(self.out, "\x1b[?2026h\x1b[?25l")?;
        }
        if self.at != Some(place) {
            self.go(place)?;
        }
        let link = cell.link.as_deref();
        if self.link != link {
            let url = link.unwrap_or_default();
            write!(self.out, "\x1b]8;;{url}\x1b\\")?;
            self.link = link;
        }
        if self.looks != Some((cell.ink, cell.ground)) {
            pen(&mut self.out, cell, page, depth)?;
            self.looks = Some((cell.ink, cell.ground));
        }
        let (x, y) = place;
        if let Some(whole) = &cell.whole {
            // Terminals differ in how far these move the cursor.
            write!(self.out, "  ")?;
            self.go(place)?;
            write!(self.out, "{whole}")?;
            self.at = None;
            return Ok(());
        }
        write!(self.out, "{}", cell.symbol)?;
        let step = u16::try_from(cell.symbol.width().unwrap_or(1)).unwrap_or(1);
        self.at = Some((x.saturating_add(step), y));
        Ok(())
    }

    fn go(&mut self, (x, y): (u16, u16)) -> Result<()> {
        let (line, column) = (y.saturating_add(1), x.saturating_add(1));
        write!(self.out, "\x1b[{line};{column}H")?;
        Ok(())
    }
}

/// Columns a terminal that does not join characters would draw too many.
fn spill(cell: &Cell) -> usize {
    let whole = cell.whole.as_deref().unwrap_or_default();
    let all: usize = whole.chars().filter_map(UnicodeWidthChar::width).sum();
    all.min(16)
}

/// Nothing at all when the two are the same.
pub(crate) fn difference(new: &Canvas, old: Option<&Canvas>, depth: Depth) -> Result<Vec<u8>> {
    let moved = old.map(|o| o.cursor) != Some(new.cursor);
    let old = old.filter(|o| o.area == new.area && o.cells.len() == new.cells.len());
    let mut brush = Brush::default();
    let width = usize::from(new.area.w).max(1);
    for (y, row) in (0_u16..).zip(new.rows()) {
        let start = usize::from(y).saturating_mul(width);
        let mut again = 0_usize;
        for (x, cell) in (0_u16..).zip(row) {
            let index = start.saturating_add(usize::from(x));
            let before = old.and_then(|o| o.cells.get(index));
            let same = before == Some(cell) && again == 0;
            again = again.saturating_sub(1);
            if same || cell.half() {
                continue;
            }
            let gone = before.map_or(0, spill);
            brush.cell((x, y), cell, new.ground, depth)?;
            again = again.max(spill(cell)).max(gone);
        }
    }
    if brush.link.is_some() {
        write!(brush.out, "\x1b]8;;\x1b\\")?;
    }
    let drawn = !brush.out.is_empty();
    if drawn {
        write!(brush.out, "\x1b[0m")?;
    }
    if drawn || moved {
        // Input methods open their list where the cursor is.
        if let Some(place) = new.cursor {
            brush.go(place)?;
            write!(brush.out, "\x1b[?25h")?;
        } else if !drawn {
            write!(brush.out, "\x1b[?25l")?;
        }
    }
    if drawn {
        write!(brush.out, "\x1b[?2026l")?;
    }
    Ok(brush.out)
}
