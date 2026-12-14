//! Scale-one geometry for the second prompt in the split reference scene.
use super::{FACES, cell, face_style, unicode_faces, unicode_system};
use anyhow::{Context, Result};
use num_traits::ToPrimitive;
use rune::text::parley::{Affinity, BoundingBox, Layout};
use rune::text::{Ink, RichLayoutOptions, TextFlow, TextSystem, range_boxes, text_width};
use std::fmt::Write as _;
use std::path::Path;

const WIDTH: u16 = 780;
const MAX_LINES: usize = 32;

fn units(value: impl Into<f64>) -> Result<i32> {
    (value.into() * 64.)
        .round()
        .to_i32()
        .context("invalid dimension")
}

type Rect = [i32; 4];

fn rectangle(b: BoundingBox, scroll: i32) -> Result<Rect> {
    let y = units(b.y0)?.checked_sub(scroll).context("invalid top")?;
    Ok([units(b.x0)?, y, units(b.x1 - b.x0)?, units(b.y1 - b.y0)?])
}

fn clipped([x, y, w, h]: Rect, view: i32) -> Result<Rect> {
    let right = x
        .checked_add(w)
        .context("right")?
        .min(i32::from(WIDTH).checked_mul(64).context("width scale")?);
    let bottom = y.checked_add(h).context("bottom")?.min(view);
    let (left, top) = (x.max(0), y.max(0));
    if right <= left || bottom <= top {
        return Ok([0; 4]);
    }
    Ok([
        left,
        top,
        right.checked_sub(left).context("width")?,
        bottom.checked_sub(top).context("height")?,
    ])
}

fn put_rect(out: &mut String, [x, y, w, h]: Rect) -> Result<()> {
    write!(out, "\t{x}\t{y}\t{w}\t{h}")?;
    Ok(())
}

// Rune's scroll/edge.rs reveal with zero margin and a clamped viewport.
fn reveal(y: i32, h: i32, view: i32, scroll: i32) -> Result<i32> {
    let end = y.checked_add(h).context("bottom")?;
    if y <= 0 && end >= view {
        return Ok(scroll);
    }
    let shift = if y < 0 {
        y
    } else {
        end.saturating_sub(view).max(0)
    };
    scroll.checked_add(shift).context("invalid reveal")
}

fn selection_rect(
    boxes: &[(BoundingBox, usize)],
    i: usize,
    scroll: i32,
    view: i32,
) -> Result<Rect> {
    let mut selection = [0; 4];
    for (b, index) in boxes.iter().take(MAX_LINES) {
        if *index == i {
            anyhow::ensure!(selection == [0; 4], "disjoint selection");
            selection = clipped(rectangle(*b, scroll)?, view)?;
        }
    }
    Ok(selection)
}

// Empty inputs get a synthetic space for vertical metrics. It has no
// source bytes and contributes no editable text to the line.
fn line_widths(m: &rune::text::parley::LineMetrics, size: usize) -> Result<(i32, i32)> {
    if size == 0 {
        return Ok((0, 0));
    }
    Ok((
        units(m.advance)?,
        units(text_width(m.advance - m.hanging_advance))?,
    ))
}

fn relative(y: f32, scroll: i32) -> Result<i32> {
    units(y)?.checked_sub(scroll).context("relative ordinate")
}

fn response(
    layout: &Layout<Ink>,
    size: usize,
    anchor: usize,
    focus: usize,
    request: i32,
) -> Result<String> {
    let height = units(layout.height())?;
    let view = height.min(84 * 64);
    let scroll = request.clamp(0, height.checked_sub(view).context("range")?);
    let flow = TextFlow::Single(layout);
    let caret = rectangle(flow.caret(focus, Affinity::Downstream, 1.5), scroll)?;
    let [_, cy, _, ch] = caret;
    let target = reveal(cy, ch, view, scroll)?;
    let boxes = range_boxes(layout, anchor.min(focus), anchor.max(focus), false);
    anyhow::ensure!(boxes.len() <= MAX_LINES && layout.len() <= MAX_LINES);
    let mut visible = 0_u16;
    let mut active = None;
    let mut lines = String::new();
    lines.try_reserve(8192)?;
    for (i, line) in layout.lines().enumerate().take(MAX_LINES) {
        let m = line.metrics();
        let top = relative(m.block_min_coord, scroll)?;
        let bottom = relative(m.block_max_coord, scroll)?;
        if top == cy {
            active = Some(i);
        }
        if bottom <= 0 || top >= view {
            continue;
        }
        visible = visible.checked_add(1).context("visible")?;
        let r = line.text_range();
        let baseline = relative(m.baseline, scroll)?;
        let h = bottom.checked_sub(top).context("line height")?;
        let (advance, width) = line_widths(m, size)?;
        write!(
            lines,
            "{i}\t{}\t{}\t{top}\t{baseline}\t{h}\t{advance}\t{width}",
            r.start,
            r.end.min(size)
        )?;
        put_rect(&mut lines, selection_rect(&boxes, i, scroll, view)?)?;
        lines.push('\n');
    }
    let mut out = String::new();
    out.try_reserve(8448)?;
    write!(
        out,
        "{visible}\t{}\t{height}\t{view}\t{scroll}\t{target}\t{}",
        layout.len(),
        active.context("missing caret line")?
    )?;
    put_rect(&mut out, caret)?;
    put_rect(&mut out, clipped(caret, view)?)?;
    out.push('\n');
    out.push_str(&lines);
    Ok(out)
}

fn freeze(system: &mut TextSystem, out: &mut String, text: &str, bytes: &[usize]) -> Result<()> {
    let style = face_style(*FACES.get(1).context("prompt face")?).lh(22.);
    let layout = system.layout_rich_with(
        text,
        &[],
        style,
        1.,
        Some(f32::from(WIDTH)),
        RichLayoutOptions::new().wrap_anywhere(),
    );
    anyhow::ensure!(layout.len() <= MAX_LINES && bytes.len() <= 16 && text.len() <= 4096);
    let mut cases = Vec::new();
    cases.try_reserve(128)?;
    for &at in bytes.iter().take(16) {
        cases.push((at, at, 0));
        cases.push((0, at, 0));
        cases.push((at, 0, 0));
    }
    for line in layout.lines().take(MAX_LINES) {
        if text.is_empty() {
            break;
        } // Parley uses a synthetic space for empty input.
        let r = line.text_range();
        cases.push((r.start, r.end, 0));
        cases.push((r.end, r.start, 0));
    }
    for scroll in [0, 1, 703, 1408, 2831, 65536] {
        cases.push((0, text.len(), scroll));
        cases.push((text.len(), 0, scroll));
    }
    cases.sort_unstable();
    cases.dedup();
    for (anchor, focus, scroll) in cases.into_iter().take(128) {
        anyhow::ensure!(
            text.is_char_boundary(anchor) && text.is_char_boundary(focus),
            "invalid {anchor} or {focus} for {text:?}"
        );
        let reply = response(&layout, text.len(), anchor, focus, scroll)?;
        writeln!(
            out,
            "  {} {anchor} {focus} {scroll} {}",
            cell(Some(text))?,
            cell(Some(&reply))?
        )?;
    }
    Ok(())
}

#[test]
#[ignore = "writes isolated caret and range geometry; set P3_KERN_REFERENCE"]
fn kern_caret_geometry() -> Result<()> {
    let dir = std::env::var_os("P3_KERN_REFERENCE").context("Set P3_KERN_REFERENCE")?;
    let mut system = unicode_system(&unicode_faces()?);
    let mut out = String::from("table carets {\n  text anchor focus scroll reply\n");
    out.try_reserve(1024 * 1024)?;
    for (text, stops) in [
        (String::new(), &[0][..]),
        (
            "AV office affine".to_owned(),
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 13, 14],
        ),
        ("éZ\na\u{301}b".to_owned(), &[0, 2, 3, 4, 7, 8]),
        ("x\u{30b}a\u{323}\u{301} é".to_owned(), &[0, 3, 8, 9, 11]),
        ("中漢、Ωμέγα Привет".to_owned(), &[0, 3, 6, 9, 11, 13, 15]),
        (
            "a\r\nb\rc\u{2028}d\u{2029}\n".to_owned(),
            &[0, 1, 3, 4, 5, 6, 9, 10, 13, 14],
        ),
        (
            "one   two  \n  tail ".to_owned(),
            &[0, 3, 6, 9, 11, 12, 14, 18],
        ),
        (
            "first\n\nthird\nfourth\nfifth\nsixth\nlast".to_owned(),
            &[0, 2, 5, 6, 7, 10, 18, 24, 28, 34],
        ),
        ("abcdefgh".repeat(58), &[1, 238, 457]),
        ("middle words and a space ".repeat(21), &[8, 243, 465]),
        ("漢字、".repeat(144), &[3, 513, 1230]),
    ] {
        freeze(&mut system, &mut out, &text, stops)?;
    }
    out.push_str("}\n");
    std::fs::write(Path::new(&dir).join("carets.kn"), out)?;
    Ok(())
}
