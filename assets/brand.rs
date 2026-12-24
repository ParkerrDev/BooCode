use rune::{Color, El, Pixels, TextStyle, el, row, text};
use std::sync::OnceLock;

/// The same mark appears in the sidebar and on the phone. The wordmark follows
/// the active theme and uses the interface font on both platforms.
pub fn brand(height: f32, name: Option<Color>) -> El {
    static BOO: OnceLock<Pixels> = OnceLock::new();
    let pixels =
        BOO.get_or_init(|| Pixels::from_rgba(192, 192, include_bytes!("boo.rgba").to_vec()));
    let mark = el().w(height).h(height).pixels(pixels);
    let Some(color) = name else {
        return mark.label_static("BooCode");
    };
    row()
        .center_y()
        .gap(6.)
        .label_static("BooCode")
        .child(mark)
        .child(
            text("BooCode")
                .font(TextStyle::new(height / 2., 600.))
                .color(color),
        )
}
