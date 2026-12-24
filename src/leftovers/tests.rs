use super::{Kind, Verdict, git, scan};
use std::{
    fs,
    path::Path,
    process::Command,
    sync::atomic::{AtomicBool, AtomicU64},
};

fn run(at: &Path, words: &[&str]) -> anyhow::Result<()> {
    let done = Command::new("git")
        .args(["-c", "user.name=a", "-c", "user.email=a@b"])
        .arg("-C")
        .arg(at)
        .args(words)
        .output()?;
    anyhow::ensure!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    Ok(())
}

fn old(path: &Path) -> anyhow::Result<()> {
    let done = Command::new("find")
        .arg(path)
        .args(["-exec", "touch", "-h", "-d", "2026-01-02", "{}", "+"])
        .status()?;
    anyhow::ensure!(done.success());
    Ok(())
}

fn repository(at: &Path) -> anyhow::Result<()> {
    fs::create_dir_all(at)?;
    run(at, &["init", "-q", "-b", "master"])?;
    fs::write(at.join("a"), "1")?;
    fs::write(at.join(".gitignore"), "target\n")?;
    run(at, &["add", "."])?;
    run(at, &["commit", "-qm", "one"])
}

#[test]
fn folders_are_told_apart_by_what_would_be_lost() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let home = dir.path().canonicalize()?;
    let work = home.join(".t3/projects/work");
    repository(&work)?;
    let debug = work.join("target/debug");
    fs::create_dir_all(debug.join(".fingerprint"))?;
    fs::write(debug.join("big"), vec![1_u8; 200_000])?;
    fs::write(work.join("Cargo.toml"), "")?;
    let pushed = home.join(".t3/scratch/2026-01-02-try-an-idea-0a1b2c3d");
    fs::create_dir_all(home.join(".t3/scratch"))?;
    let (from, to) = (work.to_string_lossy(), pushed.to_string_lossy());
    run(&home, &["clone", "-q", &from, &to])?;
    let notes = home.join(".t3/scratch/notes");
    fs::create_dir_all(&notes)?;
    fs::write(notes.join("idea.md"), "x")?;
    old(&home.join(".t3"))?;

    let (stop, seen) = (AtomicBool::new(false), AtomicU64::new(0));
    let found = scan::scan(
        &home,
        &[],
        &scan::Walk {
            stop: &stop,
            seen: &seen,
            threads: &[],
        },
    );
    let of = |path: &Path, kind| {
        found
            .items
            .iter()
            .find(|i| i.path == path && i.kind == kind)
            .map(|i| (i.name.as_str(), i.verdict))
    };
    assert_eq!(of(&work, Kind::Unsaved), Some(("work", Verdict::Look)));
    assert_eq!(
        of(&work.join("target"), Kind::Build),
        Some(("work · target", Verdict::Safe))
    );
    assert_eq!(
        of(&pushed, Kind::Copy),
        Some(("try an idea", Verdict::Safe))
    );
    assert_eq!(of(&notes, Kind::Loose), Some(("notes", Verdict::Look)));
    assert!(found.bytes(Verdict::Safe) >= 200_000);
    fs::write(pushed.join("b"), "2")?;
    assert!(matches!(git::state(&pushed), git::State::Only(_)));
    Ok(())
}

#[test]
fn only_build_files_that_rest_are_deleted() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let home = dir.path().canonicalize()?;
    let store = crate::Store::at(&home)?;
    let work = home.join(".t3/projects/work");
    for name in ["debug", "release"] {
        fs::create_dir_all(work.join("target").join(name).join(".fingerprint"))?;
        fs::write(work.join("target").join(name).join("out"), "x")?;
    }
    fs::write(work.join("Cargo.toml"), "")?;
    fs::write(work.join("own.txt"), "mine")?;
    old(&work.join("target/release"))?;
    let (stop, seen) = (AtomicBool::new(false), AtomicU64::new(0));
    let found = scan::scan(
        &home,
        &[],
        &scan::Walk {
            stop: &stop,
            seen: &seen,
            threads: &[],
        },
    );
    store.save_leftovers(&found)?;
    let target = work.join("target");
    let done = store.clear_leftovers(&[(target.clone(), Kind::Build)])?;
    assert_eq!(done.busy, 1);
    assert!(!target.join("release").exists() && target.join("debug/out").is_file());
    assert!(work.join("own.txt").is_file());
    assert!(store.clear_leftovers(&[(work, Kind::Build)]).is_err());
    Ok(())
}

#[test]
fn what_is_yours_or_in_use_is_never_called_safe() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let home = dir.path().canonicalize()?;
    let site = home.join("Dev/site");
    let kept = home.join(".t3/projects/kept");
    let base = home.join("base");
    let (thread, idle) = (
        home.join(".t3/scratch/thread"),
        home.join(".t3/scratch/idle"),
    );
    for at in [&site, &kept] {
        repository(at)?;
        fs::write(at.join("package.json"), "{}")?;
        fs::create_dir_all(at.join("node_modules/a"))?;
        fs::write(at.join("node_modules/a/index.js"), "1")?;
    }
    run(&kept, &["add", "-f", "."])?;
    run(&kept, &["commit", "-qm", "keep"])?;
    repository(&base)?;
    fs::create_dir_all(home.join(".t3/scratch"))?;
    for at in [&thread, &idle] {
        let (from, to) = (base.to_string_lossy(), at.to_string_lossy());
        run(&home, &["clone", "-q", &from, &to])?;
    }
    // A build folder by another name, with a picture somebody kept in it.
    let cache = idle.join("out");
    fs::create_dir_all(cache.join("debug/.fingerprint"))?;
    fs::create_dir_all(cache.join("shots"))?;
    fs::write(cache.join("CACHEDIR.TAG"), scan::TAG)?;
    fs::write(cache.join("shots/one.png"), "x")?;
    old(&home)?;
    let (stop, seen) = (AtomicBool::new(false), AtomicU64::new(0));
    let walk = scan::Walk {
        stop: &stop,
        seen: &seen,
        threads: std::slice::from_ref(&thread),
    };
    let found = scan::scan(&home, std::slice::from_ref(&site), &walk);
    let safe: Vec<_> = found
        .items
        .iter()
        .filter(|i| i.verdict == Verdict::Safe)
        .flat_map(|i| i.parts.iter().map(|p| p.path.clone()))
        .collect();
    assert_eq!(safe, [cache.join("debug")]);
    Ok(())
}
