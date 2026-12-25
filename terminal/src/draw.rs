//! The canvas every part draws on, its colors, and the places that react to
//! the mouse. Only cells that changed are written to the terminal.
mod area;
mod canvas;
mod icon;
mod look;
mod meter;
mod paint;
#[cfg(test)]
mod tests;

pub use area::{Area, Ink};
#[cfg(test)]
pub(crate) use canvas::Cell;
pub use canvas::{Canvas, columns};
pub use icon::{Icon, brand};
pub use look::{Look, spinner};
pub use meter::{bar, percent};
