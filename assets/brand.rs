use rune::{Color, El, icon};
pub fn brand(size: f32, accent: Color) -> El {
    const LOGO: &str = include_str!("icon.svg");
    static MARK: std::sync::LazyLock<Option<rune::OwnedIcon>> = std::sync::LazyLock::new(|| {
        let fill = LOGO.split_once("fill=\"")?.1.split_once('"')?.0;
        let mask = LOGO.replacen(fill, "currentColor", 1);
        rune::Icon::from_restricted_svg("OmarchyCode", &mask).ok()
    });
    static ORIGINAL: rune::Icon = rune::Icon::svg("OmarchyCode", LOGO);
    if let Some(mark) = MARK.as_ref() {
        icon(mark, size).color(accent)
    } else {
        icon(&ORIGINAL, size)
    }
}
