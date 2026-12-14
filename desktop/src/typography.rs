use crate::Studio;
use rune::{FontSmoothing, Runtime};

#[cfg(target_os = "macos")]
pub const FAMILIES: (&str, &str) = ("System Font", "ui-monospace");

#[cfg(not(target_os = "macos"))]
pub const FAMILIES: (&str, &str) = ("Inter", "Liberation Mono");

#[cfg(not(target_os = "macos"))]
pub const FONTS: &[&[u8]] = &[include_bytes!("../assets/InterVariable.ttf")];

#[cfg(target_os = "macos")]
pub const FONTS: &[&[u8]] = &[];

pub const SMOOTHING: FontSmoothing = if cfg!(target_os = "macos") {
    FontSmoothing::On
} else {
    FontSmoothing::Off
};

pub fn configure(runtime: &mut Runtime<Studio>) {
    runtime.set_font_families(FAMILIES.0, FAMILIES.1);
    runtime.set_font_smoothing(SMOOTHING);
}
