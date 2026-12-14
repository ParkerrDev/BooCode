use anyhow::{Context, Result, ensure};
use crossterm::event::KeyCode;
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};
use unicode_width::UnicodeWidthChar;

const MAX_PANES: usize = 4;

struct Rect {
    x: u16,
    y: u16,
    w: u16,
    h: u16,
}

struct Layout {
    columns: u16,
    rows: u16,
}

struct Grid {
    saved: Layout,
}

impl Grid {
    // @resize@
}

struct Desk {
    grid: Grid,
    active: usize,
    panes: Vec<()>,
    zoom: bool,
}

mod grid {
    use super::*;
    // @geometry@
}
// @clip@

fn geometry(out: &mut impl Write) -> Result<()> {
    for count in 1..=4_usize {
        let mut desk = Desk {
            grid: Grid {
                saved: Layout {
                    columns: 50,
                    rows: 50,
                },
            },
            active: count.saturating_sub(1),
            panes: vec![(); count],
            zoom: false,
        };
        for (w, h) in [(8, 4), (40, 13), (99, 18), (100, 6), (101, 24), (157, 31)] {
            for (dx, dy, zoom) in [(0, 0, false), (8, -9, false), (-3, 1, false), (0, 0, true)] {
                desk.grid.resize(KeyCode::Char('0'));
                for _ in 0..i32::abs(dx) {
                    desk.grid.resize(if dx < 0 {
                        KeyCode::Left
                    } else {
                        KeyCode::Right
                    });
                }
                for _ in 0..i32::abs(dy) {
                    desk.grid
                        .resize(if dy < 0 { KeyCode::Up } else { KeyCode::Down });
                }
                desk.zoom = zoom;
                write!(out, "{count} {w} {h} {dx} {dy} {}", u8::from(zoom))?;
                for (i, Rect { x, y, w, h }) in desk.geometry((w, h))? {
                    write!(out, " {i} {x} {y} {w} {h}")?;
                }
                writeln!(out)?;
            }
        }
    }
    Ok(())
}

mod sample {
    use anyhow::{Context, Result};
    use omarchycode::Store;
    use rusqlite::{Connection, functions::FunctionFlags, params};
    use std::path::Path;

    // @store@

    pub fn load(home: &Path) -> Result<Store> {
        let store = Store::at(home)?;
        let mut db = connect(home)?;
        let tx = db.transaction()?;
        projects(&tx)?;
        threads(&tx)?;
        messages(&tx)?;
        thread_details(&tx)?;
        message_details(&tx)?;
        tx.commit()?;
        Ok(store)
    }
}

mod transcript {
    // @transcript@

    pub fn capture(path: &std::path::Path, out: &mut impl std::io::Write) -> Result<()> {
        let store = super::sample::load(&path.join("scratch"))?;
        let mut history = Transcript::load(&store, 2, Location::default())?;
        for (w, h, op) in [
            (40, 12, "tail"),
            (40, 12, "up"),
            (19, 11, "resize"),
            (20, 7, "up"),
            (36, 11, "down"),
            (40, 12, "home"),
            (8, 13, "resize"),
            (8, 13, "down"),
            (101, 21, "end"),
            (99, 12, "up"),
            (22, 10, "resize"),
        ] {
            history.lines("", w, h)?;
            match op {
                "up" | "down" => history.scroll(&store, 2, op == "up")?,
                "home" => history.home(),
                "end" => history.latest(&store, 2)?,
                _ => (),
            }
            writeln!(out, "@ {w} {h} {op}")?;
            for line in history.lines("", w, h)? {
                writeln!(out, "|{line}|")?;
            }
        }
        Ok(())
    }
}

fn widths(out: &mut impl Write) -> Result<()> {
    let mut runs = 0_u32;
    let mut last = None;
    for c in (0..=0x10ffff).filter_map(char::from_u32) {
        let size = c.width().unwrap_or_default();
        if last != Some(size) {
            if runs.is_multiple_of(256) {
                if runs > 0 {
                    writeln!(out, "}}")?;
                }
                writeln!(out, "table width{} {{\n  first size", runs / 256)?;
            }
            runs = runs.saturating_add(1);
            writeln!(out, "  {} {size}", u32::from(c))?;
            last = Some(size);
        }
    }
    ensure!((1025..=1280).contains(&runs), "review width tables");
    writeln!(out, "}}")?;
    Ok(())
}

fn main() -> Result<()> {
    let directory = std::env::args().nth(1).context("missing fixture path")?;
    let root = Path::new(&directory);
    let mut width = BufWriter::new(File::create(root.join("width.kn"))?);
    widths(&mut width)?;
    width.flush()?;
    geometry(&mut File::create(root.join("geometry.out"))?)?;
    transcript::capture(
        root.parent().context("fixture root")?,
        &mut File::create(root.join("history.out"))?,
    )
}
