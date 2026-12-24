//! Pictures of a canvas without a window, for looking at a part while it is
//! made: `BOO_SHOTS=some/folder cargo test -p omarchycode-terminal`.
use crate::draw::{Area, Canvas, Cell};
use std::{
    fmt::Write as _,
    io::Write as _,
    path::PathBuf,
    process::{Command, Stdio},
};

const WIDE: f32 = 9.0;
const HIGH: f32 = 20.0;

/// Writes `name.png` into the folder that `BOO_SHOTS` names. Without that, or
/// without rsvg-convert, it does nothing.
pub fn save(canvas: &Canvas, name: &str) {
    let Some(folder) = std::env::var_os("BOO_SHOTS").map(PathBuf::from) else {
        return;
    };
    let _ = std::fs::create_dir_all(&folder);
    let child = Command::new("rsvg-convert")
        .arg("-o")
        .arg(folder.join(format!("{name}.png")))
        .stdin(Stdio::piped())
        .spawn();
    if let Ok(mut child) = child {
        if let Some(mut pipe) = child.stdin.take() {
            let _ = pipe.write_all(svg(canvas).as_bytes());
        }
        let _ = child.wait();
    }
}

fn place(x: u16, y: u16) -> (f32, f32) {
    (f32::from(x) * WIDE, f32::from(y) * HIGH)
}

/// The canvas as a picture made of rectangles and text.
pub fn svg(canvas: &Canvas) -> String {
    let (w, h) = place(canvas.area.w, canvas.area.h);
    let mut out = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{w}' height='{h}' font-family='JetBrainsMono Nerd Font, Noto Sans Mono, Noto Sans Mono CJK JP, Noto Color Emoji, monospace' font-size='15'>\n"
    );
    let mut words = String::new();
    for (y, row) in (0_u16..).zip(canvas.rows()) {
        for (x, cell) in (0_u16..).zip(row) {
            let (left, top) = place(x, y);
            let (wide, tall) = (WIDE + 0.5, HIGH + 0.5);
            let _ = writeln!(
                out,
                "<rect x='{left}' y='{top}' width='{wide}' height='{tall}' fill='#{:06x}'/>",
                cell.ground
            );
            draw(&mut words, cell, (left, top));
        }
    }
    out.push_str(&words);
    if let Some((x, y)) = canvas.cursor {
        let (left, top) = place(x, y);
        let _ = writeln!(
            out,
            "<rect x='{left}' y='{top}' width='2' height='{HIGH}' fill='#ffffff' stroke='#888888' stroke-width='0.5'/>"
        );
    }
    out.push_str("</svg>\n");
    out
}

fn draw(out: &mut String, cell: &Cell, (left, top): (f32, f32)) {
    let mut text = String::new();
    cell.words(&mut text);
    let color = format!("#{:06x}", cell.ink.color);
    if cell.ink.under {
        let low = top + 17.5;
        let _ = writeln!(
            out,
            "<rect x='{left}' y='{low}' width='{WIDE}' height='1' fill='{color}'/>"
        );
    }
    if text.trim().is_empty() {
        return;
    }
    if let Some(shape) = block(cell.symbol, (left, top)) {
        let _ = writeln!(out, "<path d='{shape}' fill='{color}'/>");
        return;
    }
    if let Some((line, wide)) = line(cell.symbol, (left, top)) {
        let _ = writeln!(
            out,
            "<path d='{line}' fill='none' stroke='{color}' stroke-width='{wide}'/>"
        );
        return;
    }
    let low = top + 15.0;
    let bold = if cell.ink.bold { 700 } else { 400 };
    let lean = if cell.ink.italic { "italic" } else { "normal" };
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    let _ = writeln!(
        out,
        "<text x='{left}' y='{low}' fill='{color}' font-weight='{bold}' font-style='{lean}'>{text}</text>"
    );
}

/// Block characters fill their cell exactly, as terminals draw them.
fn block(symbol: char, (x, y): (f32, f32)) -> Option<String> {
    let part = |n: u32, of: f32| f32::from(u16::try_from(n).unwrap_or_default()) / 8.0 * of;
    let code = u32::from(symbol);
    let (left, top, wide, high) = match code {
        0x2580 => (0.0, 0.0, WIDE, HIGH / 2.0),
        0x2581..=0x2588 => {
            let high = part(code.saturating_sub(0x2580), HIGH);
            (0.0, HIGH - high, WIDE, high)
        }
        0x2589..=0x258f => (0.0, 0.0, part(0x2590_u32.saturating_sub(code), WIDE), HIGH),
        0x2590 => (WIDE / 2.0, 0.0, WIDE / 2.0, HIGH),
        0x2594 => (0.0, 0.0, WIDE, HIGH / 8.0),
        0x2595 => (WIDE * 7.0 / 8.0, 0.0, WIDE / 8.0, HIGH),
        _ => return None,
    };
    let (x, y) = (x + left, y + top);
    Some(format!("M{x} {y}h{wide}v{high}h-{wide}z"))
}

fn line(symbol: char, (x, y): (f32, f32)) -> Option<(String, f32)> {
    let (cx, cy) = (x + WIDE / 2.0, y + HIGH / 2.0);
    let (right, bottom) = (x + WIDE, y + HIGH);
    let r = WIDE / 2.0;
    let shape = match symbol {
        '─' => format!("M{x} {cy}H{right}"),
        '│' => format!("M{cx} {y}V{bottom}"),
        '╭' => format!("M{cx} {bottom}V{}Q{cx} {cy} {right} {cy}", cy + r),
        '╮' => format!("M{x} {cy}Q{cx} {cy} {cx} {}V{bottom}", cy + r),
        '╰' => format!("M{cx} {y}V{}Q{cx} {cy} {right} {cy}", cy - r),
        '╯' => format!("M{x} {cy}Q{cx} {cy} {cx} {}V{y}", cy - r),
        '├' => format!("M{cx} {y}V{bottom}M{cx} {cy}H{right}"),
        '┤' => format!("M{cx} {y}V{bottom}M{x} {cy}H{cx}"),
        '┬' => format!("M{x} {cy}H{right}M{cx} {cy}V{bottom}"),
        '┴' => format!("M{x} {cy}H{right}M{cx} {cy}V{y}"),
        '┼' => format!("M{x} {cy}H{right}M{cx} {y}V{bottom}"),
        '└' => format!("M{cx} {y}V{cy}H{right}"),
        '┌' => format!("M{cx} {bottom}V{cy}H{right}"),
        '┐' => format!("M{x} {cy}H{cx}V{bottom}"),
        '┘' => format!("M{x} {cy}H{cx}V{y}"),
        '━' => return Some((format!("M{x} {cy}H{right}"), 2.6)),
        _ => return None,
    };
    Some((shape, 1.3))
}

/// A look for pictures: dark, black or light.
pub fn look(theme: &str) -> crate::draw::Look {
    crate::draw::Look::new(omarchycode::palette(theme))
}

/// An empty canvas in that look.
pub fn blank(w: u16, h: u16, look: &crate::draw::Look) -> (Canvas, Area) {
    (
        Canvas::new(w, h, look.text, look.ground),
        Area::new(0, 0, w, h),
    )
}
