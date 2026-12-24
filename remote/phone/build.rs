//! Adds the camera page to the iPhone app. Other builds have no camera.
use std::{env, error::Error};

const SCANNER: &str = "src/scanner.m";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={SCANNER}");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("ios") {
        return Ok(());
    }
    let objects = cc::Build::new()
        .file(SCANNER)
        .flag("-fobjc-arc")
        .flag("-Wall")
        .flag("-Wextra")
        .flag("-Wno-unused-parameter")
        .try_compile_intermediates()?;
    // As an object it is linked whole. Nothing in Rust names it, so a library
    // would be left out.
    for object in objects {
        println!("cargo:rustc-link-arg-bins={}", object.display());
    }
    for framework in ["AVFoundation", "QuartzCore", "UIKit"] {
        println!("cargo:rustc-link-arg-bins=-framework");
        println!("cargo:rustc-link-arg-bins={framework}");
    }
    Ok(())
}
