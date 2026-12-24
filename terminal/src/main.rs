//! BooCode in a terminal. It uses the same store as the desktop app, so a
//! conversation can move between the two.
//!
//! `app` holds the state and does the work, `draw` is the canvas, and every
//! other module draws one part of the screen and turns keys into `Act`s.

mod act;
mod app;
mod aside;
mod draw;
mod model;
mod over;
mod pages;
mod rail;
mod samples;
#[cfg(test)]
mod shots;
mod stream;
mod write;

use std::io::Write as _;

fn main() -> std::process::ExitCode {
    // The same component as the command it belongs to.
    omarchycode::incidents::watch_panics("cli");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Err(error) = app::run(&args) else {
        return std::process::ExitCode::SUCCESS;
    };
    let _gone = writeln!(std::io::stderr(), "Error: {error:#}");
    let newer = matches!(
        error.downcast_ref::<omarchycode::Error>(),
        Some(omarchycode::Error::Incompatible)
    );
    std::process::ExitCode::from(if newer {
        omarchycode::INCOMPATIBLE_EXIT
    } else {
        1
    })
}
