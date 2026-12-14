use super::{BLACK, DARK, LIGHT, Palette, contrast, legible, lift, palette, parse};

/// Stock Omarchy palettes whose own colors fall short somewhere: dim
/// secondary text (everforest, miasma, solitude, catppuccin-latte, kanagawa,
/// vantablack, white), dim or gray reds (kanagawa, miasma, solitude) and a
/// raised surface as dark as the text it carries (white). Only the keys the
/// app reads are kept.
const OMARCHY: [(&str, &str); 7] = [
    (
        "white",
        "mode = \"light\"\naccent = \"#6e6e6e\"\nselection = \"#c0c0c0\"\nbackground = \"#ffffff\"\ndark_background = \"#f5f5f5\"\nlighter_background = \"#c0c0c0\"\nforeground = \"#000000\"\ndark_foreground = \"#c0c0c0\"\nred = \"#2a2a2a\"",
    ),
    (
        "everforest",
        "mode = \"dark\"\naccent = \"#7fbbb3\"\nselection = \"#3d484d\"\nbackground = \"#2d353b\"\ndark_background = \"#21272c\"\nlighter_background = \"#343f44\"\nforeground = \"#d3c6aa\"\ndark_foreground = \"#4f585e\"\nred = \"#e67e80\"",
    ),
    (
        "miasma",
        "mode = \"dark\"\naccent = \"#78824b\"\nselection = \"#383838\"\nbackground = \"#222222\"\ndark_background = \"#191919\"\nlighter_background = \"#2c2c2c\"\nforeground = \"#c2c2b0\"\ndark_foreground = \"#555555\"\nred = \"#685742\"",
    ),
    (
        "solitude",
        "mode = \"dark\"\naccent = \"#798186\"\nselection = \"#343d41\"\nbackground = \"#101315\"\ndark_background = \"#0c0e10\"\nlighter_background = \"#101315\"\nforeground = \"#cacccc\"\ndark_foreground = \"#4b4e55\"\nred = \"#565d60\"",
    ),
    (
        "catppuccin-latte",
        "mode = \"light\"\naccent = \"#1e66f5\"\nselection = \"#ccd0da\"\nbackground = \"#eff1f5\"\ndark_background = \"#e3e4e8\"\nlighter_background = \"#dce0e8\"\nforeground = \"#4c4f69\"\ndark_foreground = \"#9ca0b0\"\nred = \"#d20f39\"",
    ),
    (
        "kanagawa",
        "mode = \"dark\"\naccent = \"#dcd7ba\"\nselection = \"#363646\"\nbackground = \"#1f1f28\"\ndark_background = \"#17171e\"\nlighter_background = \"#223249\"\nforeground = \"#dcd7ba\"\ndark_foreground = \"#727169\"\nred = \"#c34043\"",
    ),
    (
        "vantablack",
        "mode = \"dark\"\naccent = \"#8d8d8d\"\nselection = \"#1a1a1a\"\nbackground = \"#000000\"\ndark_background = \"#090909\"\nlighter_background = \"#1a1a1a\"\nforeground = \"#ffffff\"\ndark_foreground = \"#505050\"\nred = \"#a4a4a4\"",
    ),
];

/// Black or white, whichever reads better on the accent: the Send arrow and
/// the Queue label, as the desktop and phone draw them.
fn ink(accent: u32) -> u32 {
    if contrast(accent, 0) >= contrast(accent, 0x00ff_ffff) {
        0
    } else {
        0x00ff_ffff
    }
}

/// Every pairing the clients draw, as `(name, ratio, minimum)`.
fn pairings(p: &Palette) -> Vec<(String, f64, f64)> {
    let mut out = Vec::new();
    for (ground, bg) in [
        ("canvas", p.background),
        ("rail", p.rail),
        ("surface", p.surface),
    ] {
        for (name, fg, min) in [
            ("text", p.text, 4.5),
            ("muted", p.muted, 4.5),
            ("error", p.error, 4.5),
            ("accent", p.accent, 3.0),
        ] {
            out.push((format!("{name} on {ground}"), contrast(fg, bg), min));
        }
    }
    out.push((
        "Send arrow on accent".into(),
        contrast(ink(p.accent), p.accent),
        4.5,
    ));
    out
}

fn assert_legible(name: &str, p: &Palette) {
    for (pair, ratio, min) in pairings(p) {
        assert!(
            ratio >= min,
            "{name}: {pair} is {ratio:.2}:1, below {min}:1"
        );
    }
}

#[test]
fn pure_black_is_the_default_with_white_text_and_a_pink_send_button() {
    assert_eq!(crate::Settings::default().theme, "black");
    let p = palette("black");
    assert_eq!(
        (p.background, p.text, p.accent),
        (0, 0x00ff_ffff, 0x00f2_2980)
    );
    assert_eq!(ink(p.accent), 0, "the Send arrow is black on pink");
    assert!((contrast(0, p.accent) - 5.40).abs() < 0.01);
    assert!((contrast(p.muted, p.background) - 10.02).abs() < 0.01);
}

#[test]
fn built_in_themes_pass_unchanged() {
    for (name, p) in [("black", BLACK), ("dark", DARK), ("light", LIGHT)] {
        assert_legible(name, &p);
        assert_eq!(legible(p), p, "{name} needed lifting");
        assert_eq!(palette(name), p);
    }
}

/// Hue in degrees, 0 to 360, with red at 0.
fn hue(rgb: u32) -> f64 {
    let [_, r, g, b] = rgb.to_be_bytes().map(f64::from);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let span = (max - min).max(1.);
    let h = if (max - r).abs() < f64::EPSILON {
        60. * (g - b) / span
    } else if (max - g).abs() < f64::EPSILON {
        60. * (2. + (b - r) / span)
    } else {
        60. * (4. + (r - g) / span)
    };
    h.rem_euclid(360.)
}

/// Degrees between two hues, the short way round.
fn apart(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.);
    d.min(360. - d)
}

#[test]
fn failures_are_red_in_every_built_in_theme() {
    for p in [BLACK, DARK, LIGHT] {
        assert!(apart(hue(p.error), 0.) <= 15., "{:06x} is not red", p.error);
        assert!(
            apart(hue(p.error), hue(p.accent)) >= 20.,
            "{:06x} is too close to the accent",
            p.error
        );
    }
}

#[test]
fn system_keeps_omarchy_surfaces_and_lifts_only_what_falls_short() {
    let mut lifted = 0;
    for (name, source) in OMARCHY {
        let raw = parse(source);
        let p = legible(raw);
        assert_legible(name, &p);
        assert_eq!(
            (p.background, p.rail, p.surface, p.line),
            (raw.background, raw.rail, raw.surface, raw.line),
            "{name} changed a surface"
        );
        for (field, before, after) in [
            ("text", raw.text, p.text),
            ("muted", raw.muted, p.muted),
            ("error", raw.error, p.error),
            ("accent", raw.accent, p.accent),
        ] {
            if pairings(&raw)
                .iter()
                .filter(|(pair, ..)| pair.starts_with(field))
                .all(|(_, ratio, min)| ratio >= min)
            {
                assert_eq!(before, after, "{name} {field} passed but moved");
            } else {
                lifted += 1;
            }
        }
    }
    assert!(lifted >= 7, "the fixtures stopped exercising the lift");
}

#[test]
fn installed_omarchy_themes_are_legible() -> std::io::Result<()> {
    let Ok(dir) = std::fs::read_dir("/usr/share/omarchy/themes") else {
        return Ok(());
    };
    for entry in dir.take(256) {
        let path = entry?.path().join("colors.toml");
        if let Ok(source) = std::fs::read_to_string(&path) {
            assert_legible(&path.display().to_string(), &legible(parse(&source)));
        }
    }
    Ok(())
}

#[test]
fn the_terminal_accent_reads_as_text() {
    let raw = parse(
        OMARCHY
            .iter()
            .find(|(n, _)| *n == "miasma")
            .map_or("", |(_, s)| *s),
    );
    let p = legible(raw);
    assert!(
        contrast(p.accent, p.background) < 4.5,
        "fixture no longer dim"
    );
    let terminal = Palette {
        accent: lift(p.accent, p.text, &[p.background], 4.5),
        ..p
    };
    assert!(contrast(terminal.accent, terminal.background) >= 4.5);
    assert_eq!(super::terminal_palette("black").accent, 0x00f2_2980);
}

#[test]
fn lift_stops_at_the_first_passing_step() {
    assert_eq!(lift(0x0080_8080, 0x00ff_ffff, &[0], 4.5), 0x0080_8080);
    let lifted = lift(0x0033_3333, 0x00ff_ffff, &[0], 4.5);
    assert!(contrast(lifted, 0) >= 4.5);
    let [_, r, ..] = lifted.to_be_bytes();
    assert!(r < 0x80, "moved further than needed: {lifted:06x}");
    assert_eq!(lift(0x0033_3333, 0x0044_4444, &[0], 21.), 0x0044_4444);
}
