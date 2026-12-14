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

mod caret;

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

/// How each text element was set and how big Rune laid it out, for checking
/// the Kern text model, including widths of clipped and wrapped text.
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

fn projects_and_threads(s: &Studio, out: &mut String) -> Result<()> {
    out.push_str("table projects {\n  id name\n");
    for p in &s.data.overview.projects {
        writeln!(out, "  {} {}", p.id, cell(Some(&p.name))?)?;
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

fn panes(rt: &Runtime<Studio>, out: &mut String) -> Result<()> {
    out.push_str("\ntable panes {\n  number project thread provider draft scroll parent\n");
    for p in rt.state.panes().take(4) {
        let offset = p.target.thread.and_then(|id| {
            let key = format!("thread-{id}/conversation");
            let (_, y) = rt.scroll_offset_f64(&key)?;
            let (_, max) = rt.scroll_max_f64(&key)?;
            (y < max).then_some(y)
        });
        let scroll = match offset {
            Some(y) => (y * 1000.)
                .round()
                .to_i64()
                .context("invalid offset")?
                .to_string(),
            None => "~".into(),
        };
        writeln!(
            out,
            "  {} {} {} {} {} {scroll} {}",
            p.number,
            p.target.project,
            p.target.thread.map_or("~".into(), |t| t.to_string()),
            cell(Some(&p.provider))?,
            cell(Some(&p.draft.text))?,
            p.target.parent.map_or("~".into(), |id| id.to_string()),
        )?;
    }
    out.push_str("}\n");
    Ok(())
}

fn state(rt: &Runtime<Studio>, size: (f32, f32), theme: &str) -> Result<String> {
    let s = &rt.state;
    let p = omarchycode::palette(theme);
    let mut out = String::from(
        "table window {\n  width height rail inspector sidebar details recent compact theme pane expanded welcome\n",
    );
    writeln!(
        out,
        "  {} {} {} {} {} {} {} {} {} {} {} {}\n}}\n",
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
        i64::from(s.expanded),
        i64::from(s.panel == Some(crate::Panel::Welcome)),
    )?;
    let (columns, rows) = split_bits(s)?;
    if (columns, rows) != (0.5_f32.to_bits(), 0.5_f32.to_bits()) {
        writeln!(
            out,
            "table splits {{\n  columns rows\n  {columns} {rows}\n}}\n"
        )?;
    }
    out.push_str("table palette {\n  background rail surface text muted line accent error\n");
    writeln!(
        out,
        "  {} {} {} {} {} {} {} {}\n}}\n",
        p.background, p.rail, p.surface, p.text, p.muted, p.line, p.accent, p.error
    )?;
    projects_and_threads(s, &mut out)?;
    panes(rt, &mut out)?;
    if s.panel == Some(crate::Panel::Welcome) {
        out.push_str("\ntable accounts {\n  name command\n");
        for profile in s.data.profiles.iter().take(64) {
            writeln!(
                out,
                "  {} {}",
                cell(Some(&profile.name))?,
                cell(Some(&profile.command))?
            )?;
        }
        out.push_str("}\n");
    }
    messages(s, &mut out)?;
    Ok(out)
}

/// Freeze Rune's interactive picks, including clipped rows and disabled
/// controls. A hit is an index into the complete, ordered element tree.
fn hits(rt: &Runtime<Studio>, size: (f32, f32)) -> Result<String> {
    use std::collections::{BTreeMap, BTreeSet};
    let elements = rt.elements();
    anyhow::ensure!(elements.len() <= 4096);
    let mut indexes = BTreeMap::new();
    let mut points = BTreeSet::new();
    for (i, e) in elements.iter().take(4096).enumerate() {
        anyhow::ensure!(
            indexes.insert(e.path.as_str(), i).is_none(),
            "duplicate path {}",
            e.path
        );
        let [x, y, w, h] = e.rect;
        let cx = (x + w * 0.5).floor().to_i32().context("invalid x")?;
        let cy = (y + h * 0.5).floor().to_i32().context("invalid y")?;
        points.insert((cx, cy));
    }
    points.extend([
        (-1, -1),
        (0, 0),
        (size.0.to_i32().context("width")?, 0),
        (0, size.1.to_i32().context("height")?),
    ]);
    let mut out = String::from("table hits {\n  x y node\n");
    for (x, y) in points.into_iter().take(4100) {
        let pick = rt.element_at_with(
            x.to_f32().context("x")?,
            y.to_f32().context("y")?,
            rune::Pick::new().interactive(true),
        );
        let index = match pick {
            None => -1,
            Some(p) => i64::try_from(*indexes.get(p.path()).context("missing hit path")?)?,
        };
        writeln!(out, "  {x} {y} {index}")?;
    }
    out.push_str("}\n");
    Ok(out)
}

fn input(rt: &mut Runtime<Studio>, key: u8, mods: u8, value: &str) -> Result<(i32, i32)> {
    use rune::{Key, Mods};
    let at = if key == 13 {
        let (x, y) = rt
            .find(value)
            .with_context(|| format!("missing control {value}"))?;
        rt.pointer_down(x.floor(), y.floor());
        rt.pointer_up(x.floor(), y.floor());
        (
            x.floor().to_i32().context("x")?,
            y.floor().to_i32().context("y")?,
        )
    } else {
        if key == 14 {
            rt.paste(value);
        } else {
            let input = match key {
                0 => Key::Left,
                1 => Key::Right,
                6 => Key::Backspace,
                7 => Key::Delete,
                11 => Key::Command(value.chars().next().context("missing command")?),
                12 => Key::Text(value.into()),
                15 => Key::Enter,
                _ => anyhow::bail!("unknown sample key"),
            };
            let flags = match mods {
                1 => Mods::SHIFT,
                2 => Mods::CMD,
                3 => Mods::CMD | Mods::SHIFT,
                _ => Mods::NONE,
            };
            rt.key(rune::KeyEvent {
                key: input,
                mods: flags,
            });
        }
        (0, 0)
    };
    Ok(at)
}

/// Record a real sequence of clicks and editor events without sending.
fn edits(rt: &mut Runtime<Studio>) -> Result<String> {
    edit_trace(
        rt,
        &[
            (13, 0, "pane-1/title"),
            (0, 1, ""),
            (12, 0, "?"),
            (0, 0, ""),
            (6, 0, ""),
            (13, 0, "pane-2/title"),
            (11, 2, "a"),
            (14, 0, "Review both panes"),
            (15, 1, ""),
            (12, 0, "X"),
            (0, 0, ""),
            (7, 0, ""),
            (13, 0, "pane-1/title"),
            (1, 0, ""),
            (14, 0, " now"),
            (6, 0, ""),
            (13, 0, "pane-2/title"),
        ],
    )
}

fn edit_trace(rt: &mut Runtime<Studio>, events: &[(u8, u8, &str)]) -> Result<String> {
    anyhow::ensure!(events.len() <= 256);
    let mut out = String::from("table edits {\n  key mods x y value pane anchor focus draft\n");
    for &(key, mods, value) in events {
        let (x, y) = input(rt, key, mods, value)?;
        rt.frame(0.);
        rt.settle_all();
        rt.frame(0.);
        let p = &rt.state.active;
        let text = if key == 13 { "" } else { value };
        writeln!(
            out,
            "  {key} {mods} {x} {y} {} {} {} {} {}",
            cell(Some(text))?,
            p.number,
            p.draft.anchor,
            p.draft.focus,
            cell(Some(&p.draft.text))?
        )?;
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

fn frame(rt: &mut Runtime<Studio>, path: &Path, size: (u32, u32)) -> Result<()> {
    use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer, write_png};
    let gpu = Gpu::try_new(Gpu::instance(), None).map_err(anyhow::Error::msg)?;
    let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    let target = Offscreen::new(&gpu.device, size.0, size.1);
    renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, rt);
    write_png(path, size.0, size.1, &target.read(&gpu.device))?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Chat,
    Split,
    Grid,
    Tabs,
    Zoom,
    Draft,
    Empty,
    Welcome,
}

impl View {
    fn count(self) -> usize {
        match self {
            Self::Grid => 4,
            Self::Split | Self::Tabs | Self::Zoom => 2,
            _ => 1,
        }
    }

    fn prepare(self, rt: &mut Runtime<Studio>) -> Result<()> {
        if self.count() > 1 {
            return self.split(rt);
        }
        rt.update(|s, tx| {
            match self {
                Self::Draft => s.active.target = crate::Target::blank(s.active.target.project),
                Self::Empty => {
                    if let Some(t) = s.data.overview.threads.first_mut() {
                        t.title = "New thread".into();
                        if let Some(h) = s.data.histories.get_mut(&t.id) {
                            h.messages.clear();
                        }
                    }
                }
                Self::Welcome => s.show(crate::Panel::Welcome, tx),
                _ => {}
            }
            tx.settle();
        });
        rt.frame(0.);
        if matches!(self, Self::Draft | Self::Empty) {
            anyhow::ensure!(rt.state.blank_draft(&rt.state.active));
        }
        Ok(())
    }

    fn split(self, rt: &mut Runtime<Studio>) -> Result<()> {
        let drafts = [
            "Check the cursor.\nThen save.",
            "Keep this draft.",
            "Run tests",
            "",
        ];
        rt.update(|s, tx| {
            for (n, draft) in crate::layout::SLOTS.into_iter().zip(drafts) {
                let Some(pane) = s.pane_mut(n) else { continue };
                pane.draft = rune::TextEdit::new(draft);
                if n == 4 {
                    pane.target = crate::Target::blank(pane.target.project);
                }
                let Some(id) = pane.target.thread else {
                    continue;
                };
                // The replacement rows get new ids. A removed row cannot
                // report its exit to the old intersection observer.
                if let Some(read) = s.reading.get_mut(&id) {
                    read.map.visible.clear();
                }
                if let Some(h) = s.data.histories.get_mut(&id) {
                    h.messages = super::dialogue();
                    let base = i64::from(n).saturating_mul(100);
                    for m in h.messages.iter_mut().take(4) {
                        m.id = m.id.saturating_add(base);
                    }
                    if n == 2 {
                        h.messages.pop();
                    }
                }
            }
            s.activate(2);
            s.expanded = self == Self::Zoom;
            tx.settle();
        });
        rt.frame(0.);
        rt.settle_all();
        anyhow::ensure!(rt.state.panes().count() == self.count());
        if matches!(self, Self::Split | Self::Grid) {
            let id = rt
                .state
                .pane(1)
                .and_then(|p| p.target.thread)
                .context("left thread")?;
            let key = format!("thread-{id}/conversation");
            rt.update(|_, tx| tx.scroll_to_instant(key.clone(), 0., 41.));
            rt.frame(0.);
            rt.settle_all();
            anyhow::ensure!(
                rt.scroll_offset_f64(&key)
                    .is_some_and(|(_, y)| y.to_bits() == 41_f64.to_bits())
            );
        }
        Ok(())
    }
}

fn point_size(size: (u32, u32)) -> Result<(f32, f32)> {
    let points = (
        f32::from(u16::try_from(size.0)?),
        f32::from(u16::try_from(size.1)?),
    );
    Ok(points)
}

fn save(
    rt: &mut Runtime<Studio>,
    dir: &Path,
    name: &str,
    theme: &str,
    size: (u32, u32),
) -> Result<()> {
    let points = point_size(size)?;
    let head = format!(
        "# The {name} sample, theme {theme}, frozen from the Rust desktop by\n\
         # desktop/src/samples/kern_reference.rs. Coordinates are thousandths of a point.\n\n"
    );
    std::fs::write(
        dir.join(format!("{name}.kn")),
        head.clone() + &state(rt, points, theme)?,
    )?;
    std::fs::write(
        dir.join(format!("{name}.boxes.kn")),
        head + &boxes(rt)? + &texts(rt)?,
    )?;
    std::fs::write(dir.join(format!("{name}.hits.kn")), hits(rt, points)?)?;
    std::fs::write(dir.join(format!("{name}.instances")), instances(rt))?;
    frame(rt, &dir.join(format!("{name}.png")), size)?;
    Ok(())
}

/// The first click activates the left pane and leaves the other draft intact.
fn navigate(rt: &mut Runtime<Studio>, dir: &Path, size: (u32, u32)) -> Result<()> {
    let mut out = String::from("table navigation {\n  x y scene\n");
    for (button, name) in [
        ("scroll-end", "tail-black"),
        ("turn-previous", "previous-black"),
        ("turn-next", "next-black"),
    ] {
        let (x, y) = input(rt, 13, 0, button)?;
        rt.frame(0.);
        rt.settle_all();
        rt.frame(0.);
        anyhow::ensure!(rt.state.active.number == 1);
        writeln!(out, "  {x} {y} \"{name}\"")?;
        save(rt, dir, name, "black", size)?;
    }
    out.push_str("}\n");
    std::fs::write(dir.join("edited-black.navigation.kn"), out)?;
    Ok(())
}

// The legacy Rust layout exposes its private split ratios through Serialize.
// Store binary32 bits in the fixture so the original grow factors survive.
fn split_bits(s: &Studio) -> Result<(u32, u32)> {
    let layout = serde_json::to_value(s.splits)?;
    let bits = |key: &str| {
        layout
            .get(key)
            .and_then(serde_json::Value::as_f64)
            .and_then(|v| v.to_f32())
            .map(f32::to_bits)
            .context("split ratio")
    };
    Ok((bits("columns")?, bits("rows")?))
}

fn drag_step(rt: &mut Runtime<Studio>, out: &mut String, event: (u8, u8, i32, i32)) -> Result<()> {
    let (key, count, x, y) = event;
    let px = x.to_f32().context("x")?;
    let py = y.to_f32().context("y")?;
    match key {
        21 => rt.pointer_down(px, py),
        22 => rt.pointer_move(px, py),
        23 => rt.pointer_up(px, py),
        24 => rt.cancel_pointer(),
        16 => rt.set_viewport((px, py), 1.),
        13 => {
            rt.pointer_down(px, py);
            rt.pointer_up(px, py);
        }
        _ => anyhow::bail!("unexpected drag event"),
    }
    rt.frame(0.);
    rt.settle_all();
    rt.frame(0.);
    let elements = rt.elements();
    let coordinate = |key: &str, vertical| {
        elements
            .iter()
            .take(4096)
            .find(|e| e.key.as_deref() == Some(key))
            .map_or(-1, |e| {
                let [left, top, _, _] = e.rect;
                milli(if vertical { top } else { left })
            })
    };
    writeln!(
        out,
        "  {key} {count} {x} {y} {} {} {} {} {}",
        rt.state.active.number,
        coordinate("columns-top", false),
        coordinate("columns-bottom", false),
        coordinate("rows", true),
        coordinate("size-navigation", false)
    )?;
    Ok(())
}

fn grid_drags(rt: &mut Runtime<Studio>, dir: &Path, size: (u32, u32)) -> Result<()> {
    let mut out = String::from("table drags {\n  key clicks x y active top bottom rows rail\n");
    for event in [
        (21, 1, 878, 62),
        (22, 0, 944, 686),
        (23, 0, 1001, 785),
        (21, 1, 1280, 530),
        (22, 0, 140, 465),
        (23, 0, 140, 442),
    ] {
        drag_step(rt, &mut out, event)?;
    }
    save(rt, dir, "unequal-light", "light", size)?;
    for control in ["pane-2/maximize", "pane-2/maximize"] {
        let (x, y) = rt.find(control).context("zoom")?;
        drag_step(
            rt,
            &mut out,
            (
                13,
                0,
                x.floor().to_i32().context("x")?,
                y.floor().to_i32().context("y")?,
            ),
        )?;
    }
    for event in [
        (16, 0, 620, 700),
        (16, 0, 970, 600),
        (16, 0, 1500, 1000),
        (21, 1, 1005, 880),
        (22, 0, -40, 280),
        (24, 0, 0, 0),
        (23, 0, 1320, 800),
        (21, 1, 700, 437),
        (23, 0, 500, 1280),
    ] {
        drag_step(rt, &mut out, event)?;
    }
    save(rt, dir, "clamped-light", "light", size)?;
    for event in [
        (21, 1, 584, 160),
        (23, 0, 584, 160),
        (21, 2, 584, 160),
        (23, 0, 584, 160),
        (21, 1, 264, 800),
        (22, 0, 1450, 900),
        (23, 0, 1480, 950),
        (21, 1, 382, 700),
        (23, 0, -30, 510),
    ] {
        drag_step(rt, &mut out, event)?;
    }
    out.push_str("}\n");
    std::fs::write(dir.join("grid-light.drags.kn"), out)?;
    Ok(())
}

/// Record the rows intersecting each real conversation after a history change.
fn visible_rows(rt: &Runtime<Studio>, step: usize, out: &mut String) -> Result<()> {
    let elements = rt.elements();
    anyhow::ensure!(elements.len() <= 4096);
    for pane in rt.state.panes().take(2) {
        let thread = pane.target.thread.context("missing history")?;
        let key = format!("thread-{thread}/conversation");
        let [_, top, _, height] = elements
            .iter()
            .take(4096)
            .find(|e| e.key.as_deref() == Some(&key))
            .context("conversation")?
            .rect;
        let (.., offset) = rt.scroll_offset_f64(&key).context("history offset")?;
        let offset = (offset * 1000.).round().to_i64().context("offset range")?;
        let path = format!("/timeline-{thread}/");
        for e in elements
            .iter()
            .take(4096)
            .filter(|e| e.path.contains(&path))
        {
            let Some(id) = e.key.as_deref().and_then(|k| k.strip_prefix("message-")) else {
                continue;
            };
            let [x, y, w, h] = e.rect;
            if y < top + height && y + h > top {
                writeln!(
                    out,
                    "  {step} {} {offset} {id} {} {} {} {}",
                    pane.number,
                    milli(x),
                    milli(y),
                    milli(w),
                    milli(h)
                )?;
            }
        }
    }
    Ok(())
}

fn long_history(rt: &mut Runtime<Studio>) -> Result<[i64; 2]> {
    let thread = |n| {
        rt.state
            .pane(n)
            .and_then(|p| p.target.thread)
            .context("thread")
    };
    let ids = [thread(1)?, thread(2)?];
    let templates = super::dialogue();
    let mut prepared = Vec::new();
    for (id, base) in ids.into_iter().zip([1000_i64, 2000]) {
        let mut messages = Vec::with_capacity(64);
        for index in 1_i64..=64 {
            let i = usize::try_from(index.saturating_sub(1) % 2)?;
            let mut message = templates.get(i).context("message")?.clone();
            message.id = base.saturating_add(index);
            message.body = format!("History row {}", message.id);
            if index % 6 == 0 {
                message.body.push_str("\nSecond line\nThird line");
            }
            messages.push(message);
        }
        prepared.push((id, messages));
    }
    rt.update(move |s, tx| {
        for (id, messages) in prepared.into_iter().take(2) {
            if let Some(h) = s.data.histories.get_mut(&id) {
                h.messages = messages;
            }
            if let Some(read) = s.reading.get_mut(&id) {
                read.map.visible.clear();
            }
        }
        tx.settle();
    });
    rt.frame(0.);
    rt.settle_all();
    let [left, right] = ids;
    rt.update(|_, tx| {
        tx.scroll_to_instant(format!("thread-{left}/conversation"), 0., 3101.);
        tx.scroll_to_bottom_instant(format!("thread-{right}/conversation"));
    });
    rt.frame(0.);
    rt.settle_all();
    rt.frame(0.);
    Ok(ids)
}

fn stream_history(rt: &mut Runtime<Studio>, dir: &Path, size: (u32, u32)) -> Result<()> {
    let [left, right] = long_history(rt)?;
    save(rt, dir, "history-black", "black", size)?;
    let mut updates = String::from("table updates {\n  key pane id body\n");
    let mut visible = String::from("table visible {\n  step pane offset id x y w h\n");
    visible_rows(rt, 0, &mut visible)?;
    for (index, (pane, id, body)) in [
        (1, 1002, "Earlier reply\nMore text\nThird line\nFourth line"),
        (2, 2064, "Reply in progress\nMore text\nMore text"),
        (1, 1002, "Short again"),
        (1, 1064, "Tail\nAnother line"),
        (2, 2064, "Done"),
    ]
    .into_iter()
    .enumerate()
    {
        let thread = if pane == 1 { left } else { right };
        rt.update(|s, tx| {
            if let Some(message) = s
                .data
                .histories
                .get_mut(&thread)
                .and_then(|h| h.messages.iter_mut().take(128).find(|m| m.id == id))
            {
                message.body = body.into();
            }
            tx.settle();
        });
        rt.frame(0.);
        rt.settle_all();
        rt.frame(0.);
        writeln!(updates, "  25 {pane} {id} {}", cell(Some(body))?)?;
        visible_rows(rt, index.saturating_add(1), &mut visible)?;
    }
    updates.push_str("}\n");
    visible.push_str("}\n");
    std::fs::write(
        dir.join("history-black.updates.kn"),
        updates + "\n" + &visible,
    )?;
    Ok(())
}

fn scene(view: View, dir: &Path, name: &str, theme: &str, size: (u32, u32)) -> Result<()> {
    let root = tempfile::tempdir()?;
    let (store, ids) = fixture(&root, theme)?;
    store.save_layout(ids.get(..view.count()).context("sample layout")?)?;
    let points = point_size(size)?;
    let mut rt = conversation(&root, points)?;
    view.prepare(&mut rt)?;
    rt.settle_all();
    rt.frame(0.);
    save(&mut rt, dir, name, theme, size)?;
    if view == View::Grid {
        grid_drags(&mut rt, dir, size)?;
    }
    if view == View::Split {
        std::fs::write(dir.join(format!("{name}.edits.kn")), edits(&mut rt)?)?;
        save(&mut rt, dir, "edited-black", theme, size)?;
        navigate(&mut rt, dir, size)?;
        stream_history(&mut rt, dir, size)?;
    }
    Ok(())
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
    scene(View::Chat, &dir, "chat-black", "black", (1420, 900))?;
    scene(View::Chat, &dir, "chat-light", "light", (1420, 900))?;
    scene(View::Chat, &dir, "compact-black", "black", (680, 640))?;
    scene(View::Split, &dir, "split-black", "black", (2240, 550))?;
    freeze_undo(&dir)?;
    freeze_pointer(&dir)?;
    scene(View::Grid, &dir, "grid-light", "light", (1500, 1000))?;
    scene(View::Tabs, &dir, "tabs-black", "black", (620, 700))?;
    scene(View::Zoom, &dir, "zoom-black", "black", (1420, 900))?;
    scene(View::Draft, &dir, "draft-black", "black", (1420, 900))?;
    scene(View::Empty, &dir, "empty-light", "light", (680, 640))?;
    scene(View::Welcome, &dir, "welcome-black", "black", (1420, 900))
}

/// Faces the Kern window measures text in: (size, weight, mono). The samples
/// lay out with the desktop's families but without its bundled font:
/// `check::open` drops its fonts guard before the scenes are laid out, so
/// these are measured the same way.
const FACES: [(f32, f32, bool); 11] = [
    (12., 400., false),
    (14., 400., false),
    (14., 500., false),
    (20. * 0.49, 700., false),
    (14., 600., false),
    (13., 400., true),
    (12., 400., true),
    (14., 670., false),
    (14. * 0.9, 400., true),
    (27., 560., false),
    (26., 620., false),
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

fn probe_view() -> rune::El {
    let style = rune_kit_core::MarkdownStyle::neutral(true)
        .body_font(crate::controls::BODY)
        .code_block_font(crate::controls::CODE);
    rune::col()
        .w(400.)
        .child(rune_kit_core::Markdown::new("x `y`").render(&style))
}

/// A runtime with the desktop's font families, as the scenes set them.
/// Text measured while it lives resolves faces as the scenes do.
fn families() -> Runtime<()> {
    let mut rt = Runtime::new(
        (),
        |(), _| probe_view(),
        (400., 200.),
        rune::Env::new(true, 1.),
    );
    rt.set_font_families(crate::typography::FAMILIES.0, crate::typography::FAMILIES.1);
    rt
}

/// The height Rune gives one line of message text that holds inline code.
/// Parley sizes such a line from the inline boxes of each run; the Kern
/// port takes this measured height instead of modelling them.
fn code_line(rt: &mut Runtime<()>) -> Result<f32> {
    rt.frame(0.);
    rt.elements()
        .iter()
        .find_map(|e| e.text_size.filter(|_| e.role == "text"))
        .map(|[_, h]| h)
        .context("the probe laid out no text")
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
    writeln!(
        table,
        "\ntable markdown {{\n  code_line\n  {}\n}}",
        milli(code_line(&mut rt)?)
    )?;
    let chars: Vec<String> = glyphs().iter().map(|c| u32::from(*c).to_string()).collect();
    writeln!(out, "list glyph_codes {{ {} }}\n", chars.join(" "))?;
    std::fs::write(std::path::Path::new(&dir).join("fonts.kn"), out + &table)?;
    Ok(())
}

/// Real Rune text elements with labels beyond the old sample alphabet.
/// Keep the line height fixed so each additional line is observable.
fn label_size(
    label: &'static str,
    style: rune::TextStyle,
    width: f32,
    wrap: bool,
) -> Result<[f32; 2]> {
    let mut rt = Runtime::new(
        (label, style, width, wrap),
        |&(label, style, width, wrap), _| {
            let run = rune::text(label).font(style.lh(40.)).w(width);
            rune::col().child(if wrap { run.wrap() } else { run.truncate() })
        },
        (400., 600.),
        rune::Env::new(true, 1.),
    );
    rt.set_font_families(crate::typography::FAMILIES.0, crate::typography::FAMILIES.1);
    rt.frame(0.);
    rt.elements()
        .iter()
        .find_map(|e| e.text_size.filter(|_| e.role == "text"))
        .context("the font probe laid out no label")
}

#[test]
#[ignore = "writes offscreen label measurements; set P3_KERN_REFERENCE"]
fn kern_font_labels() -> Result<()> {
    let dir = std::env::var_os("P3_KERN_REFERENCE").context("Set P3_KERN_REFERENCE")?;
    let mut out = String::from("table labels {\n  style width wrap text tw th\n");
    let cases = [
        (380_u16, false, "Café Noël • office AV"),
        (84, false, "Été   à Zürich, édition 3"),
        (4, false, "Öffnen"),
        (4, false, "Ö"),
        (82, true, "fi café naïve   AV file"),
        (95, true, "Vérité\nclé à clé\n"),
        (120, true, "co-op résumé • fête"),
    ];
    for (n, face) in FACES.iter().enumerate() {
        for (width, wrap, label) in cases {
            let [w, h] = label_size(label, face_style(*face), f32::from(width), wrap)?;
            writeln!(
                out,
                "  {n} {width} {} {} {} {}",
                i64::from(wrap),
                cell(Some(label))?,
                milli(w),
                milli(h)
            )?;
        }
    }
    out.push_str("}\n");
    std::fs::write(Path::new(&dir).join("labels.kn"), out)?;
    Ok(())
}

/// Load the same four static fonts as the desktop. Keep this text system
/// isolated so the machine's installed fallback families cannot enter a run.
fn unicode_faces() -> Result<[Vec<u8>; 4]> {
    let assets = if let Some(root) = std::env::var_os("P3_RUNE_ROOT") {
        Path::new(&root).join("crates/rune/assets")
    } else {
        let home = std::env::var_os("HOME").context("missing home directory")?;
        std::fs::read_dir(Path::new(&home).join(".cargo/git/checkouts"))?
            .take(4096)
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("rune-"))
            .map(|entry| entry.path().join("30b9bd6/crates/rune/assets"))
            .find(|path| path.is_dir())
            .context("missing pinned rune checkout")?
    };
    let mono = std::env::var_os("P3_RUNE_MONO")
        .unwrap_or_else(|| "/usr/share/fonts/liberation/LiberationMono-Regular.ttf".into());
    Ok([
        std::fs::read(assets.join("Inter-Regular.ttf"))?,
        std::fs::read(assets.join("Inter-Medium.ttf"))?,
        std::fs::read(assets.join("Inter-SemiBold.ttf"))?,
        std::fs::read(mono)?,
    ])
}

fn unicode_system(fonts: &[Vec<u8>; 4]) -> rune::text::TextSystem {
    let mut config = rune::text::FontConfig::new()
        .system_fonts(false)
        .bundled_fonts(false)
        .families("Inter, Liberation Mono", "Liberation Mono, Inter");
    for font in fonts {
        config = config.with_font(font.clone());
    }
    rune::text::TextSystem::with_config(config)
}

/// Use Rune's completed lines, including hanging whitespace in each
/// byte range and excluding it from the visible width.
fn wrapped_label(
    system: &mut rune::text::TextSystem,
    out: &mut String,
    (n, width, anywhere): (usize, u16, bool),
    sample: &str,
    copies: usize,
) -> Result<()> {
    use rune::text::{RichLayoutOptions, spec_height, text_width};
    const MAX_BYTES: usize = 65_540;
    let size = sample
        .len()
        .checked_mul(copies)
        .context("wrap fixture overflow")?;
    anyhow::ensure!((1..=MAX_BYTES).contains(&size), "invalid wrap fixture size");
    let mut text = String::new();
    text.try_reserve(size)?;
    for _ in 0..copies {
        text.push_str(sample);
    }
    let style = face_style(*FACES.get(n).context("missing wrap style")?).lh(22.);
    let options = RichLayoutOptions::new();
    let layout = system.layout_rich_with(
        &text,
        &[],
        style,
        1.,
        Some(f32::from(width)),
        if anywhere {
            options.wrap_anywhere()
        } else {
            options
        },
    );
    let mut lines = String::new();
    lines.try_reserve(32 * 4097)?;
    let mut end = 0;
    for line in layout.lines().take(4097) {
        let range = line.text_range();
        anyhow::ensure!(range.start == end, "noncontiguous layout");
        end = range.end;
        let metrics = line.metrics();
        let advance = text_width(metrics.advance - metrics.hanging_advance);
        write!(lines, " {end} {}", milli(advance))?;
    }
    anyhow::ensure!(end == text.len(), "incomplete layout");
    writeln!(
        out,
        "  {n} {width} 1 {} {} {} {} {} {copies}",
        cell(Some(sample))?,
        u8::from(anywhere),
        milli(text_width(layout.width())),
        milli(spec_height(&layout, style, 1., true)),
        cell(Some(lines.trim_start()))?,
    )?;
    Ok(())
}

#[test]
#[ignore = "writes isolated wrapped line geometry; set P3_KERN_REFERENCE"]
fn kern_line_breaks() -> Result<()> {
    let dir = std::env::var_os("P3_KERN_REFERENCE").context("Set P3_KERN_REFERENCE")?;
    let mut system = unicode_system(&unicode_faces()?);
    let mut out =
        String::from("table labels {\n  style width wrap text anywhere tw th lines copies\n");
    out.try_reserve(256 * 1024)?;
    for n in [1, 5] {
        for text in [
            "漢字、漢字。中",
            "中（漢",
            "中、漢",
            "Aa-1",
            "BB-1",
            "a   \r\nb  ",
            "A中B(字)漢",
            "字（中文）字",
            "a-1 -23 foo?bar",
            "a/b/c?x=1&y=2",
            "a\u{a0}b c   d ",
            "éte\u{301} x\u{30b} ŉ中",
            "α\u{301}β Привет 中",
            "AV office affine",
            "ab\u{200b}cd\u{2060}ef",
            "a\r\nb\rc\nd\n",
            "漢\u{2028}x\u{2029}y",
            "a\u{3000}b\u{3000}c",
            "\n\n",
        ] {
            for anywhere in [false, true] {
                for width in [1, 19, 32, 57, 128] {
                    wrapped_label(&mut system, &mut out, (n, width, anywhere), text, 1)?;
                }
            }
        }
    }
    for text in [
        // At 780 points, glyph 85 is a closing comma. The preceding glyph
        // must move with it onto the next line, including on a paragraph hit.
        format!("中{}", "漢字、".repeat(28)),
        "x\u{30b} αβ中-1 ".repeat(18),
        "a".repeat(1040),
        format!("{}漢字、a-1", "x ".repeat(511)),
    ] {
        wrapped_label(&mut system, &mut out, (1, 780, true), &text, 1)?;
    }
    // Four UTF-8 bytes per repetition, at and just beyond Rune's bound.
    for copies in [16_384, 16_385] {
        wrapped_label(&mut system, &mut out, (1, 780, true), "éx ", copies)?;
    }
    out.push_str("}\n");
    std::fs::write(Path::new(&dir).join("linebreaks.kn"), out)?;
    Ok(())
}

/// Compare scale-one cursor hits on actual shaped visual lines, including
/// both sides of the exact midpoint of the primary missing Han glyph.
fn pointer_samples(system: &mut rune::text::TextSystem, text: &str) -> Result<String> {
    use rune::text::{RichLayoutOptions, cursor_from_point};
    anyhow::ensure!(text.len() <= 4096);
    let style = face_style(*FACES.get(1).context("missing prompt style")?).lh(22.);
    let layout = system.layout_rich_with(
        text,
        &[],
        style,
        1.,
        Some(780.),
        RichLayoutOptions::new().wrap_anywhere(),
    );
    anyhow::ensure!(layout.len() <= 32);
    let mut points = String::new();
    points.try_reserve(64 * 1024)?;
    for line in layout.lines().take(32) {
        let metrics = line.metrics();
        let top = (metrics.block_min_coord * 64.)
            .round()
            .to_u16()
            .context("top")?;
        let bottom = (metrics.block_max_coord * 64.)
            .round()
            .to_u16()
            .context("bottom")?;
        for y in [top, bottom.checked_sub(1).context("zero height")?] {
            for x in [
                0_u16, 64, 260, 262, 293, 294, 295, 384, 513, 640, 832, 1090, 1520, 1856, 2432,
                3200, 4800, 6421, 10932, 26014, 48000, 49919,
            ] {
                let hit = cursor_from_point(&layout, f32::from(x) / 64., f32::from(y) / 64.);
                let byte = hit.index();
                anyhow::ensure!(text.is_char_boundary(byte), "bad cursor position");
                write!(points, " {x} {y} {byte}")?;
            }
        }
    }
    Ok(points)
}

#[test]
#[ignore = "writes isolated prompt pointer hits; set P3_KERN_REFERENCE"]
fn kern_pointer_geometry() -> Result<()> {
    let dir = std::env::var_os("P3_KERN_REFERENCE").context("Set P3_KERN_REFERENCE")?;
    let mut system = unicode_system(&unicode_faces()?);
    let mut out = String::from("table geometry {\n  text points\n");
    out.try_reserve(256 * 1024)?;
    for text in [
        "AV office affine 123.45".to_owned(),
        "中漢、Greek Ωμέγα Привет".to_owned(),
        "e\u{301}te\u{301} x\u{30b} a\u{323}\u{301} ŋ".to_owned(),
        "éZ\n\nsecond\n".to_owned(),
        "abc\r\nDEF\rXY\u{2028}z\u{2029}end".to_owned(),
        "one   two  \n  tail ".to_owned(),
        "abcdefgh".repeat(32),
        "middle words and a space ".repeat(12),
        format!("中{}", "漢字、".repeat(28)),
        "first\nsecond\nthird\nfourth\nfifth\nsixth\nlast".to_owned(),
    ] {
        let points = pointer_samples(&mut system, &text)?;
        writeln!(
            out,
            "  {} {}",
            cell(Some(&text))?,
            cell(Some(points.trim_start()))?
        )?;
    }
    out.push_str("}\n");
    std::fs::write(Path::new(&dir).join("geometry.kn"), out)?;
    Ok(())
}

/// Exercise both real split editors and Shift presses with the modifiers
/// delivered before the press, as in Rune's input click tests.
fn freeze_pointer(dir: &Path) -> Result<()> {
    let root = tempfile::tempdir()?;
    let (store, ids) = fixture(&root, "black")?;
    store.save_layout(ids.get(..2).context("sample layout")?)?;
    let mut rt = conversation(&root, point_size((2240, 550))?)?;
    View::Split.prepare(&mut rt)?;
    rt.settle_all();
    rt.frame(0.);
    let mut out = String::from("table presses {\n  key x y pane anchor focus\n");
    out.try_reserve(1024)?;
    for (key, target, dx, dy) in [
        (19, "pane-1/prompt", 2., 5.),
        (20, "pane-1/prompt", 46., 31.),
        (19, "pane-1/prompt", 244., 31.),
        (20, "pane-1/prompt", 1., 5.),
        (20, "pane-1/prompt", 5., 31.),
        (19, "pane-2/prompt", 1., 5.),
        (20, "pane-2/prompt", 150., 5.),
        (19, "pane-1/prompt", 331., 5.),
    ] {
        let [left, top, _, _] = rt
            .elements()
            .iter()
            .take(4096)
            .find(|e| e.key.as_deref() == Some(target))
            .context("missing split prompt")?
            .rect;
        let (x, y) = ((left + dx).floor(), (top + dy).floor());
        let mods = if key == 20 {
            rune::Mods::SHIFT
        } else {
            rune::Mods::NONE
        };
        rt.physical_input(rune::PhysicalInput::Modifiers(mods));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.);
        rt.settle_all();
        rt.frame(0.);
        let pane = &rt.state.active;
        writeln!(
            out,
            "  {key} {x} {y} {} {} {}",
            pane.number, pane.draft.anchor, pane.draft.focus
        )?;
    }
    out.push_str("}\n");
    std::fs::write(dir.join("split-black.pointer.kn"), out)?;
    Ok(())
}

fn unicode_record(
    system: &mut rune::text::TextSystem,
    fonts: &[Vec<u8>],
    style: rune::TextStyle,
    text: &str,
) -> Result<String> {
    let raw = system.layout_rich(text, &[], style, 1., None);
    let mut record = String::new();
    for (i, _) in text.char_indices().take(128) {
        let cluster = rune::text::parley::Cluster::from_byte_index(&raw, i)
            .context("missing unicode cluster")?;
        let range = cluster.text_range();
        if range.start == i {
            let run = cluster.run();
            let face = fonts
                .iter()
                .position(|font| font.as_slice() == run.font().data.as_ref())
                .context("unexpected unicode face")?;
            let glyph = cluster.glyphs().next().context("missing cluster glyph")?;
            write!(
                record,
                " {} {face} {} {}",
                range.end,
                glyph.id,
                cluster.advance().to_bits()
            )?;
        }
    }
    Ok(format!("{}{}", raw.full_width().to_bits(), record))
}

#[test]
#[ignore = "writes isolated unicode font measurements; set P3_KERN_REFERENCE"]
fn kern_unicode() -> Result<()> {
    let dir = std::env::var_os("P3_KERN_REFERENCE").context("Set P3_KERN_REFERENCE")?;
    let fonts = unicode_faces()?;
    let mut system = unicode_system(&fonts);
    let mut out = String::from("table labels {\n  style width wrap text record\n");
    for n in [1, 2, 4, 5, 8] {
        let style = face_style(*FACES.get(n).context("missing unicode style")?);
        for text in [
            "e\u{301}",
            "x\u{301}",
            "x\u{30b}",
            "a\u{323}\u{301}",
            "a\u{301}\u{323}",
            "q\u{301}\u{300}",
            "\u{301}",
            "A\u{301}V",
            "κόσμος",
            "α\u{301}",
            "Привет",
            "и\u{306}",
            "AΩb",
            "ŉ",
            "ȷ",
            "A中B",
            "𠀀",
            "中",
            "A中Ωȷŉ",
        ] {
            let record = unicode_record(&mut system, &fonts, style, text)?;
            writeln!(
                out,
                "  {n} 380 0 {} {}",
                cell(Some(text))?,
                cell(Some(&record))?
            )?;
        }
    }
    out.push_str("}\n");
    std::fs::write(Path::new(&dir).join("unicode.kn"), out)?;
    Ok(())
}

#[test]
#[ignore = "writes wrapped and clipped unicode labels; set P3_KERN_REFERENCE"]
fn kern_unicode_layout() -> Result<()> {
    let dir = std::env::var_os("P3_KERN_REFERENCE").context("Set P3_KERN_REFERENCE")?;
    let mut out = String::from("table labels {\n  style width wrap text tw th\n");
    for n in [1, 2, 4, 5, 8] {
        let style = face_style(*FACES.get(n).context("missing unicode style")?);
        for (width, wrap, text) in [
            (4_u16, false, "e\u{301}"),
            (4, false, "x\u{301}y"),
            (35, false, "e\u{301}te\u{301} cafe\u{301}"),
            (66, false, "κόσμος Привет"),
            (
                48,
                true,
                "e\u{301}te\u{301} a\u{323}\u{301} x\u{301} cafe\u{301}",
            ),
            (65, true, "Привет κόσμος\nα\u{301} и\u{306}"),
        ] {
            let [w, h] = label_size(text, style, f32::from(width), wrap)?;
            writeln!(
                out,
                "  {n} {width} {} {} {} {}",
                i64::from(wrap),
                cell(Some(text))?,
                milli(w),
                milli(h)
            )?;
        }
    }
    out.push_str("}\n");
    std::fs::write(Path::new(&dir).join("marked.kn"), out)?;
    Ok(())
}

/// Use a fresh split in the same isolated working directory as the scenes.
fn freeze_undo(dir: &Path) -> Result<()> {
    let root = tempfile::tempdir()?;
    let (store, ids) = fixture(&root, "black")?;
    store.save_layout(ids.get(..2).context("sample layout")?)?;
    let mut rt = conversation(&root, point_size((2240, 550))?)?;
    View::Split.prepare(&mut rt)?;
    rt.settle_all();
    rt.frame(0.);
    let events = history_keys();
    let trace = edit_trace(&mut rt, &events)?;
    std::fs::write(dir.join("split-black.undo.kn"), trace)?;
    Ok(())
}

#[rustfmt::skip]
fn history_keys() -> Vec<(u8, u8, &'static str)> {
    let undo = (11, 2, "z");
    let redo = (11, 3, "z");
    let left = (13, 0, "pane-1/title");
    let right = (13, 0, "pane-2/title");
    let all = (11, 2, "a");
    let back = (6, 0, "");
    let delete = (7, 0, "");
    let select = (0, 1, "");
    vec![
        left, undo, redo, all, (14, 0, "Aé漢e\u{301}😀"), select, select,
        (12, 0, "Ω"), (12, 0, " "), (12, 0, "x"), (15, 1, ""), (12, 0, "y"),
        undo, undo, undo, redo, redo, redo, back, back, (12, 0, "λ"), undo, redo, undo, undo, redo,
        (0, 0, ""), (1, 0, ""), (12, 0, "!"), redo, undo, undo, redo, redo,
        right, all, (12, 0, "é"), (12, 0, "ç"), undo, redo,
        (14, 0, "中"), (14, 0, "文"), undo, undo, redo, redo,
        (0, 0, ""), delete, back, (12, 0, "a"), undo, redo,
        left, undo, right, undo, left, redo, right, redo,
        all, back, (12, 0, "e"), (12, 0, "\u{301}"), back, undo, undo, redo, redo,
        (12, 0, "a"), left, right, (12, 0, "b"), undo, redo,
        all, (14, 0, "é🪴"), (0, 0, ""), (0, 0, ""), (1, 1, ""),
        (12, 0, "ç"), undo, redo, undo, (12, 0, "è"), redo,
    ]
}
