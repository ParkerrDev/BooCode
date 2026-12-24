//! Small checks: local commands, prompt bodies, image signatures and the
//! theme palette reader.

use crate::cases::{Rule, compose, malformed, sample};
use omarchycode::Palette;
use std::{fs, path::PathBuf};

#[path = "../../src/attachment_type.rs"]
mod attachment_type;

type Inputs = Vec<Vec<Vec<u8>>>;

/// The environment variable that names the private state folder the
/// palette cases write their theme files to.
pub const STATE: &str = "KERN_CORE_STATE";

fn yes_no(value: bool) -> Vec<u8> {
    if value {
        b"yes".to_vec()
    } else {
        b"no".to_vec()
    }
}

/// `send_grace::local_prompt`.
fn local_prompt(fields: &[&str]) -> Option<Vec<u8>> {
    Some(yes_no(omarchycode::local_prompt(fields.first()?)))
}

/// `store::validate`: `ok`, or the error it reports.
fn body_valid(fields: &[&str]) -> Option<Vec<u8>> {
    Some(match omarchycode::validate_body(fields.first()?) {
        Ok(()) => b"ok".to_vec(),
        Err(error) => error.to_string().into_bytes(),
    })
}

/// `attachment_type::image_type` over raw bytes.
fn image_type(fields: &[&[u8]]) -> Option<Vec<u8>> {
    attachment_type::image_type(fields.first()?).map(|kind| kind.as_bytes().to_vec())
}

fn colors(p: &Palette) -> Vec<u8> {
    let list = [
        p.background,
        p.rail,
        p.surface,
        p.text,
        p.muted,
        p.line,
        p.accent,
        p.error,
    ];
    let words: Vec<String> = list.iter().map(|c| format!("{c:06x}")).collect();
    words.join(" ").into_bytes()
}

/// `appearance::palette`: the choice, then the bytes of the theme file.
fn palette(fields: &[&[u8]]) -> Option<Vec<u8>> {
    let choice = std::str::from_utf8(fields.first()?).ok()?;
    let state = PathBuf::from(std::env::var_os(STATE)?);
    let dir = state.join("omarchy/current/theme");
    fs::create_dir_all(&dir).ok()?;
    fs::write(dir.join("colors.toml"), fields.get(1)?).ok()?;
    Some(colors(&omarchycode::palette(choice)))
}

const COMMANDS: [&str; 22] = [
    "/brain",
    "/github",
    "/brain on",
    "  /github pr",
    "\u{3000}/brain",
    "\u{a0}/brain\u{a0}x",
    "\u{85}/github",
    "\u{200b}/brain",
    "/brainx",
    "/Brain",
    "/brain/",
    "x /brain",
    "",
    "   ",
    "/",
    "brain",
    "/github\n",
    "/github\r\nmore",
    "/brain\u{2028}",
    "/brain\u{180e}",
    "/b rain",
    "\t/brain\t",
];

const COMMAND_PIECES: [&str; 12] = [
    "/brain", "/github", " ", "\u{3000}", "\u{a0}", "\n", "x", "/", "\u{200b}", "\u{85}", "b", "\t",
];

fn command_inputs() -> Inputs {
    let mut list: Vec<Vec<u8>> = COMMANDS.iter().map(|s| s.as_bytes().to_vec()).collect();
    list.push(format!("{}/brain", " ".repeat(70_000)).into_bytes());
    list.extend(malformed());
    list.extend(compose(0x5eed_0007, 800, 4, &COMMAND_PIECES));
    list.into_iter().map(|f| vec![f]).collect()
}

fn body_inputs() -> Inputs {
    let mut list: Vec<Vec<u8>> = [
        "",
        " ",
        "\u{3000}",
        "\u{85}",
        "\u{1680}",
        "\u{180e}",
        "\u{200b}",
        "\u{feff}",
        "a",
        "a\0",
        "\0",
        " \0 ",
        "\n\t",
        "x\u{2029}",
    ]
    .iter()
    .map(|s| s.as_bytes().to_vec())
    .collect();
    for n in [131_071, 131_072, 131_073] {
        list.push("a".repeat(n).into_bytes());
        list.push(format!("{}\u{e9}", "a".repeat(n.saturating_sub(2))).into_bytes());
        list.push(format!("{}\0", "a".repeat(n.saturating_sub(1))).into_bytes());
    }
    list.push(" ".repeat(131_072).into_bytes());
    list.extend(malformed());
    list.extend(sample(0x5eed_0008, 300, 6, b" \0a\t"));
    list.into_iter().map(|f| vec![f]).collect()
}

const SIGNATURES: [&[u8]; 24] = [
    b"\x89PNG\r\n\x1a\n",
    b"\xff\xd8\xff",
    b"GIF87a",
    b"GIF89a",
    b"RIFF\0\0\0\0WEBP",
    b"\0\0\0\x18ftypheic",
    b"\0\0\0\x18ftypheix",
    b"\0\0\0\x18ftyphevc",
    b"\0\0\0\x18ftyphevx",
    b"\0\0\0\x18ftypmif1",
    b"\0\0\0\x18ftypmsf1",
    b"\0\0\0\x18ftypavif",
    b"\0\0\0\x18ftypavis",
    b"\0\0\0\x18ftypisom",
    b"\0\0\0\x18ftypHEIC",
    b"RIFF\0\0\0\0WEBQ",
    b"RIFX\0\0\0\0WEBP",
    b"GIF88a",
    b"\x89PNG\r\n\x1a",
    b"\xff\xd8",
    b"\xff\xd8\xfe",
    b"",
    b"\0",
    b"ftypheic",
];

fn image_inputs() -> Inputs {
    let mut list: Vec<Vec<u8>> = Vec::new();
    for sig in SIGNATURES {
        for cut in 0..=sig.len() {
            list.push(sig.get(..cut).unwrap_or_default().to_vec());
        }
        list.push([sig, b"tail data".as_slice()].concat());
        list.push([b"x".as_slice(), sig].concat());
    }
    // An 11-byte brand cut short, then a case whose length byte would
    // finish it ("c" is 99): a rule that reads past its field sees heic.
    list.push(b"\0\0\0\x18ftyphei".to_vec());
    list.push(vec![b'x'; 99]);
    let pieces: Vec<&str> = [
        "\u{89}", "PNG", "\r\n", "GIF8", "9a", "RIFF", "WEBP", "ftyp", "heic", "avif", "\0\0", "x",
    ]
    .to_vec();
    list.extend(compose(0x5eed_0009, 600, 5, &pieces));
    list.extend(malformed());
    list.into_iter().map(|f| vec![f]).collect()
}

const THEMES: [&str; 42] = [
    "",
    "mode = light",
    "mode=\"light\"",
    "mode = 'light'",
    "  mode  =  light  ",
    "mode = Light",
    "mode = light extra",
    "mode = \"\"light''",
    "mode = \"light",
    "mode\u{3000}= light\u{a0}",
    "Mode = light",
    "mode = light = dark",
    "x = 1\nmode = light\n",
    "background = \"#1a1b26\"",
    "background = #abc",
    "background = '#ABC'",
    "background=#12345",
    "background=#1234567",
    "background=#ggg",
    "background = \"#123456\" # note",
    "background = \"#123456\"x",
    "background=\t#123456",
    "background = # 123456",
    "background = \"\"#fff\"\"",
    "background = \"#fff'",
    "background\u{a0}= #fff",
    "background = \u{a0}#fff",
    "background = #fff\nbackground = #000",
    "background = #fff\r\n",
    "background = #fff\r",
    "background = #fff\r\rx",
    "[colors]\nbackground = \"#ff0000\"\nforeground = \"#00ff00\"",
    "foreground=#010203\naccent=#040506\nred=#070809\ndark_background=#0a0b0c",
    "lighter_background=#0d0e0f\ndark_foreground=#101112\nselection=#131415",
    "mode = light\nselection = #fff",
    "Background = #fff",
    "background = #fff\u{b}x",
    "background = #fff\u{c}x",
    "background = #f\u{e9}f",
    "accent = #-12",
    "  accent = #123456",
    "\u{3000}red\t= #fff",
];

const THEME_PIECES: [&str; 22] = [
    "mode",
    "=",
    " ",
    "light",
    "\"",
    "'",
    "#",
    "fff",
    "a1b2c3",
    "background",
    "foreground",
    "red",
    "\n",
    "\r\n",
    "\t",
    "selection",
    "\u{a0}",
    "x",
    "accent",
    "\u{3000}",
    "\r",
    "dark",
];

fn theme_limits() -> Vec<Vec<u8>> {
    let mut list = Vec::new();
    for lines in [510, 511, 512, 513] {
        let filler = "x = 1\n".repeat(lines);
        list.push(format!("{filler}mode = light\n").into_bytes());
        list.push(format!("{filler}accent = #123456\n").into_bytes());
        list.push(format!("{}accent = #123456\n", "\n".repeat(lines)).into_bytes());
    }
    let fill = |n: usize| "#".repeat(n);
    for n in 65_532_usize..=65_537 {
        list.push(format!("{}\naccent = #123456", fill(n.saturating_sub(1))).into_bytes());
        list.push(format!("accent = #123456\n{}\u{e9}", fill(n.saturating_sub(18))).into_bytes());
        list.push(
            format!("accent = #123456\n{}\u{1f980}", fill(n.saturating_sub(18))).into_bytes(),
        );
    }
    list.push(b"accent = #123456\n\xff".to_vec());
    list.push(b"\xc3accent = #123456".to_vec());
    list
}

fn palette_inputs() -> Inputs {
    let mut themes: Vec<Vec<u8>> = THEMES.iter().map(|s| s.as_bytes().to_vec()).collect();
    themes.extend(theme_limits());
    themes.extend(malformed());
    themes.extend(compose(0x5eed_000a, 1200, 8, &THEME_PIECES));
    let mut out = Vec::new();
    for choice in ["black", "light", "dark", "Dark", ""] {
        for theme in ["mode = light", "", "accent = #123456"] {
            out.push(vec![choice.as_bytes().to_vec(), theme.as_bytes().to_vec()]);
        }
    }
    for theme in themes {
        out.push(vec![b"system".to_vec(), theme]);
    }
    out
}

/// Every small check with its inputs.
#[must_use]
pub fn pieces() -> Vec<(Rule, Inputs)> {
    vec![
        (
            Rule::text("local_prompt", 1, local_prompt),
            command_inputs(),
        ),
        (Rule::text("body_valid", 1, body_valid), body_inputs()),
        (Rule::bytes("image_type", 1, image_type), image_inputs()),
        (Rule::bytes("palette", 2, palette), palette_inputs()),
    ]
}
