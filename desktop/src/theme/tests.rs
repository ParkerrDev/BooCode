use super::{Colors, contrast};
use crate::{
    Studio,
    check::{click, open_models, open_scaled},
    settings::Look,
    tests::{fixture, workspace},
};
use anyhow::{Context, Result, ensure};
use rune::{Color, Key, KeyEvent, Mods, Runtime};

mod access;

/// Two Omarchy palettes that start out short of the minimums, one light and
/// one dark, so the derived tokens are checked on lifted colors too.
const LATTE: &str = "mode = \"light\"\naccent = \"#1e66f5\"\nselection = \"#ccd0da\"\nbackground = \"#eff1f5\"\ndark_background = \"#e3e4e8\"\nlighter_background = \"#dce0e8\"\nforeground = \"#4c4f69\"\ndark_foreground = \"#9ca0b0\"\nred = \"#d20f39\"";
const EVERFOREST: &str = "mode = \"dark\"\naccent = \"#7fbbb3\"\nselection = \"#3d484d\"\nbackground = \"#2d353b\"\ndark_background = \"#21272c\"\nlighter_background = \"#343f44\"\nforeground = \"#d3c6aa\"\ndark_foreground = \"#4f585e\"\nred = \"#e67e80\"";

fn palettes() -> Vec<(String, omarchycode::Palette)> {
    let mut all: Vec<_> = ["black", "dark", "light"]
        .into_iter()
        .map(|name| (name.to_owned(), omarchycode::palette(name)))
        .collect();
    all.push(("latte".into(), omarchycode::omarchy_palette(LATTE)));
    all.push((
        "everforest".into(),
        omarchycode::omarchy_palette(EVERFOREST),
    ));
    if let Ok(dir) = std::fs::read_dir("/usr/share/omarchy/themes") {
        for path in dir
            .take(256)
            .flatten()
            .map(|e| e.path().join("colors.toml"))
        {
            if let Ok(source) = std::fs::read_to_string(&path) {
                all.push((
                    path.display().to_string(),
                    omarchycode::omarchy_palette(&source),
                ));
            }
        }
    }
    all
}

fn look(contrast: &str) -> Result<Look> {
    Ok(serde_json::from_str(&format!(
        r#"{{"contrast":"{contrast}"}}"#
    ))?)
}

/// `(pair, ratio, minimum)` for every pairing the desktop draws.
fn pairings(c: Colors, level: &str) -> Vec<(String, f64, f64)> {
    let (text, line) = match level {
        "Medium" => (7., 3.),
        "High" => (7., 4.5),
        _ => (4.5, 1.),
    };
    let mut out = Vec::new();
    for (ground, bg) in [
        ("canvas", c.background),
        ("rail", c.rail),
        ("surface", c.surface),
    ] {
        for (name, fg, min) in [
            ("text", c.text, text),
            ("muted", c.muted, text),
            ("error", c.error, 4.5),
            ("signal", c.signal, 4.5),
            ("focus ring", c.focus, 3.),
            ("Send fill", c.accent, 3.),
            ("line", c.line, line),
        ] {
            out.push((format!("{name} on {ground}"), contrast(fg, bg), min));
        }
    }
    out.push(("Send arrow".into(), contrast(c.ink(), c.accent), 4.5));
    out
}

#[test]
fn every_theme_and_contrast_level_meets_wcag() -> Result<()> {
    let mut failures = Vec::new();
    for (name, palette) in palettes() {
        for level in ["Normal", "Medium", "High"] {
            let mut c = Colors::of(palette);
            look(level)?.apply(&mut c);
            for (pair, ratio, min) in pairings(c, level) {
                if ratio < min {
                    failures.push(format!("{name} {level}: {pair} {ratio:.2} < {min}"));
                }
            }
        }
    }
    ensure!(failures.is_empty(), "{failures:#?}");
    Ok(())
}

#[test]
fn pure_black_keeps_its_neutral_tokens_and_pink_send() {
    let c = Colors::current("black");
    assert_eq!(c.background, Color::BLACK);
    assert_eq!(
        (c.text, c.signal, c.focus),
        (Color::WHITE, Color::WHITE, Color::WHITE)
    );
    assert_eq!(c.accent, Color::srgb(0x00f2_2980));
    assert_eq!(c.ink(), Color::BLACK);
    assert!(c.error.r > 0.9 && c.error.g < 0.1, "failures are red");
}

fn press_tab(rt: &mut Runtime<Studio>, back: bool) -> Option<rune::ElementInfo> {
    let mods = if back { Mods::SHIFT } else { Mods::NONE };
    rt.key(KeyEvent {
        key: Key::Tab,
        mods,
    });
    rt.frame(0.);
    rt.elements().into_iter().find(|e| e.focused && !e.exiting)
}

/// One full cycle of Tab from the sidebar toggle, as `(key, name)`.
fn tab_cycle(rt: &mut Runtime<Studio>) -> Result<Vec<(String, String)>> {
    let mut cycle = Vec::new();
    for _ in 0..400 {
        let e = press_tab(rt, false).context("Tab left the window")?;
        let key = e.key.clone().unwrap_or_default();
        ensure!(e.focus_visible, "{key} has no visible focus");
        if key == "sidebar" && !cycle.is_empty() {
            return Ok(cycle);
        }
        if key == "sidebar" || !cycle.is_empty() {
            cycle.push((key, e.accessible_name.unwrap_or_default()));
        }
    }
    anyhow::bail!("Tab never came back around: {cycle:?}")
}

#[test]
fn tab_reaches_every_control_in_reading_order_and_wraps() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = workspace(&dir, 2)?;
    rt.frame(0.);
    let cycle = tab_cycle(&mut rt)?;
    let at = |key: &str| cycle.iter().position(|(k, _)| k == key);
    let order = [
        "sidebar",
        "new",
        "settings",
        "split",
        "pane-1/title",
        "pane-1/prompt",
        "pane-1/providers",
        "pane-2/title",
        "pane-2/prompt",
        "pane-2/providers",
    ]
    .map(at);
    ensure!(
        order.iter().all(Option::is_some) && order.is_sorted(),
        "Reading order broke: {cycle:?}"
    );
    let unnamed: Vec<_> = cycle.iter().filter(|(_, n)| n.trim().is_empty()).collect();
    ensure!(unnamed.is_empty(), "Unnamed stops: {unnamed:?}");
    let names: Vec<_> = cycle.iter().map(|(_, n)| n.as_str()).collect();
    ensure!(
        !names.contains(&"Actions  !"),
        "A shortcut leaked into a name"
    );
    let back = press_tab(&mut rt, true).context("Shift+Tab lost focus")?;
    let last = cycle.last().map(|(k, _)| k.clone());
    ensure!(
        back.key == last,
        "Shift+Tab went to {:?}, not {last:?}",
        back.key
    );
    Ok(())
}

/// Focusable controls without an accessible name on the current screen.
fn unnamed(rt: &Runtime<Studio>) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter(|e| e.focusable && !e.inert && !e.exiting && !e.disabled)
        .filter(|e| {
            e.accessible_name
                .as_deref()
                .is_none_or(|n| n.trim().is_empty())
        })
        .map(|e| e.path)
        .collect()
}

#[test]
fn every_focusable_control_is_named_on_the_main_screens() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut rt = fixture(&dir, 4, 3)?;
    let mut missing = unnamed(&rt);
    open_models(&mut rt, 1)?;
    missing.extend(unnamed(&rt));
    click(&mut rt, "close-panel").ok();
    rt.update(|s, tx| {
        s.panel = None;
        tx.settle();
    });
    rt.frame(0.);
    click(&mut rt, "settings")?;
    for page in [
        "providers",
        "general",
        "appearance",
        "usage",
        "voice",
        "shortcuts",
        "workspace",
        "devices",
        "diagnostics",
        "accounts",
        "models",
    ] {
        click(&mut rt, &format!("category-{page}"))?;
        missing.extend(unnamed(&rt).into_iter().map(|p| format!("{page}: {p}")));
    }
    ensure!(missing.is_empty(), "{missing:#?}");
    Ok(())
}
