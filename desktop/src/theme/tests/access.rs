use super::{look, open_scaled, workspace};
use crate::Studio;
use anyhow::{Context, Result, ensure};
use rune::Runtime;
use std::collections::BTreeMap;

/// Press `key` and draw one frame, without settling: what the next frame
/// shows is what a person sees right after the click.
fn press(rt: &mut Runtime<Studio>, key: &str) -> Result<()> {
    rt.settle_all();
    rt.frame(0.);
    let (x, y) = rt.find(key).with_context(|| format!("no {key}"))?;
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.);
    rt.frame(0.016);
    Ok(())
}

/// Open the inspector and report how many elements travel after the first
/// frame, and whether anything still changes 200 ms later.
fn inspector_motion(system_reduced: bool, motion: &str) -> Result<(usize, bool)> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 1)?;
    let look: crate::settings::Look = serde_json::from_str(&format!(r#"{{"motion":"{motion}"}}"#))?;
    rt.update(|s, tx| {
        s.library_ui.interactive = true;
        s.apply_look(look);
        tx.settle();
    });
    rt.set_system_reduced_motion(system_reduced);
    rt.frame(0.);
    press(&mut rt, "inspector")?;
    ensure!(
        rt.find("inspector-panel").is_some(),
        "inspector did not open"
    );
    let first: BTreeMap<String, [f32; 4]> = rt
        .elements()
        .into_iter()
        .map(|e| (e.path, e.rect))
        .collect();
    for _ in 0..12 {
        rt.frame(1. / 60.);
    }
    let late = rt.animating();
    rt.settle_all();
    rt.frame(0.);
    let moved = rt
        .elements()
        .into_iter()
        .filter(|e| {
            first
                .get(&e.path)
                .is_some_and(|r| r.iter().zip(e.rect).any(|(a, b)| (a - b).abs() > 0.5))
        })
        .count();
    Ok((moved, late))
}

#[test]
fn reduced_motion_lands_panels_in_place() -> Result<()> {
    let (moved, _) = inspector_motion(false, "Normal")?;
    ensure!(
        moved > 0,
        "the control case no longer slides, so this test proves nothing"
    );
    for (system, motion, case) in [
        (true, "Normal", "system Reduce Motion"),
        (false, "High", "Panel animations Off"),
    ] {
        let (moved, late) = inspector_motion(system, motion)?;
        ensure!(moved == 0, "{case} still slides {moved} elements");
        ensure!(!late, "{case} still animates after 200 ms");
    }
    Ok(())
}

fn rect(rt: &Runtime<Studio>, key: &str) -> Result<[f32; 4]> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .map(|e| e.rect)
        .with_context(|| format!("no {key}"))
}

fn overlaps(a: [f32; 4], b: [f32; 4]) -> bool {
    let [ax, ay, aw, ah] = a;
    let [bx, by, bw, bh] = b;
    ax + aw > bx + 0.5 && bx + bw > ax + 0.5 && ay + ah > by + 0.5 && by + bh > ay + 0.5
}

/// The composer and window controls a person needs at this size: inside the
/// window, and none drawn over another.
fn usable(rt: &Runtime<Studio>, (w, h): (f32, f32), keys: &[&str]) -> Result<()> {
    let rects = keys
        .iter()
        .map(|key| rect(rt, key).map(|r| (*key, r)))
        .collect::<Result<Vec<_>>>()?;
    for (key, [x, y, rw, rh]) in &rects {
        ensure!(
            *x >= 0. && *y >= 0. && x + rw <= w + 0.5 && y + rh <= h + 0.5,
            "{key} at {x},{y} {rw}x{rh} leaves the {w}x{h} window"
        );
        ensure!(*rw >= 24. && *rh >= 22., "{key} shrank to {rw}x{rh}");
    }
    for (i, (a, ra)) in rects.iter().enumerate() {
        for (b, rb) in rects.iter().skip(i.saturating_add(1)) {
            ensure!(!overlaps(*ra, *rb), "{a} overlaps {b} at {w}x{h}");
        }
    }
    Ok(())
}

fn inside(inner: [f32; 4], outer: [f32; 4]) -> bool {
    let [ix, iy, iw, ih] = inner;
    let [ox, oy, ow, oh] = outer;
    ix >= ox - 0.5 && iy >= oy - 0.5 && ix + iw <= ox + ow + 0.5 && iy + ih <= oy + oh + 0.5
}

/// Each theme card keeps its whole name, its note and the chosen theme's check inside its
/// border, names sit at the same height on every card, and no card covers another.
fn cards_hold(rt: &Runtime<Studio>) -> Result<()> {
    let themes = ["black", "system", "dark", "light"];
    let mut cards = Vec::new();
    for theme in themes {
        let card = rect(rt, &format!("theme-{theme}"))?;
        for part in ["name", "note", "check"] {
            let key = format!("theme-{theme}-{part}");
            let Some(e) = rt
                .elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some(&key))
            else {
                continue;
            };
            ensure!(
                inside(e.rect, card),
                "{key} {:?} leaves its card {card:?}",
                e.rect
            );
            ensure!(!e.text_cut, "{key} is cut short");
        }
        let [_, name_y, _, _] = rect(rt, &format!("theme-{theme}-name"))?;
        cards.push((theme, card, name_y - card[1]));
    }
    rect(rt, "theme-black-check").context("the chosen theme shows no check")?;
    for (i, (a, ra, da)) in cards.iter().enumerate() {
        for (b, rb, db) in cards.iter().skip(i.saturating_add(1)) {
            ensure!(!overlaps(*ra, *rb), "the {a} card overlaps the {b} card");
            ensure!(
                (da - db).abs() < 0.5,
                "the {a} name sits at {da}, {b} at {db}"
            );
        }
    }
    Ok(())
}

#[test]
fn controls_fit_from_1x_to_2x_and_down_to_the_smallest_window() -> Result<()> {
    let dir = tempfile::tempdir()?;
    drop(workspace(&dir, 2)?);
    let composer = [
        "pane-1/prompt",
        "pane-1/attach",
        "pane-1/actions",
        "pane-1/providers",
        "pane-1/send",
    ];
    for scale in [1., 1.25, 1.5, 2.] {
        for size in [(1420., 900.), (1024., 700.), (540., 420.)] {
            let mut rt = open_scaled(&dir, size, scale)?;
            super::click(&mut rt, "pane-1/prompt")?;
            rt.paste("Check both themes");
            rt.frame(0.);
            usable(&rt, size, &composer).with_context(|| format!("composer at {scale}x"))?;
            usable(&rt, size, &["sidebar", "split"])
                .with_context(|| format!("toolbar at {scale}x"))?;
            super::click(&mut rt, "settings-bar").or_else(|_| super::click(&mut rt, "settings"))?;
            super::click(&mut rt, "category-appearance")?;
            usable(&rt, size, &["theme-black", "close-panel"])
                .with_context(|| format!("appearance at {scale}x"))?;
            cards_hold(&rt).with_context(|| format!("theme cards at {scale}x {size:?}"))?;
        }
    }
    Ok(())
}

#[test]
fn the_larger_text_and_contrast_settings_hold_at_2x() -> Result<()> {
    let dir = tempfile::tempdir()?;
    drop(workspace(&dir, 1)?);
    let mut rt = open_scaled(&dir, (540., 420.), 2.)?;
    let high = look("High")?;
    rt.update(|s, tx| {
        s.apply_look(high);
        s.display.chat.large = true;
        tx.settle();
    });
    super::click(&mut rt, "pane-1/prompt")?;
    rt.paste("Larger text at the smallest window");
    rt.frame(0.);
    usable(
        &rt,
        (540., 420.),
        &["pane-1/prompt", "pane-1/providers", "pane-1/send"],
    )
}
