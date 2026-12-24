use super::*;
use crate::{
    check::click,
    tests::{pump_until, workspace},
};
use rune::Runtime;
use std::os::unix::fs::PermissionsExt;

pub(super) fn script(path: &Path, body: &str) -> Result<()> {
    std::fs::write(path, format!("#!/bin/sh\n{body}"))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

/// A stand-in for GitHub: a release of v99.0.0 whose package is `install`
/// writing into `$HOME/.local/bin`. The files beside it switch failures on.
fn github(dir: &Path) -> Result<State> {
    let home = dir.join("home");
    let make = dir.join("make");
    for path in [&home, &make] {
        std::fs::create_dir_all(path)?;
    }
    script(
        &make.join("install"),
        "[ -e \"$HOME/refuse\" ] && exit 1\nmkdir -p \"$HOME/.local/bin\"\nprintf '#!/bin/sh\\n' > \"$HOME/.local/bin/omarchycode-desktop\"\nchmod 755 \"$HOME/.local/bin/omarchycode-desktop\"\n",
    )?;
    // Filler that does not compress keeps the size worth reporting.
    let noise: Vec<u8> = (0..200_000u32)
        .flat_map(|i| blake(i).to_le_bytes())
        .collect();
    std::fs::write(make.join("filler"), noise)?;
    let package = dir.join("package.tar.gz");
    let packed = Command::new("tar")
        .arg("-czf")
        .arg(&package)
        .args(["-C"])
        .arg(&make)
        .args(["install", "filler"])
        .status()?;
    ensure!(packed.success(), "tar failed");
    let size = package.metadata()?.len();
    let release = serde_json::json!({
        "tagName": "v99.0.0", "isImmutable": true, "isPrerelease": false, "isDraft": false,
        "assets": [{"name": asset(), "size": size}],
        "body": "Notes\n- Faster start\n- Fewer clicks\n",
        "publishedAt": "2026-12-20T10:00:00Z",
        "url": "https://github.com/example/example/releases/tag/v99.0.0"
    });
    std::fs::write(dir.join("release.json"), release.to_string())?;
    let root = dir.display();
    let gh = dir.join("gh");
    script(
        &gh,
        &format!(
            "case \"$2\" in\nview) [ -e {root}/offline ] && exit 1; cat {root}/release.json;;\ndownload) [ -e {root}/broken ] && exit 1\n  head -c {half} {root}/package.tar.gz > {name}; while [ -e {root}/hold ]; do sleep 0.02; done\n  cp {root}/package.tar.gz {name};;\nverify-asset) [ ! -e {root}/forged ];;\nesac\n",
            half = size / 2,
            name = asset(),
        ),
    )?;
    Ok(State::from_fixture(gh, home))
}

fn blake(i: u32) -> u32 {
    i.wrapping_mul(2_654_435_761).rotate_left(i % 31) ^ i.wrapping_mul(40_503)
}

fn desk(dir: &Path) -> Result<(tempfile::TempDir, Runtime<Studio>)> {
    let home = tempfile::tempdir()?;
    let mut rt = workspace(&home, 1)?;
    let update = github(dir)?;
    rt.update(|s, _| {
        s.setup(Arc::new(|| {}));
        s.update = update;
    });
    click(&mut rt, "settings")?;
    click(&mut rt, "category-about")?;
    Ok((home, rt))
}

fn settled(s: &Studio) -> bool {
    !s.update.busy()
}

#[test]
fn an_update_downloads_with_progress_and_restarts_into_the_new_build() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (_home, mut rt) = desk(dir.path())?;
    click(&mut rt, "check-update")?;
    pump_until(&mut rt, settled)?;
    assert_eq!(rt.state.update.stage, Stage::Available);
    assert_eq!(rt.state.update.changes().map(<[String]>::len), Some(2));
    click(&mut rt, "close-panel")?;
    std::fs::write(dir.path().join("hold"), "")?;
    click(&mut rt, "update-pill")?;
    pump_until(&mut rt, |s| {
        s.update.percent().is_some_and(|n| (49..=50).contains(&n))
    })?;
    assert_eq!(rt.state.update.stage, Stage::Downloading);
    std::fs::remove_file(dir.path().join("hold"))?;
    pump_until(&mut rt, settled)?;
    assert_eq!(rt.state.update.stage, Stage::Downloaded);
    let program = dir.path().join("home/.local/bin/omarchycode-desktop");
    assert!(!program.exists());
    click(&mut rt, "update-pill")?;
    assert_eq!(rt.state.panel, Some(Panel::Update));
    click(&mut rt, "cancel")?;
    assert!(!program.exists());
    click(&mut rt, "update-pill")?;
    click(&mut rt, "install-update")?;
    pump_until(&mut rt, settled)?;
    assert_eq!(rt.state.update.stage, Stage::Installed);
    assert!(program.is_file());
    if cfg!(target_os = "linux") {
        assert_eq!(rt.state.update.next.as_deref(), Some(program.as_path()));
        // The test process must not start anything when the window drops.
        rt.state.update.next = None;
    }
    Ok(())
}

#[test]
fn each_failed_step_keeps_a_retry_and_installs_nothing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (_home, mut rt) = desk(dir.path())?;
    let flag = |name: &str| dir.path().join(name);
    let step = |rt: &mut Runtime<Studio>| -> Result<()> {
        click(rt, "check-update")?;
        pump_until(rt, settled)
    };
    std::fs::write(flag("offline"), "")?;
    step(&mut rt)?;
    assert!(matches!(
        rt.state.update.stage,
        Stage::Failed(Step::Check, _)
    ));
    std::fs::remove_file(flag("offline"))?;
    step(&mut rt)?;
    assert_eq!(rt.state.update.stage, Stage::Available);
    for bad in ["broken", "forged"] {
        std::fs::write(flag(bad), "")?;
        step(&mut rt)?;
        assert!(
            matches!(rt.state.update.stage, Stage::Failed(Step::Download, _)),
            "{bad}"
        );
        assert!(rt.state.update.package.is_none());
        std::fs::remove_file(flag(bad))?;
    }
    step(&mut rt)?;
    assert_eq!(rt.state.update.stage, Stage::Downloaded);
    std::fs::write(flag("home/refuse"), "")?;
    click(&mut rt, "check-update")?;
    click(&mut rt, "install-update")?;
    pump_until(&mut rt, settled)?;
    assert!(matches!(
        rt.state.update.stage,
        Stage::Failed(Step::Install, _)
    ));
    assert!(!flag("home/.local/bin/omarchycode-desktop").exists());
    std::fs::remove_file(flag("home/refuse"))?;
    click(&mut rt, "check-update")?;
    click(&mut rt, "install-update")?;
    pump_until(&mut rt, settled)?;
    assert_eq!(rt.state.update.stage, Stage::Installed);
    rt.state.update.next = None;
    Ok(())
}

#[test]
fn a_background_check_stays_quiet_when_it_fails() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (_home, mut rt) = desk(dir.path())?;
    click(&mut rt, "close-panel")?;
    std::fs::write(dir.path().join("offline"), "")?;
    rt.update(|s, _| s.check_update(false));
    pump_until(&mut rt, settled)?;
    // The button is always there. A failure nobody asked about has no mark.
    assert!(rt.find("update-pill").is_some());
    assert!(!rt.state.update.alarming());
    rt.update(|s, _| s.check_update(true));
    pump_until(&mut rt, settled)?;
    assert!(rt.state.update.alarming());
    Ok(())
}

#[test]
fn the_new_build_starts_only_after_the_old_one_ends() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mark = dir.path().join("started");
    let program = dir.path().join("next");
    script(&program, &format!("touch {}\n", mark.display()))?;
    let mut old = Command::new("sleep").arg("30").spawn()?;
    let mut helper = restart(&program, old.id()).spawn()?;
    std::thread::sleep(Duration::from_millis(300));
    assert!(!mark.exists());
    old.kill()?;
    old.wait()?;
    assert!(helper.wait()?.success());
    assert!(mark.exists());
    Ok(())
}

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
        body: String::new(),
        published_at: None,
        url: String::new(),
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
