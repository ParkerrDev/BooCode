//! The computer this phone is paired with, kept in the iPhone's Keychain.
//! These calls may wait on the system, so they run off the interface thread.
use crate::home::Home;
use anyhow::{Context, Result};
use rune::credentials::Credentials;

const SERVICE: &str = "dev.parkerr.boocode.computer";
const ACCOUNT: &str = "computer";

/// Anywhere but on a phone, nothing is kept.
fn store() -> Credentials {
    if cfg!(target_os = "ios") {
        Credentials::system()
    } else {
        Credentials::memory()
    }
}

pub fn save(home: &Home) -> Result<()> {
    store()
        .write(SERVICE, ACCOUNT, home.encode().as_bytes())
        .ok()
        .context("This phone could not remember the computer")
}

pub fn load() -> Option<Home> {
    let kept = store().read(SERVICE).ok()??;
    Home::parse(std::str::from_utf8(kept.secret()).ok()?, crate::net::TUNNEL).ok()
}

pub fn forget() {
    let _gone = store().delete(SERVICE);
}
