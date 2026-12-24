//! Isolated `OpenCode` launches, output and actual saved turn rows.
use super::super::{Request, Store, Watch, launch, run};
use anyhow::{Context, Result, ensure};
use std::{env, fs, io::Write, os::unix::fs::PermissionsExt, path::Path};

const PEER: &[u8] = include_bytes!("../../../kern/provider/opencode_fixture.py");

fn install(root: &Path, bytes: &[u8]) -> Result<()> {
    let child = root.join("opencode");
    fs::write(&child, bytes)?;
    fs::set_permissions(&child, fs::Permissions::from_mode(0o700))?;
    ensure!(fs::read(child)? == bytes);
    Ok(())
}

fn launches(store: &Store, root: &Path, dest: &Path) -> Result<()> {
    fs::create_dir(dest)?;
    for name in ["work area", "other \"π\" \\dir", "third"] {
        fs::create_dir(root.join(name))?;
    }
    install(root, launch::FIXTURE)?;
    for case in [
        "plain",
        "model",
        "multi",
        "files",
        "combined",
        "lean",
        "fast",
        "full",
        "minimal",
        "override",
        "nomodel",
        "invalid",
        "traversal",
        "blank",
    ] {
        let mut file = fs::File::create_new(dest.join(format!("{case}.out")))?;
        match launch::request(store, root, "OpenCode", case) {
            Ok(req) => run(&req, &mut file, false)?,
            Err(crate::Error::Invalid(reason)) => writeln!(file, "failed {reason}")?,
            Err(other) => return Err(other.into()),
        }
    }
    Ok(())
}

const CASES: [&str; 27] = [
    "split",
    "missing",
    "early",
    "error",
    "badtool",
    "missingid",
    "tools",
    "stopmeta",
    "malformed",
    "empty",
    "blank",
    "nul",
    "big",
    "late",
    "restart",
    "unfinished",
    "exit",
    "refusal",
    "unknown",
    "zero",
    "fraction",
    "usage",
    "partial",
    "invalidusage",
    "overflow",
    "repeat",
    "model",
];

fn streams(store: &Store, root: &Path, dest: &Path) -> Result<()> {
    fs::create_dir(dest)?;
    let preset = store
        .configured()?
        .into_iter()
        .find(|p| p.command == "opencode")
        .context("missing OpenCode preset")?;
    for case in CASES {
        let mut profile = preset.clone();
        if case == "model" {
            profile.apply_model("team/unit")?;
        }
        let text = format!("{case} \"π\"\n");
        let watch = Watch::new(store, 1, "fixture", &text, None)?;
        let req = Request {
            watch: Some(watch),
            patience: None,
            gate: crate::keep::Gate::default(),
            profile,
            roots: vec![root.display().to_string()],
            text,
            files: None,
            thread: 1,
            link_pulls: false,
            delegated: false,
            session: crate::run::Session::Resume,
            control: None,
            without: crate::tools::Withheld::default(),
            lean: false,
            reach: crate::harness::Reach::Project,
            command: None,
        };
        let mut file = fs::File::create_new(dest.join(format!("{case}.out")))?;
        run(&req, &mut file, case == "stopmeta")?;
    }
    Ok(())
}

pub(super) fn record(store: &Store, dest: &Path) -> Result<()> {
    let root = env::current_dir()?;
    for var in ["PATH", "HOME", "TMPDIR"] {
        ensure!(env::var_os(var).as_deref() == Some(root.as_os_str()));
    }
    let dest = dest.join("opencode");
    fs::create_dir(&dest)?;
    launches(store, &root, &dest.join("launch"))?;
    install(&root, PEER)?;
    streams(store, &root, &dest.join("streams"))?;
    let turns = dest.join("turns");
    fs::create_dir(&turns)?;
    for case in [
        "unknown",
        "zero",
        "fraction",
        "model",
        "usage",
        "partial",
        "invalidusage",
        "overflow",
        "repeat",
        "tools",
        "early",
        "exit",
        "stopmeta",
    ] {
        super::turn(store, &turns, "OpenCode", case, false)?;
    }
    Ok(())
}
