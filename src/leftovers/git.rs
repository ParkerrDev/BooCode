//! Whether a checkout holds anything that is nowhere else.
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

/// How deep inside a folder checkouts are looked for.
const DEPTH: usize = 3;

/// One answer from git, which must not run anything the repository names.
fn ask(root: &Path, words: &[&str]) -> Option<String> {
    let mut child = Command::new("git")
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-C",
        ])
        .arg(root)
        .args(words)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_DIR")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut text = Vec::new();
        out.by_ref().take(65_536).read_to_end(&mut text).ok()?;
        Some(text)
    });
    for _ in 0..600 {
        if let Some(status) = child.try_wait().ok()? {
            let text = reader.join().ok()??;
            return status
                .success()
                .then(|| String::from_utf8_lossy(&text).trim().to_owned());
        }
        if reader.is_finished() {
            // It has more to say than anyone reads.
            let _full = child.kill();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _slow = child.kill();
    let _reaped = child.wait();
    None
}

/// Whether the repository keeps files of this folder.
pub(super) fn tracked(folder: &Path) -> bool {
    let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else {
        return false;
    };
    let name = name.to_string_lossy();
    ask(parent, &["ls-files", "-z", "--", &name]).is_some_and(|files| !files.is_empty())
}

/// What is only here, in a few words. Nothing when all of it is elsewhere.
fn only_here(root: &Path) -> Option<String> {
    let doubt = || Some("Git could not check it".to_owned());
    let Some(changes) = ask(root, &["status", "--porcelain", "--untracked-files=normal"]) else {
        return doubt();
    };
    if !changes.is_empty() {
        let n = changes.lines().count();
        let files = if n == 1 { "file" } else { "files" };
        return Some(format!("{n} changed {files} not committed"));
    }
    if root.join(".git").is_file() {
        // The repository it belongs to has every commit a branch holds.
        return match ask(root, &["for-each-ref", "--contains", "HEAD", "--count=1"]) {
            Some(refs) if !refs.is_empty() => None,
            Some(_) => Some("Commits on no branch".into()),
            None => doubt(),
        };
    }
    let away = [
        ("log", "--branches", "Commits that were never pushed"),
        ("log", "HEAD", "Commits that were never pushed"),
    ];
    for (log, of, words) in away {
        match ask(root, &[log, of, "--not", "--remotes", "--format=%h", "-1"]) {
            Some(commit) if commit.is_empty() => (),
            Some(_) => return Some(words.into()),
            None => return doubt(),
        }
    }
    match ask(root, &["stash", "list"]) {
        Some(stash) if stash.is_empty() => None,
        Some(_) => Some("Stashed changes".into()),
        None => doubt(),
    }
}

fn checkouts(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if folder.join(".git").exists() {
        found.push(folder.to_owned());
        return;
    }
    if depth == 0 || found.len() >= 32 {
        return;
    }
    let entries = std::fs::read_dir(folder).into_iter().flatten().take(512);
    for entry in entries.filter_map(std::result::Result::ok) {
        let name = entry.file_name();
        let hidden = name
            .to_str()
            .is_none_or(|n| n.starts_with('.') || n == "target");
        if !hidden && entry.file_type().is_ok_and(|t| t.is_dir()) {
            checkouts(&entry.path(), depth.saturating_sub(1), found);
        }
    }
}

pub(super) enum State {
    /// No repository, or files beside the ones it holds.
    None,
    Saved,
    Only(String),
}

pub(super) fn state(folder: &Path) -> State {
    let mut found = Vec::new();
    checkouts(folder, DEPTH, &mut found);
    if found.is_empty() {
        return State::None;
    }
    if let Some(why) = found.iter().find_map(|root| only_here(root)) {
        return State::Only(why);
    }
    if found.iter().any(|root| root == folder) {
        State::Saved
    } else {
        State::None
    }
}
