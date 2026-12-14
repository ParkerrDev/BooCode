use rune::{Color, El, Pixels, el, row};
use std::sync::OnceLock;

/// Every picture below is this many pixels tall.
/// They come from `assets/brain/build.py`, which prints their sizes.
const ROWS: f32 = 146.;
/// How far down the mark the middle of its letters sits, as a share of its height.
const LINE: f32 = 0.413;

fn picture(height: f32, pixels: &Pixels, width: f32) -> El {
    el().w(height * width / ROWS).h(height).pixels(pixels)
}

/// The P3 Code brain, `height` points tall. With `name`, P3 is written across
/// the brain and Code follows it in that color, as one line of type. Without
/// it the brain stands alone, for places that spell the name out themselves.
pub fn brand(height: f32, name: Option<Color>) -> El {
    static MARK: OnceLock<Pixels> = OnceLock::new();
    static CODE: OnceLock<Pixels> = OnceLock::new();
    static PLAIN: OnceLock<Pixels> = OnceLock::new();
    let Some(color) = name else {
        let plain = PLAIN.get_or_init(|| {
            Pixels::from_rgba(176, 146, include_bytes!("brain/plain.rgba").to_vec())
        });
        return picture(height, plain, 176.).label_static("P3 Code");
    };
    let mark = MARK
        .get_or_init(|| Pixels::from_rgba(176, 146, include_bytes!("brain/mark.rgba").to_vec()));
    let code = CODE
        .get_or_init(|| Pixels::from_rgba(183, 146, include_bytes!("brain/code.rgba").to_vec()));
    // The stem hangs below the line of type. Padding above by the same amount
    // puts the letters, not the picture's box, at the middle of the row.
    row()
        .pt(height * (1. - 2. * LINE))
        .label_static("P3 Code")
        .child(picture(height, mark, 176.))
        .child(picture(height, code, 183.).pixels_tint(color))
}
