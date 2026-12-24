use crate::Studio;
use rune::{FontSmoothing, Runtime};

#[cfg(target_os = "macos")]
pub const FAMILIES: (&str, &str) = ("System Font", "ui-monospace");

#[cfg(not(target_os = "macos"))]
pub const FAMILIES: (&str, &str) = ("Inter", "Liberation Mono");

/// What a window sets its text in: Inter where it is installed, otherwise the
/// system's own sans, as T3 Code does. The built-in Inter stands behind both.
fn sans() -> String {
    let built_in = FAMILIES.0;
    if cfg!(target_os = "macos") {
        return built_in.to_owned();
    }
    match omarchycode::system_sans() {
        Some(font) => format!(
            "\"Inter Variable\", \"{}\", {built_in}",
            font.replace('"', "")
        ),
        None => built_in.to_owned(),
    }
}

#[cfg(not(target_os = "macos"))]
pub const FONTS: &[&[u8]] = &[include_bytes!("../assets/InterVariable.ttf")];

#[cfg(target_os = "macos")]
pub const FONTS: &[&[u8]] = &[];

pub const SMOOTHING: FontSmoothing = if cfg!(target_os = "macos") {
    FontSmoothing::On
} else {
    // Chromium's text on Linux, so BooCode's type matches the web app's.
    FontSmoothing::WindfoilChromium
};

/// The families a theme sets. A theme that follows the desktop takes its
/// monospace font for everything, as T3 Code's Omarchy theme does.
pub fn families(theme: &str) -> (String, String) {
    let font = matches!(theme, "system" | "vetro")
        .then(omarchycode::desktop_font)
        .flatten()
        .filter(|_| cfg!(target_os = "linux"));
    match font {
        Some(font) => (format!("{font}, {}", sans()), font),
        None => (sans(), FAMILIES.1.to_owned()),
    }
}

pub fn configure(runtime: &mut Runtime<Studio>) {
    runtime.set_font_families(FAMILIES.0, FAMILIES.1);
    runtime.set_font_smoothing(SMOOTHING);
}
