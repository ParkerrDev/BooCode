//! Updates for an app that was built here: the checkout it came from is
//! compared with what `bin/install` recorded, and built again when asked.
use super::{Offer, Source};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

/// Sources saved more recently than this are still being worked on.
const SETTLED: u64 = 600;

#[derive(Deserialize)]
struct Record {
    path: PathBuf,
    /// What `bin/source-id` printed when the build was made.
    build: String,
}

/// The hash and the newest change `bin/source-id` prints.
fn reading(text: &str) -> Option<(&str, u64)> {
    let (hash, newest) = text.trim().split_once(' ')?;
    (hash.len() == 32).then_some((hash, newest.parse().ok()?))
}

impl Source {
    fn record(&self) -> Option<Record> {
        let file = std::fs::File::open(
            self.home
                .as_ref()?
                .join(".local/share/omarchycode/install.json"),
        )
        .ok()?;
        let mut raw = String::new();
        file.take(8_192).read_to_string(&mut raw).ok()?;
        serde_json::from_str(&raw).ok()
    }

    /// Whether the checkout this app was built from has moved on. `None` for
    /// an app that came as a release, or whose checkout is gone.
    pub(super) fn checkout(&self) -> Result<Option<(Offer, bool)>> {
        let Some(record) = self.record() else {
            return Ok(None);
        };
        let probe = record.path.join("bin/source-id");
        if !probe.is_file() || !record.path.join("bin/install").is_file() {
            return Ok(None);
        }
        let out = Command::new(&probe).stdin(Stdio::null()).output()?;
        ensure!(out.status.success(), "Could not read the source checkout.");
        let text = String::from_utf8(out.stdout)?;
        let (hash, newest) = reading(&text).context("Could not read the source checkout.")?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let newer = hash != record.build && now.saturating_sub(newest) >= SETTLED;
        let offer = Offer {
            checkout: Some(record.path),
            ..Offer::default()
        };
        Ok(Some((offer, newer)))
    }

    /// Build the checkout and put it in place. The build that is running
    /// stays until this has finished.
    pub(super) fn build(&self, checkout: &Path) -> Result<PathBuf> {
        let home = self.home.as_ref().context("Missing home folder")?;
        let log = home.join(".local/share/omarchycode/update.log");
        let out = std::fs::File::create(&log)?;
        let mut path = std::ffi::OsString::from(home.join(".cargo/bin"));
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        let status = Command::new("nice")
            .args(["-n", "10"])
            .arg(checkout.join("bin/install"))
            .current_dir(checkout)
            .env("HOME", home)
            .env("PATH", path)
            .stdin(Stdio::null())
            .stderr(out.try_clone()?)
            .stdout(out)
            .status()?;
        if !status.success() {
            bail!("The build stopped. What it said is in {}.", log.display());
        }
        Ok(home.join(".local/bin/omarchycode-desktop"))
    }
}

/// The new build when the file this process started from was replaced.
pub(super) fn replaced() -> Option<PathBuf> {
    let now = std::env::current_exe().ok()?;
    let path = PathBuf::from(now.to_str()?.strip_suffix(" (deleted)")?);
    path.is_file().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::tests::script;

    #[test]
    fn a_checkout_that_moved_on_is_offered_once_it_has_settled() -> Result<()> {
        let home = tempfile::tempdir()?;
        let tree = tempfile::tempdir()?;
        let data = home.path().join(".local/share/omarchycode");
        std::fs::create_dir_all(&data)?;
        std::fs::create_dir_all(tree.path().join("bin"))?;
        let source = Source {
            home: Some(home.path().into()),
            ..Source::default()
        };
        assert!(source.checkout()?.is_none());
        let old = "a".repeat(32);
        let new = "b".repeat(32);
        std::fs::write(
            data.join("install.json"),
            serde_json::json!({"path": tree.path(), "build": old}).to_string(),
        )?;
        script(&tree.path().join("bin/install"), "echo built\n")?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        for (hash, at, offered) in [(&old, 5, false), (&new, now, false), (&new, 5, true)] {
            script(
                &tree.path().join("bin/source-id"),
                &format!("echo {hash} {at}\n"),
            )?;
            let found = source.checkout()?.context("a source install")?;
            assert_eq!(found.1, offered, "{hash} {at}");
        }
        assert!(source.build(tree.path())?.ends_with("omarchycode-desktop"));
        script(&tree.path().join("bin/install"), "exit 1\n")?;
        assert!(source.build(tree.path()).is_err());
        Ok(())
    }
}
