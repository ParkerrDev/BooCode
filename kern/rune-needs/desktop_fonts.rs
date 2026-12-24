//! Re-measure the desktop reference alphabet with the locked Rune text system.
#![forbid(unsafe_code)]
use rune_core::tok::TextStyle;
use rune_text::TextSystem;
use std::io::{self, Write};

const FONTS: &[&[u8]] = &[
    include_bytes!(concat!(env!("RUNE_ASSETS"), "/Inter-Regular.ttf")),
    include_bytes!(concat!(env!("RUNE_ASSETS"), "/Inter-Medium.ttf")),
    include_bytes!(concat!(env!("RUNE_ASSETS"), "/Inter-SemiBold.ttf")),
    include_bytes!(env!("RUNE_MONO")),
];

fn widths(system: &mut TextSystem, style: TextStyle, out: &mut impl Write) -> io::Result<()> {
    let chars = (' '..='~').chain(['’', '…', '·', '\u{2014}']);
    let mut emit = |text: &str| {
        let run = system.layout_rich(text, &[], style, 1.0, None);
        out.write_all(&run.full_width().to_le_bytes())
    };
    let mut text = String::with_capacity(8);
    for a in chars.clone().take(99) {
        text.clear();
        text.push(a);
        emit(&text)?;
    }
    for a in chars.clone().take(99) {
        for b in chars.clone().take(99) {
            text.clear();
            text.push(a);
            text.push(b);
            emit(&text)?;
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    rune_text::set_system_fonts(false);
    let mut system = TextSystem::new(FONTS, ("Inter", "Liberation Mono"));
    let mut out = io::BufWriter::new(io::stdout().lock());
    for style in [
        TextStyle::new(12., 400.),
        TextStyle::new(14., 400.),
        TextStyle::new(14., 500.),
        TextStyle::new(20. * 0.49, 700.),
        TextStyle::new(14., 600.),
        TextStyle::new(13., 400.).mono(),
        TextStyle::new(12., 400.).mono(),
        TextStyle::new(14., 670.),
        TextStyle::new(14. * 0.9, 400.).mono(),
        TextStyle::new(27., 560.),
        TextStyle::new(26., 620.),
    ] {
        widths(&mut system, style, &mut out)?;
    }
    out.flush()
}
