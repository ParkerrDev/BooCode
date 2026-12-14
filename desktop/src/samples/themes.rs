//! Both themes on the same workflows: chat with a failed thread, Appearance
//! settings, the model picker, a keyboard focus ring and the smallest
//! window, plus pure black at 2x. The focus ring and the failure color are
//! checked in the pixels, not only drawn.
use super::{conversation, fixture, sample_models};
use crate::{
    Panel, Studio,
    check::{click, open_scaled},
};
use anyhow::{Context, Result, ensure};
use num_traits::ToPrimitive;
use rune::{
    Color, Key, KeyEvent, Mods, Runtime,
    render::{Gpu, Offscreen, Renderer, write_png},
};
use std::path::Path;

/// Width of the 1420 by 900 captures the pixel checks read.
const WIDTH: usize = 1420;

pub fn render(gpu: &Gpu, renderer: &mut Renderer, dir: &Path) -> Result<()> {
    let mut capture = |rt: &mut Runtime<Studio>, name: &str, width: u32, height: u32| {
        let target = Offscreen::new(&gpu.device, width, height);
        renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, rt);
        let pixels = target.read(&gpu.device);
        write_png(&dir.join(format!("{name}.png")), width, height, &pixels)?;
        Ok(pixels)
    };
    for theme in ["black", "system"] {
        workflows(theme, &mut capture)?;
    }
    let root = tempfile::tempdir()?;
    fixture(&root, "black")?;
    drop(conversation(&root, (1420., 900.))?);
    let mut sharp = open_scaled(&root, (1420., 900.), 2.)?;
    sharp.frame(0.05);
    capture(&mut sharp, "chat-black-2x", 2840, 1800)?;
    Ok(())
}

fn workflows(
    theme: &str,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<Vec<u8>>,
) -> Result<()> {
    let root = tempfile::tempdir()?;
    fixture(&root, theme)?;
    let mut rt = conversation(&root, (1420., 900.))?;
    rt.update(|s, tx| {
        if let Some(thread) = s.data.overview.threads.get_mut(2) {
            thread.status = "failed".into();
        }
        tx.settle();
    });
    rt.frame(0.);
    let pixels = capture(&mut rt, &format!("failed-{theme}"), 1420, 900)?;
    let error = rt.state.data.colors.error;
    ensure!(
        count(&pixels, error, 3) > 20,
        "{theme}: the failed thread shows no error color"
    );
    focus_ring(&mut rt, theme, capture)?;
    click(&mut rt, "settings")?;
    click(&mut rt, "category-appearance")?;
    capture(&mut rt, &format!("appearance-{theme}"), 1420, 900)?;
    click(&mut rt, "close-panel")?;
    rt.update(|s, tx| {
        sample_models(s);
        s.show(Panel::Picker, tx);
        tx.settle();
    });
    rt.frame(0.);
    capture(&mut rt, &format!("picker-{theme}"), 1420, 900)?;
    drop(rt);
    let mut small = conversation(&root, (540., 420.))?;
    capture(&mut small, &format!("compact-{theme}"), 540, 420)?;
    click(&mut small, "settings-bar")?;
    click(&mut small, "category-appearance")?;
    capture(&mut small, &format!("compact-appearance-{theme}"), 540, 420)?;
    Ok(())
}

/// Tab to the composer's Attach button and check that a ring in the theme's
/// focus color surrounds it on all four sides.
fn focus_ring(
    rt: &mut Runtime<Studio>,
    theme: &str,
    capture: &mut impl FnMut(&mut Runtime<Studio>, &str, u32, u32) -> Result<Vec<u8>>,
) -> Result<()> {
    click(rt, "pane-1/prompt")?;
    let mut rect = None;
    for _ in 0..60 {
        rt.key(KeyEvent {
            key: Key::Tab,
            mods: Mods::NONE,
        });
        rt.frame(0.);
        rect = rt
            .elements()
            .into_iter()
            .find(|e| e.focused && e.key.as_deref() == Some("pane-1/attach"))
            .map(|e| e.rect);
        if rect.is_some() {
            break;
        }
    }
    let rect = rect.context("Tab never reached Attach")?;
    rt.settle_all();
    rt.frame(0.);
    let pixels = capture(rt, &format!("focus-{theme}"), 1420, 900)?;
    let focus = rt.state.data.colors.focus;
    for (side, hits, total) in ring_sides(&pixels, rect, focus)? {
        ensure!(
            total > 0 && hits.saturating_mul(10) >= total.saturating_mul(8),
            "{theme}: the focus ring covers {hits} of {total} pixels on the {side}"
        );
    }
    Ok(())
}

/// 8-bit sRGB of a color.
fn bytes(color: Color) -> [u8; 3] {
    let hex = color.hex();
    let channel = |at: usize| {
        hex.get(at..at.saturating_add(2))
            .and_then(|h| u8::from_str_radix(h, 16).ok())
            .unwrap_or_default()
    };
    [channel(1), channel(3), channel(5)]
}

fn near(pixel: &[u8], color: [u8; 3], tolerance: u8) -> bool {
    pixel
        .iter()
        .zip(color)
        .all(|(a, b)| a.abs_diff(b) <= tolerance)
}

fn count(pixels: &[u8], color: Color, tolerance: u8) -> usize {
    let color = bytes(color);
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| near(p.as_slice(), color, tolerance))
        .count()
}

fn pixel(pixels: &[u8], x: i64, y: i64) -> Option<&[u8]> {
    let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
    if x >= WIDTH {
        return None;
    }
    let at = y.checked_mul(WIDTH)?.checked_add(x)?.checked_mul(4)?;
    pixels.get(at..at.checked_add(4)?)
}

/// For each side of `rect`, how many pixels along its middle 60% carry
/// `color` 2 to 4 pixels outside the edge, where a 2-wide ring at offset 2
/// lands, out of how many were looked at.
fn ring_sides(
    pixels: &[u8],
    rect: [f32; 4],
    color: Color,
) -> Result<[(&'static str, usize, usize); 4]> {
    let [x, y, w, h] = rect.map(|v| v.round().to_i64());
    let (x, y, w, h) = (
        x.context("x")?,
        y.context("y")?,
        w.context("width")?,
        h.context("height")?,
    );
    let color = bytes(color);
    let hit = |px: i64, py: i64| pixel(pixels, px, py).is_some_and(|p| near(p, color, 12));
    let span = |start: i64, length: i64| {
        let from = start.saturating_add(length.checked_div(5).unwrap_or(0));
        let to = start.saturating_add(length.saturating_mul(4).checked_div(5).unwrap_or(0));
        from..to
    };
    let side = |horizontal: bool, edge: i64, out: i64| {
        let range = if horizontal { span(x, w) } else { span(y, h) };
        let total = usize::try_from(range.end.saturating_sub(range.start)).unwrap_or(0);
        let hits = range
            .filter(|along| {
                (2..=4).any(|d| {
                    let across = edge.saturating_add(out.saturating_mul(d));
                    if horizontal {
                        hit(*along, across)
                    } else {
                        hit(across, *along)
                    }
                })
            })
            .count();
        (hits, total)
    };
    let (top, across) = side(true, y, -1);
    let (bottom, _) = side(true, y.saturating_add(h).saturating_sub(1), 1);
    let (left, down) = side(false, x, -1);
    let (right, _) = side(false, x.saturating_add(w).saturating_sub(1), 1);
    Ok([
        ("top", top, across),
        ("bottom", bottom, across),
        ("left", left, down),
        ("right", right, down),
    ])
}
