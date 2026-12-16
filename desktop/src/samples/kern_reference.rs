//! Reference outputs for the Kern port of the desktop window (`kern/desktop`).
//!
//! `P3_KERN_REFERENCE=DIR cargo test -p omarchycode-desktop kern_reference -- --ignored`
//! writes, for each sample scene, the state the scene was built from and the
//! boxes Rune laid out for it, both as Kern table declarations, plus the
//! paint instances and a GPU frame. Nothing here changes how the desktop runs.

use super::{conversation, fixture};
use crate::Studio;
use anyhow::{Context, Result};
use num_traits::ToPrimitive;
use rune::Runtime;
use std::fmt::Write as _;
use std::path::Path;

/// One cell of a Kern table: text in JSON string syntax, `~` for none.
fn cell(text: Option<&str>) -> Result<String> {
    Ok(match text {
        Some(t) => serde_json::to_string(t)?,
        None => "~".into(),
    })
}

/// Points to thousandths, the unit of every coordinate in the tables.
fn milli(v: f32) -> i64 {
    (f64::from(v) * 1000.).round().to_i64().unwrap_or(i64::MIN)
}

fn boxes(rt: &Runtime<Studio>) -> Result<String> {
    let mut out = String::from("table boxes {\n  n path key role x y w h opacity text\n");
    for (n, e) in rt.elements().iter().enumerate() {
        let [x, y, w, h] = e.rect;
        writeln!(
            out,
            "  {n} {} {} {} {} {} {} {} {} {}",
            cell(Some(&e.path))?,
            cell(e.key.as_deref())?,
            cell(Some(e.role))?,
            milli(x),
            milli(y),
            milli(w),
            milli(h),
            milli(e.opacity),
            cell(e.text.as_deref())?,
        )?;
    }
    out.push_str("}\n");
    Ok(out)
}

/// The element (its number in `boxes`, -1 for none) that takes pointer input
/// at each point of a grid 8 points apart, offset 4: runs along each grid row
/// of `count` points from `x`.
fn hits(rt: &Runtime<Studio>, size: (u32, u32)) -> Result<String> {
    let elements = rt.elements();
    let index: std::collections::HashMap<&str, usize> =
        elements.iter().enumerate().map(|(n, e)| (e.path.as_str(), n)).collect();
    let pick = rune::Pick::new().interactive(true);
    let mut out = String::from("\ntable hits {\n  y x count n\n");
    for y in (4..size.1).step_by(8) {
        let mut run: Option<(u32, u32, i64)> = None;
        for x in (4..size.0).step_by(8) {
            let at = rt.element_at_with(f32::from(u16::try_from(x)?), f32::from(u16::try_from(y)?), pick);
            let n = at.and_then(|p| index.get(p.path()).copied()).map_or(Ok(-1), i64::try_from)?;
            run = match run {
                Some((start, count, m)) if m == n => Some((start, count.saturating_add(1), m)),
                Some((start, count, m)) => {
                    writeln!(out, "  {y} {start} {count} {m}")?;
                    Some((x, 1, n))
                }
                None => Some((x, 1, n)),
            };
        }
        if let Some((start, count, m)) = run {
            writeln!(out, "  {y} {start} {count} {m}")?;
        }
    }
    out.push_str("}\n");
    Ok(out)
}

/// How each text element was set and how big Rune laid it out, for checking
/// the Kern text model; not compared by the check.
fn texts(rt: &Runtime<Studio>) -> Result<String> {
    let mut out =
        String::from("\ntable texts {\n  n family size weight line tracking tw th truncate wrap\n");
    for (n, e) in rt.elements().iter().enumerate() {
        let (Some(st), Some([tw, th])) = (e.text_style.as_ref(), e.text_size) else {
            continue;
        };
        writeln!(
            out,
            "  {n} {} {} {} {} {} {} {} {} {}",
            cell(st.family.as_deref())?,
            milli(st.size),
            milli(st.weight),
            milli(st.line_height),
            milli(st.tracking),
            milli(tw),
            milli(th),
            i64::from(e.truncate),
            i64::from(e.wrap),
        )?;
    }
    out.push_str("}\n");
    Ok(out)
}

/// The color each text and icon draws in: linear sRGB with straight alpha,
/// in millionths.
fn inks(rt: &Runtime<Studio>) -> Result<String> {
    let mut out = String::from("\ntable inks {\n  n r g b a\n");
    for (n, e) in rt.elements().iter().enumerate() {
        let Some(c) = e.text_color else {
            continue;
        };
        writeln!(out, "  {n} {} {} {} {}", micro(c.r), micro(c.g), micro(c.b), micro(c.a))?;
    }
    out.push_str("}\n");
    Ok(out)
}

fn projects_and_threads(s: &Studio, out: &mut String) -> Result<()> {
    out.push_str("table projects {\n  id name folded\n");
    for p in &s.data.overview.projects {
        let folded = i64::from(s.collapsed.contains(&p.id));
        writeln!(out, "  {} {} {folded}", p.id, cell(Some(&p.name))?)?;
    }
    out.push_str("}\n\ntable threads {\n  id project title provider model status\n");
    for t in &s.data.overview.threads {
        writeln!(
            out,
            "  {} {} {} {} {} {}",
            t.id,
            t.project,
            cell(Some(&t.title))?,
            cell(Some(&t.provider))?,
            cell(t.model.as_deref())?,
            cell(Some(&t.status))?,
        )?;
    }
    out.push_str("}\n\ntable providers {\n  name peak\n");
    for p in &s.data.overview.providers {
        let peak = p.peak.and_then(|v| (v * 10.).round().to_i64());
        let peak = peak.map_or("~".into(), |v| v.to_string());
        writeln!(out, "  {} {peak}", cell(Some(&p.name))?)?;
    }
    out.push_str("}\n");
    Ok(())
}

fn messages(s: &Studio, out: &mut String) -> Result<()> {
    out.push_str("\ntable messages {\n  thread id role body\n");
    for (thread, history) in &s.data.histories {
        for m in &history.messages {
            writeln!(
                out,
                "  {thread} {} {} {}",
                m.id,
                cell(Some(&m.role))?,
                cell(Some(&m.body))?
            )?;
        }
    }
    out.push_str("}\n");
    Ok(())
}

fn panes(s: &Studio, out: &mut String) -> Result<()> {
    out.push_str("\ntable panes {\n  number project thread provider focused\n");
    for p in s.panes() {
        writeln!(
            out,
            "  {} {} {} {} {}",
            p.number,
            p.target.project,
            p.target.thread.map_or("~".into(), |t| t.to_string()),
            cell(Some(&p.provider))?,
            i64::from(p.draft.focused),
        )?;
    }
    out.push_str("}\n");
    Ok(())
}

/// The theme's palette, which the Kern window works out from the theme's
/// name, so it belongs with the boxes rather than with the state.
fn palette(theme: &str) -> Result<String> {
    let p = omarchycode::palette(theme);
    let mut out =
        String::from("\ntable palette {\n  background rail surface text muted line accent error\n");
    writeln!(
        out,
        "  {} {} {} {} {} {} {} {}\n}}",
        p.background, p.rail, p.surface, p.text, p.muted, p.line, p.accent, p.error
    )?;
    Ok(out)
}

fn state(rt: &Runtime<Studio>, size: (f32, f32), theme: &str) -> Result<String> {
    let s = &rt.state;
    let mut out = String::from(
        "table window {\n  width height rail inspector sidebar details recent compact theme pane draft\n",
    );
    writeln!(
        out,
        "  {} {} {} {} {} {} {} {} {} {} {}\n}}\n",
        milli(size.0),
        milli(size.1),
        milli(s.splits.rail()),
        milli(s.splits.inspector()),
        i64::from(s.sidebar),
        i64::from(s.display.inspector),
        i64::from(s.display.recent),
        i64::from(s.display.compact),
        cell(Some(theme))?,
        s.active.number,
        cell(Some(&s.active.draft.text))?,
    )?;
    projects_and_threads(s, &mut out)?;
    panes(s, &mut out)?;
    messages(s, &mut out)?;
    Ok(out)
}

fn micro(v: f32) -> i64 {
    (f64::from(v) * 1e6).round().to_i64().unwrap_or(i64::MIN)
}

/// Rune's rect instances (kind 0) in paint order, each field in millionths:
/// what the Kern window's own paint records must match.
fn rects(rt: &Runtime<Studio>) -> Result<String> {
    let mut out = String::from(
        "# Rune's rect instances in paint order, every field in millionths.\n\
         table rects {\n  x y w h r0 r1 r2 r3 fill_r fill_g fill_b fill_a stroke_r stroke_g \
         stroke_b stroke_a stroke kind soft opacity u0 u1 u2 u3 clip_x0 clip_y0 clip_x1 clip_y1\n",
    );
    for i in rt.instances().iter().filter(|i| i.params[1].abs() < 0.5) {
        let fields = [i.rect, i.radii, i.fill, i.border, i.params, i.uv, i.clip];
        let row: Vec<String> = fields.iter().flatten().map(|v| micro(*v).to_string()).collect();
        writeln!(out, "  {}", row.join(" "))?;
    }
    out.push_str("}\n");
    Ok(out)
}

fn instances(rt: &Runtime<Studio>) -> Vec<u8> {
    let mut out = Vec::with_capacity(rt.instances().len().saturating_mul(128));
    for i in rt.instances() {
        for v in [i.rect, i.radii, i.fill, i.border, i.params, i.uv, i.clip] {
            for f in v {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
        for w in i.fade {
            out.extend_from_slice(&w.to_le_bytes());
        }
    }
    out
}

/// Rune's GPU frame as a PNG: blended in encoded sRGB as the desktop's 8-bit
/// targets are, or in linear light.
fn frame(rt: &mut Runtime<Studio>, path: &Path, size: (u32, u32), srgb: bool) -> Result<()> {
    use rune::render::{
        Gpu, OFFSCREEN_FORMAT, OFFSCREEN_FORMAT_LINEAR, Offscreen, Renderer, write_png,
    };
    let format = if srgb { OFFSCREEN_FORMAT } else { OFFSCREEN_FORMAT_LINEAR };
    let gpu = Gpu::try_new(Gpu::instance(), None).map_err(anyhow::Error::msg)?;
    let mut renderer = Renderer::new(&gpu.device, format);
    renderer.set_srgb_blend(srgb);
    let target = Offscreen::with_format(&gpu.device, size.0, size.1, format);
    renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, rt);
    write_png(path, size.0, size.1, &target.read(&gpu.device))?;
    Ok(())
}

/// A little-endian header of width and height, then the pixels.
fn sized(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len().saturating_add(8));
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(pixels);
    out
}

/// The rows of the first image page that the frame's image instances read.
fn image_rows(rt: &Runtime<Studio>) -> u32 {
    let mut rows = 1_u32;
    // The kind is a whole number stored as a float: 7 is an image.
    for i in rt.instances().iter().filter(|i| (i.params[1] - 7.).abs() < 0.5) {
        let end = (i.uv[1] + i.uv[3]).ceil().to_u32().unwrap_or(u32::MAX);
        rows = rows.max(end);
    }
    rows
}

/// Rune's glyph atlas (alpha) and image atlas (RGBA) after the frame, the
/// used rows of each first page, for replaying the frame through Kern's
/// CPU renderer. Returns the clear color too.
fn atlases(rt: &mut Runtime<Studio>, dir: &Path, name: &str) -> Result<()> {
    let rows = image_rows(rt);
    let clear = rt.clear_color();
    let buffers = rt.paint_buffers_mut();
    let glyph_rows = buffers.atlas.page_rows(0).max(1);
    let glyphs = buffers.atlas.page_data(0).context("no glyph atlas page")?;
    let width = 2048_u32;
    let used = usize::try_from(glyph_rows.saturating_mul(width))?;
    let glyphs = glyphs.get(..used).context("the glyph atlas has no CPU copy")?;
    std::fs::write(dir.join(format!("{name}.glyphs")), sized(width, glyph_rows, glyphs))?;
    let page = buffers.images.pages.first().context("no image page")?;
    let rows = rows.min(page.height);
    let used = usize::try_from(rows.saturating_mul(page.width).saturating_mul(4))?;
    let images = page.data().get(..used).context("the image atlas has no CPU copy")?;
    std::fs::write(dir.join(format!("{name}.images")), sized(page.width, rows, images))?;
    let words: Vec<String> = clear.iter().map(|c| c.to_bits().to_string()).collect();
    std::fs::write(dir.join(format!("{name}.clear")), words.join(" "))?;
    Ok(())
}

fn scene(dir: &Path, name: &str, theme: &str, size: (u32, u32)) -> Result<()> {
    let root = tempfile::tempdir()?;
    let (_store, _ids) = fixture(&root, theme)?;
    let points = (
        f32::from(u16::try_from(size.0)?),
        f32::from(u16::try_from(size.1)?),
    );
    let mut rt = conversation(&root, points)?;
    rt.settle_all();
    rt.frame(0.);
    let head = format!(
        "# The {name} sample, theme {theme}, frozen from the Rust desktop by\n\
         # desktop/src/samples/kern_reference.rs. Coordinates are thousandths of a point.\n\n"
    );
    std::fs::write(
        dir.join(format!("{name}.kn")),
        head.clone() + &state(&rt, points, theme)?,
    )?;
    std::fs::write(
        dir.join(format!("{name}.rects.kn")),
        head.clone() + &rects(&rt)?,
    )?;
    std::fs::write(
        dir.join(format!("{name}.boxes.kn")),
        head + &boxes(&rt)? + &texts(&rt)? + &inks(&rt)? + &hits(&rt, size)? + &palette(theme)?,
    )?;
    std::fs::write(dir.join(format!("{name}.instances")), instances(&rt))?;
    atlases(&mut rt, dir, name)?;
    frame(&mut rt, &dir.join(format!("{name}.png")), size, true)?;
    linear(dir, name, theme, size)
}

/// A press at the middle of the element keyed `key` in a sample: the state
/// before it with the point in a `press` table, and what Rune laid out and
/// painted after it. The pointer leaves before the frame, so nothing hovers.
fn pressed(dir: &Path, name: &str, theme: &str, size: (u32, u32), key: &str) -> Result<()> {
    let root = tempfile::tempdir()?;
    let (_store, _ids) = fixture(&root, theme)?;
    let points = (
        f32::from(u16::try_from(size.0)?),
        f32::from(u16::try_from(size.1)?),
    );
    let mut rt = conversation(&root, points)?;
    rt.settle_all();
    rt.frame(0.);
    let [x, y, w, h] = rt
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key))
        .context("no element has the key to press")?
        .rect;
    let (px, py) = (x + w / 2., y + h / 2.);
    let head = format!(
        "# The {name} sample, theme {theme}, frozen from the Rust desktop by\n\
         # desktop/src/samples/kern_reference.rs. Coordinates are thousandths of a point.\n\
         # The state before a press at the middle of {key}; the boxes after it.\n\n"
    );
    let state_before = state(&rt, points, theme)?;
    // A frame after each event, as a window would draw, then time for every
    // transition to finish.
    rt.pointer_move(px, py);
    rt.frame(0.1);
    rt.pointer_down(px, py);
    rt.frame(0.2);
    rt.pointer_up(px, py);
    rt.frame(0.3);
    rt.pointer_leave();
    rt.frame(0.4);
    rt.settle_all();
    rt.frame(5.);
    rt.settle_all();
    rt.frame(10.);
    let press = format!("\ntable press {{\n  x y\n  {} {}\n}}\n", milli(px), milli(py));
    std::fs::write(dir.join(format!("{name}.kn")), head.clone() + &state_before + &press)?;
    std::fs::write(dir.join(format!("{name}.rects.kn")), head.clone() + &rects(&rt)?)?;
    std::fs::write(
        dir.join(format!("{name}.boxes.kn")),
        head + &boxes(&rt)? + &texts(&rt)? + &inks(&rt)? + &hits(&rt, size)? + &palette(theme)?,
    )?;
    Ok(())
}

/// The same scene blended in linear light, the only way Kern's CPU renderer
/// blends, to tell its differences from the blending's. A fresh runtime, so
/// its renderer uploads the atlases again.
fn linear(dir: &Path, name: &str, theme: &str, size: (u32, u32)) -> Result<()> {
    let root = tempfile::tempdir()?;
    let (_store, _ids) = fixture(&root, theme)?;
    let points = (
        f32::from(u16::try_from(size.0)?),
        f32::from(u16::try_from(size.1)?),
    );
    let mut rt = conversation(&root, points)?;
    rt.set_srgb_blend(false);
    rt.settle_all();
    rt.frame(0.);
    std::fs::write(dir.join(format!("{name}.linear.instances")), instances(&rt))?;
    frame(&mut rt, &dir.join(format!("{name}.linear.png")), size, false)
}

#[test]
#[ignore = "writes the kern/desktop reference files; set P3_KERN_REFERENCE"]
fn kern_reference() -> Result<()> {
    let dir = std::env::var_os("P3_KERN_REFERENCE").context("Set P3_KERN_REFERENCE")?;
    let dir = std::path::absolute(dir)?;
    std::fs::create_dir_all(&dir)?;
    // Render from a folder outside Git, as the render check does.
    let work = tempfile::tempdir()?;
    std::env::set_current_dir(work.path())?;
    scene(&dir, "chat-black", "black", (1420, 900))?;
    scene(&dir, "chat-light", "light", (1420, 900))?;
    scene(&dir, "compact-black", "black", (680, 640))?;
    pressed(&dir, "press-sidebar", "black", (1420, 900), "sidebar")?;
    pressed(&dir, "press-fold", "black", (1420, 900), "fold-1")
}

/// Faces the Kern window measures text in: (size, weight, mono). The samples
/// lay out with the desktop's families but without its bundled font:
/// `check::open` drops its fonts guard before the scenes are laid out, so
/// these are measured the same way.
const FACES: [(f32, f32, bool); 9] = [
    (12., 400., false),
    (14., 400., false),
    (14., 500., false),
    (20. * 0.49, 700., false),
    (14., 600., false),
    (13., 400., true),
    (12., 400., true),
    (14., 670., false),
    (14. * 0.9, 400., true),
];

fn face_style(face: (f32, f32, bool)) -> rune::TextStyle {
    let style = rune::TextStyle::new(face.0, face.1);
    if face.2 { style.mono() } else { style }
}

/// Characters past ASCII that the samples set.
const EXTRA: [char; 4] = ['\u{2019}', '\u{2026}', '\u{b7}', '\u{2014}'];

fn glyphs() -> Vec<char> {
    (' '..='~').chain(EXTRA).collect()
}

/// Pair adjustments of one face: `(i << 8 | j, bits)` for the characters at
/// indices `i` and `j` of `glyphs()`, leaving out float noise below 1e-4.
fn pairs(style: rune::TextStyle, adv: &[f32]) -> Result<Vec<(u32, u32)>> {
    let set = glyphs();
    let mut out = Vec::new();
    for (i, a) in set.iter().enumerate() {
        for (j, b) in set.iter().enumerate() {
            let both = rune::text::advance(&format!("{a}{b}"), style);
            let (Some(x), Some(y)) = (adv.get(i), adv.get(j)) else {
                continue;
            };
            let d = both - x - y;
            if d.abs() >= 1e-4 {
                out.push(((u32::try_from(i)? << 8) | u32::try_from(j)?, d.to_bits()));
            }
        }
    }
    Ok(out)
}

/// One face's advances and pair adjustments as Kern lists of at most 256
/// words: `face_N_adv` holds f32 bits, `face_N_pairs_K` packs a pair key
/// above its bits. Returns the number of pair lists.
fn face_metrics(n: usize, style: rune::TextStyle, out: &mut String) -> Result<usize> {
    let adv: Vec<f32> = glyphs()
        .iter()
        .map(|c| rune::text::advance(&c.to_string(), style))
        .collect();
    let words: Vec<String> = adv.iter().map(|a| a.to_bits().to_string()).collect();
    writeln!(out, "list face_{n}_adv {{ {} }}", words.join(" "))?;
    let all = pairs(style, &adv)?;
    let mut lists = 0_usize;
    for (k, chunk) in all.chunks(256).enumerate() {
        let words: Vec<String> = chunk
            .iter()
            .map(|(key, bits)| ((u64::from(*key) << 32) | u64::from(*bits)).to_string())
            .collect();
        writeln!(out, "list face_{n}_pairs_{k} {{ {} }}", words.join(" "))?;
        lists = k.saturating_add(1);
    }
    writeln!(out)?;
    Ok(lists)
}

/// The state of the probe runtime: how far down its text sits, in points.
struct Probe(f32);

fn probe_view(probe: &Probe, _: &mut rune::Cx<Probe>) -> rune::El {
    let style = rune_kit_core::MarkdownStyle::neutral(true)
        .body_font(crate::controls::BODY)
        .code_block_font(crate::controls::CODE);
    rune::col()
        .w(400.)
        .pt(probe.0)
        .child(rune_kit_core::Markdown::new("x `y`").render(&style))
}

/// A runtime with the desktop's font families, as the scenes set them.
/// Text measured while it lives resolves faces as the scenes do.
fn families() -> Runtime<Probe> {
    let mut rt = Runtime::new(Probe(0.), probe_view, (400., 200.), rune::Env::new(true, 1.));
    rt.set_font_families(crate::typography::FAMILIES.0, crate::typography::FAMILIES.1);
    rt
}

/// The height Rune gives one line of message text that holds inline code.
/// Parley sizes such a line from the inline boxes of each run; the Kern
/// port takes this measured height instead of modelling them.
fn code_line(rt: &mut Runtime<Probe>) -> Result<f32> {
    rt.frame(0.);
    rt.elements()
        .iter()
        .find_map(|e| e.text_size.filter(|_| e.role == "text"))
        .map(|[_, h]| h)
        .context("the probe laid out no text")
}

/// The top and bottom of the inline code chip Rune paints with the probe's
/// text `down` points lower, relative to the text's top at `down` zero.
fn chip_at(rt: &mut Runtime<Probe>, down: f32) -> Result<[f32; 2]> {
    rt.update(|probe, _| probe.0 = down);
    rt.settle_all();
    rt.frame(0.);
    let top = rt
        .elements()
        .iter()
        .find(|e| e.role == "text" && e.text_size.is_some())
        .map(|e| e.rect[1] - down)
        .context("the probe laid out no text")?;
    rt.instances()
        .iter()
        .find(|i| i.params[1].abs() < 0.5)
        .map(|i| [i.rect[1] - top, i.rect[1] + i.rect[3] - top])
        .context("the probe painted no code chip")
}

/// Where Rune paints the chip behind inline code on a line of message text
/// that starts `y` points down: from `round(y + shift) + top` to
/// `round(y + shift) + bottom`, since it rounds the run's baseline and its
/// font's ascent and descent. `shift` is the baseline's offset modulo one
/// point, found by moving the text down until the chip first moves.
fn code_chip(rt: &mut Runtime<Probe>) -> Result<[f32; 3]> {
    let [top, bottom] = chip_at(rt, 0.)?;
    let (mut lo, mut hi) = (0_f32, 1_f32);
    if chip_at(rt, hi)?[0] <= top {
        anyhow::bail!("moving the probe down a point did not move its chip");
    }
    for _ in 0..32 {
        let mid = lo.midpoint(hi);
        if chip_at(rt, mid)?[0] > top {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let shift = 0.5 - hi;
    let base = shift.round();
    Ok([shift, top - base, bottom - base])
}

#[test]
#[ignore = "writes the kern/desktop text metrics; set P3_KERN_REFERENCE"]
fn kern_text_metrics() -> Result<()> {
    let dir = std::env::var_os("P3_KERN_REFERENCE").context("Set P3_KERN_REFERENCE")?;
    let mut rt = families();
    let mut out = String::from(
        "# Text metrics frozen from Rune's shaper by desktop/src/samples/kern_reference.rs.\n\
         # face_N_adv: advance of each glyph_codes character, f32 bits.\n\
         # face_N_pairs_K: (first << 40 | second << 32 | adjustment f32 bits), by index.\n\n",
    );
    let mut table = String::from("table faces {\n  id size weight mono pairs\n");
    for (n, face) in FACES.iter().enumerate() {
        let lists = face_metrics(n, face_style(*face), &mut out)?;
        writeln!(
            table,
            "  {n} {} {} {} {lists}",
            milli(face.0),
            milli(face.1),
            i64::from(face.2)
        )?;
    }
    table.push_str("}\n");
    let line = code_line(&mut rt)?;
    let [shift, top, bottom] = code_chip(&mut rt)?;
    writeln!(
        table,
        "\n# A line of message text holding inline code: its height, and the chip\n\
         # behind the code, from round(line top + code_shift) + code_top to\n\
         # round(line top + code_shift) + code_bottom. code_shift is in\n\
         # millionths of a point, the rest in thousandths.\n\
         table markdown {{\n  code_line code_shift code_top code_bottom\n  {} {} {} {}\n}}",
        milli(line),
        micro(shift),
        milli(top),
        milli(bottom)
    )?;
    let chars: Vec<String> = glyphs().iter().map(|c| u32::from(*c).to_string()).collect();
    writeln!(out, "list glyph_codes {{ {} }}\n", chars.join(" "))?;
    std::fs::write(std::path::Path::new(&dir).join("fonts.kn"), out + &table)?;
    Ok(())
}
