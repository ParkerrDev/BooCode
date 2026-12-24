//! The computers this phone is paired with, kept in the iPhone's Keychain.
//! These calls may wait on the system, so they run off the interface thread.
use crate::{
    fleet::Fleet,
    home::{Home, PREFIX},
};
use anyhow::{Context, Result};
use rune::credentials::Credentials;
use std::{
    path::Path,
    sync::{Mutex, PoisonError},
};

const SERVICE: &str = "dev.parkerr.boocode.computer";
const ACCOUNT: &str = "computer";

/// Two changes at once would each lose the other's.
static TURN: Mutex<()> = Mutex::new(());

/// Anywhere but on a phone, nothing is kept.
fn store() -> Credentials {
    if cfg!(target_os = "ios") {
        Credentials::system()
    } else {
        Credentials::memory()
    }
}

/// What the Keychain holds. It was one computer's code before it was a list.
fn read(raw: &str) -> Option<Fleet> {
    if raw.starts_with(PREFIX) {
        return Home::parse(raw, crate::net::TUNNEL).ok().map(Fleet::of);
    }
    serde_json::from_str(raw).ok()
}

/// Whether the app was just installed. The Keychain outlives the app, so its
/// computers would come back by themselves after someone removed it.
fn installed_now(home: &Path) -> bool {
    let folder = home.join("Library/Application Support/P3 Code");
    let mark = folder.join("installed");
    let queued = std::fs::read_dir(folder.join("Queues")).is_ok_and(|mut d| d.next().is_some());
    let new = !mark.exists() && !queued && !folder.join("look.json").exists();
    if !mark.exists() {
        let _marked = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(mark, ""));
    }
    new
}

pub fn load() -> Option<Fleet> {
    if cfg!(target_os = "ios")
        && let Some(home) = std::env::var_os("HOME")
        && installed_now(Path::new(&home))
    {
        forget();
    }
    let kept = store().read(SERVICE).ok()??;
    read(std::str::from_utf8(kept.secret()).ok()?).filter(|f| !f.members.is_empty())
}

/// Change the list as it is kept now.
pub fn change(edit: impl FnOnce(&mut Fleet)) -> Result<()> {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut fleet = load().unwrap_or_default();
    edit(&mut fleet);
    if fleet.members.is_empty() {
        forget();
        return Ok(());
    }
    store()
        .write(SERVICE, ACCOUNT, &serde_json::to_vec(&fleet)?)
        .ok()
        .context("This phone could not remember the computer")
}

pub fn forget() {
    let _gone = store().delete(SERVICE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_new_install_forgets_its_computers() -> Result<()> {
        let home = tempfile::tempdir()?;
        assert!(installed_now(home.path()));
        assert!(!installed_now(home.path()));
        // An update of an app from before the mark keeps them.
        let old = tempfile::tempdir()?;
        let folder = old.path().join("Library/Application Support/P3 Code");
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("look.json"), "{}")?;
        assert!(!installed_now(old.path()));
        Ok(())
    }

    #[test]
    fn one_computer_from_before_becomes_the_first_of_a_list() -> Result<()> {
        let home = crate::fleet::tests::home("strixy", 'a');
        let mut fleet = read(&home.encode()).context("the old form")?;
        assert_eq!(fleet.put(crate::fleet::tests::home("mac", 'b')), 1);
        let kept = serde_json::to_string(&fleet)?;
        let again = read(&kept).context("the new form")?;
        let names: Vec<_> = again
            .members
            .iter()
            .map(|m| (m.slot, &*m.home.name))
            .collect();
        assert_eq!(names, [(0, "strixy"), (1, "mac")]);
        assert_eq!(again.archive, home.workspace);
        Ok(())
    }
}
