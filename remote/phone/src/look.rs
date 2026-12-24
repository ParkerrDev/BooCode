//! Light, dark or as the phone has it, kept between launches.
use crate::aside::Look;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

fn file() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|_| cfg!(target_os = "ios"))?;
    Some(Path::new(&home).join("Library/Application Support/P3 Code/look.json"))
}

pub fn load() -> Look {
    file()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|body| serde_json::from_slice(&body).ok())
        .unwrap_or_default()
}

pub fn save(look: Look) -> Result<()> {
    let Some(path) = file() else { return Ok(()) };
    std::fs::create_dir_all(path.parent().context("No folder")?)?;
    std::fs::write(path, serde_json::to_vec(&look)?)?;
    Ok(())
}
