//! Reference palettes for the Kern port of the desktop's themes
//! (`kern/desktop`): the built-in palettes, and the palette
//! `omarchycode::palette` reads from an Omarchy theme file for theme files
//! that try each rule of its parser.
//!
//! `P3_KERN_REFERENCE=DIR cargo test -p omarchycode-desktop kern_themes -- --ignored`
//! writes `DIR/themes.kn`. The parser finds the theme file under
//! `XDG_STATE_HOME`, so each file's palette is read by a child run of this
//! test binary with that variable set, in a temporary folder.

use anyhow::{Context, Result, bail};
use std::fmt::Write as _;
use std::path::Path;

/// A theme file: what it tries, then its bytes as a head, a comment line of
/// `pad` bytes counting its newline (none at 0), `lines` empty lines, a tail
/// and one raw byte (none at -1).
struct Source {
    about: &'static str,
    head: &'static str,
    pad: usize,
    lines: usize,
    tail: &'static str,
    raw: i16,
}

const fn text(about: &'static str, head: &'static str) -> Source {
    Source {
        about,
        head,
        pad: 0,
        lines: 0,
        tail: "",
        raw: -1,
    }
}

const SAMPLE: &str = "accent = \"#7aa2f7\"\ncursor = \"#c0caf5\"\nforeground = \"#a9b1d6\"\n\
background = \"#1a1b26\"\nselection_foreground = \"#c0caf5\"\nselection_background = \"#7aa2f7\"\n\
dark_background = \"#16161e\"\nlighter_background = \"#24283b\"\ndark_foreground = \"#565f89\"\n\
selection = \"#33467c\"\nred = \"#f7768e\"\ncolor0 = \"#15161e\"\n";

/// The first line of the files that reach the parser's limits: 19 bytes.
const ACCENT: &str = "accent = \"#111111\"\n";

const SOURCES: [Source; 20] = [
    text("every key the desktop reads, in double quotes", SAMPLE),
    text("light mode, single quotes, three digit colors", "mode = 'light'\naccent = '#2a6'\nforeground='#123'\n"),
    text("light mode unquoted, comments after values", "mode = light # day\nbackground = #fafafa # paper\n"),
    text("the mode is case sensitive", "mode = \"Light\"\naccent = \"#ff0000\"\n"),
    text("the mode keeps spaces inside its quotes", "mode = \" light \"\naccent = \"#00ff00\"\n"),
    text(
        "values without a hash, of 8, 5 or 0 digits, with a bad digit, and an unread key",
        "accent = ff0000\nbackground = \"#11223344\"\nforeground = \"#12345\"\nred = \"#12345g\"\nselection =\nselection = \"\"\nmuted = \"#abcdef\"\n",
    ),
    text("the last of a repeated key wins, keys trim spaces and tabs", "accent = \"#010203\"\n\t accent \t= \"#040506\"\n"),
    text("crlf line endings", "mode = \"light\"\r\naccent = \"#0a0b0c\"\r\n"),
    text("a no-break space around a key", "\u{a0}accent\u{a0}= \"#0d0e0f\"\n"),
    text("stacked quotes and a second equals sign", "accent = \"\"#a1b2c3\"\" = x\nbackground==#000\n"),
    text("a lone carriage return ends the value but not the line", "accent = \"#1a2b3c\"\rbackground = \"#000000\"\n"),
    text("a vertical tab trims a key but stays in a value", "\u{b}accent\u{b}= \"#0f0f0f\"\u{b}\n"),
    text("lines without an equals sign and an empty key", "accent\n= \"#123456\"\naccent \"#654321\"\n"),
    text("upper case digits", "accent = \"#ABCDEF\"\nbackground = \"#AbC\"\n"),
    text("an empty file", ""),
    Source {
        about: "lines past the 512th are not read",
        head: ACCENT,
        pad: 0,
        lines: 510,
        tail: "background = \"#222222\"\nforeground = \"#333333\"\n",
        raw: -1,
    },
    Source {
        about: "a mode past the 512th line is not read",
        head: "",
        pad: 0,
        lines: 512,
        tail: "mode = \"light\"\n",
        raw: -1,
    },
    Source {
        about: "bytes past 64 KiB are not read",
        head: ACCENT,
        pad: 70_000,
        lines: 0,
        tail: "background = \"#222222\"\n",
        raw: -1,
    },
    Source {
        about: "a cut at 64 KiB through a character makes the file unreadable",
        head: ACCENT,
        pad: 65_516,
        lines: 0,
        tail: "\u{e9}\nbackground = \"#222222\"\n",
        raw: -1,
    },
    Source {
        about: "a byte that is not UTF-8 makes the file unreadable",
        head: ACCENT,
        pad: 0,
        lines: 0,
        tail: "",
        raw: 255,
    },
];

fn bytes(s: &Source) -> Result<Vec<u8>> {
    let mut out = s.head.as_bytes().to_vec();
    if s.pad > 0 {
        out.extend(std::iter::repeat_n(b'#', s.pad.checked_sub(1).context("pad")?));
        out.push(b'\n');
    }
    out.extend(std::iter::repeat_n(b'\n', s.lines));
    out.extend_from_slice(s.tail.as_bytes());
    if let Ok(b) = u8::try_from(s.raw) {
        out.push(b);
    }
    Ok(out)
}

fn row(p: &omarchycode::Palette) -> String {
    format!(
        "{} {} {} {} {} {} {} {}",
        p.background, p.rail, p.surface, p.text, p.muted, p.line, p.accent, p.error
    )
}

fn cell(text: &str) -> Result<String> {
    Ok(serde_json::to_string(text)?)
}

/// The palette a child run of this binary reads with `XDG_STATE_HOME` at
/// `state`, as the row it writes to `answer`.
fn child_palette(state: &Path, answer: &Path) -> Result<String> {
    let done = std::process::Command::new(std::env::current_exe()?)
        .args(["--ignored", "--exact", "samples::kern_themes::kern_theme_child"])
        .args(["--test-threads", "1", "-q"])
        .env("XDG_STATE_HOME", state)
        .env("P3_KERN_THEME_OUT", answer)
        .output()?;
    if !done.status.success() {
        bail!("the theme child failed: {}", String::from_utf8_lossy(&done.stderr));
    }
    let row = std::fs::read_to_string(answer)?;
    std::fs::remove_file(answer)?;
    Ok(row)
}

#[test]
#[ignore = "run by kern_themes with XDG_STATE_HOME and P3_KERN_THEME_OUT set"]
fn kern_theme_child() -> Result<()> {
    let Some(answer) = std::env::var_os("P3_KERN_THEME_OUT") else {
        return Ok(());
    };
    std::fs::write(answer, row(&omarchycode::palette("omarchy")))?;
    Ok(())
}

#[test]
#[ignore = "writes the kern/desktop theme reference; set P3_KERN_REFERENCE"]
fn kern_themes() -> Result<()> {
    let dir = std::env::var_os("P3_KERN_REFERENCE").context("Set P3_KERN_REFERENCE")?;
    let state = tempfile::tempdir()?;
    let file = state.path().join("omarchy/current/theme/colors.toml");
    std::fs::create_dir_all(file.parent().context("no theme folder")?)?;
    let answer = state.path().join("palette");
    let mut out = String::from(
        "# Palettes frozen from omarchycode::palette by desktop/src/samples/kern_themes.rs.\n\
         # A theme file is its head, a comment line of pad bytes counting its newline\n\
         # (none at 0), lines empty lines, its tail and one raw byte (none at -1).\n\n\
         table builtin {\n  choice background rail surface text muted line accent error\n",
    );
    for choice in ["black", "light", "dark"] {
        writeln!(out, "  {} {}", cell(choice)?, row(&omarchycode::palette(choice)))?;
    }
    out.push_str(
        "}\n\ntable themes {\n  about head pad lines tail raw background rail surface text muted line accent error\n",
    );
    for s in &SOURCES {
        let body = bytes(s)?;
        if s.pad == 65_516 && body.get(65_535) != Some(&0xc3) {
            bail!("the cut no longer falls inside a character");
        }
        std::fs::write(&file, body)?;
        let p = child_palette(state.path(), &answer)?;
        let (about, head, tail) = (cell(s.about)?, cell(s.head)?, cell(s.tail)?);
        writeln!(out, "  {about} {head} {} {} {tail} {} {p}", s.pad, s.lines, s.raw)?;
    }
    out.push_str("}\n");
    std::fs::write(Path::new(&dir).join("themes.kn"), out)?;
    Ok(())
}
