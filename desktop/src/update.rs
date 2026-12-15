use crate::{
    Action, Event, Studio,
    controls::{BODY, Icon, TITLE, named},
};
use anyhow::{Context, Result, ensure};
use rune::{El, col, text};
use serde::Deserialize;
use std::{
    path::Path,
    process::{Command, Stdio},
};

const REPO: &str = "github.com/ParkerrDev/pBrainCode";

#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Ready(String),
    Installing,
    Notice(String),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Release {
    tag_name: String,
    is_immutable: bool,
    is_prerelease: bool,
    is_draft: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
}

fn asset() -> String {
    format!(
        "p3code-{}-{}.tar.gz",
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

fn version(tag: &str) -> Result<[u32; 3]> {
    let mut fields = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let mut parsed = [0u32; 3];
    for part in &mut parsed {
        let digits = fields.next().context("Invalid release version")?;
        *part = digits.parse()?;
        ensure!(part.to_string() == digits, "Invalid release version");
    }
    ensure!(fields.next().is_none(), "Expected a stable version");
    Ok(parsed)
}

fn available(release: &Release) -> Result<bool> {
    let candidate = version(&release.tag_name)?;
    ensure!(
        release.tag_name.starts_with('v') && !release.is_prerelease && !release.is_draft,
        "Expected a published stable release"
    );
    if candidate <= version(env!("CARGO_PKG_VERSION"))? {
        return Ok(false);
    }
    ensure!(release.is_immutable, "The latest release is not immutable.");
    ensure!(
        release
            .assets
            .iter()
            .any(|a| a.name == asset() && (1..=536_870_912).contains(&a.size)),
        "No compatible update package."
    );
    Ok(true)
}

fn gh(dir: &Path) -> Command {
    let mut cmd = Command::new("gh");
    cmd.current_dir(dir)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_HOST", "github.com")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .stdin(Stdio::null())
        .arg("release");
    cmd
}

fn latest(dir: &Path) -> Result<Release> {
    let result = gh(dir)
        .args([
            "view",
            "--repo",
            REPO,
            "--json",
            "tagName,isImmutable,isPrerelease,isDraft,assets",
        ])
        .output()
        .context("Install GitHub CLI to check for updates.")?;
    ensure!(
        result.status.success(),
        "No release available or GitHub access is unavailable."
    );
    Ok(serde_json::from_slice(&result.stdout)?)
}

fn fetch(dir: &Path, tag: &str) -> Result<()> {
    let file = asset();
    let download = gh(dir)
        .args(["download", tag, "--repo", REPO, "--pattern", &file])
        .output()?;
    ensure!(download.status.success(), "Download failed.");
    let path = dir.join(&file);
    ensure!(path.symlink_metadata()?.is_file(), "Invalid package.");
    let verified = gh(dir)
        .args(["verify-asset", tag, &file, "--repo", REPO])
        .output()?;
    ensure!(
        verified.status.success(),
        "GitHub could not verify this release asset. Installation stopped."
    );
    let unpack = Command::new("tar")
        .args(["-xzf", &file])
        .current_dir(dir)
        .output()?;
    ensure!(
        unpack.status.success(),
        "Could not unpack the verified release."
    );
    Ok(())
}

fn run(approved: Option<&str>) -> Result<State> {
    let dir = tempfile::tempdir()?;
    let release = latest(dir.path())?;
    if !available(&release)? {
        return Ok(State::Notice("BooCode is up to date.".into()));
    }
    let Some(tag) = approved else {
        return Ok(State::Ready(release.tag_name));
    };
    ensure!(
        tag == release.tag_name,
        "The release changed. Check for updates again."
    );
    fetch(dir.path(), tag)?;
    let installer = dir.path().join("install");
    ensure!(
        installer.symlink_metadata()?.is_file(),
        "Missing package installer."
    );
    let result = Command::new(installer)
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .output()?;
    ensure!(
        result.status.success(),
        "The installer failed. Check the existing installation."
    );
    Ok(State::Notice(format!(
        "Installed {tag}. Reopen BooCode to switch versions."
    )))
}

impl Studio {
    pub fn check_update(&mut self, install: bool) {
        if matches!(self.update, State::Checking | State::Installing) {
            return;
        }
        let tag = if install {
            let State::Ready(tag) = &self.update else {
                return;
            };
            if !self.jobs.is_empty() || self.pending.write {
                self.note =
                    Some("Wait for active turns and edits to finish before updating.".into());
                return;
            }
            Some(tag.clone())
        } else {
            None
        };
        let Some(worker) = &self.worker else { return };
        self.update = if install {
            State::Installing
        } else {
            State::Checking
        };
        let task = worker.task(move |_| {
            Event::Update(run(tag.as_deref()).unwrap_or_else(|err| State::Notice(err.to_string())))
        });
        if let Err(err) = task {
            self.update = State::Notice(err.to_string());
        }
    }

    pub fn updates(&self) -> El {
        let c = self.data.colors;
        let info = match &self.update {
            State::Idle => "Check for a stable release on GitHub.".into(),
            State::Checking => "Checking GitHub…".into(),
            State::Ready(tag) => {
                format!("{tag} is available. The download will be verified before installation.")
            }
            State::Installing => "Downloading and verifying the update…".into(),
            State::Notice(msg) => msg.clone(),
        };
        let install = matches!(self.update, State::Ready(_));
        let label = if install {
            "Download and install"
        } else {
            "Check for updates"
        };
        col()
            .gap(10.)
            .padding(15.)
            .fill(c.rail)
            .radius(10.)
            .child(text("Software update").color(c.text).font(TITLE))
            .child(text(info).color(c.muted).font(BODY).wrap())
            .child(
                named(
                    "check-update",
                    label,
                    Icon::Refresh,
                    c,
                    Action::Update(install),
                )
                .disabled(matches!(self.update, State::Checking | State::Installing)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn releases_are_stable_newer_immutable_and_platform_specific() -> Result<()> {
        let mut r = Release {
            tag_name: "v2.0.1".into(),
            is_immutable: true,
            is_draft: false,
            is_prerelease: false,
            assets: vec![Asset {
                name: asset(),
                size: 10,
            }],
        };
        assert!(available(&r)?);
        r.is_immutable = false;
        assert!(available(&r).is_err());
        r.is_immutable = true;
        r.tag_name = "v0.0.1".into();
        assert!(!available(&r)?);
        r.tag_name = "v3.0.0".into();
        r.assets.clear();
        assert!(available(&r).is_err());
        for bad in ["v1.0.2-beta", "v1.0", "v1.0.0/../", "--repo", "v01.2.3"] {
            assert!(version(bad).is_err());
        }
        Ok(())
    }
}
