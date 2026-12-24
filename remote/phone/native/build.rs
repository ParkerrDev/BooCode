//! Compiles the `UIKit` controls for the iPhone. Other builds have none.
use std::{env, error::Error};

const FILES: [&str; 6] = ["bridge", "bars", "fields", "lift", "lists", "stage"];

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=src");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("ios") {
        return Ok(());
    }
    cc::Build::new()
        .files(FILES.map(|name| format!("src/{name}.m")))
        .flag("-fobjc-arc")
        .flag("-Wall")
        .flag("-Wextra")
        .flag("-Wno-unused-parameter")
        .try_compile("boocode_native")?;
    // The controls' classes are reached by name only from Objective-C.
    println!("cargo:rustc-link-lib=framework=UIKit");
    println!("cargo:rustc-link-lib=framework=QuartzCore");
    Ok(())
}
