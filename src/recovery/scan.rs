use super::{Image, disk};
use crate::{Error, Result, check};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    path::Path,
};

const MAX_PATHS: usize = 32_768;
const LIMIT: &str = "File history skipped. This project exceeds 32,768 paths or 64 MiB per turn.";
const BLOCKED: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".ssh",
    ".aws",
    ".gnupg",
    ".npmrc",
    ".netrc",
    ".env",
    "node_modules",
    "target",
    ".venv",
    "__pycache__",
    ".ds_store",
    ".tasto-recovery",
];

pub(super) fn eligible(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 4096
        && !path.chars().any(char::is_control)
        && path.split('/').take(34).enumerate().all(|(i, s)| {
            let key = s.to_ascii_lowercase();
            i < 33
                && !s.is_empty()
                && s != "."
                && s != ".."
                && !BLOCKED.contains(&key.as_str())
                && ![".env.", ".tasto-recovery-"]
                    .iter()
                    .any(|prefix| key.starts_with(prefix))
                && ![".pem", ".key", ".p12", ".pfx"]
                    .iter()
                    .any(|ext| key.ends_with(ext))
        })
}

#[derive(Default)]
struct Files {
    images: BTreeMap<String, Image>,
    excluded: BTreeSet<String>,
    skipped: usize,
}

impl Files {
    fn read(&mut self, dir: &File, path: &str, total: &mut usize) -> Result<()> {
        if !eligible(path) {
            return Ok(());
        }
        match disk::parent(dir, path).and_then(|(folder, name)| disk::read(&folder, &name)) {
            Ok(Some(image)) => {
                *total = total.saturating_add(image.body.len());
                check(*total <= 64 * 1024 * 1024, LIMIT)?;
                self.images.insert(path.to_owned(), image);
            }
            Ok(None) => (),
            Err(_) => {
                self.excluded.insert(path.to_owned());
                self.skipped = self.skipped.saturating_add(1);
            }
        }
        Ok(())
    }

    fn blocked(&self, path: &str) -> bool {
        Path::new(path)
            .ancestors()
            .take(34)
            .any(|p| p.to_str().is_some_and(|s| self.excluded.contains(s)))
    }
}

fn paths(root: &Path, ignored: bool) -> Result<Vec<String>> {
    let mut args = vec!["ls-files", "--others", "--exclude-standard", "-z"];
    if ignored {
        args.extend(["--ignored", "--directory"]);
    } else {
        args.push("--cached");
    }
    args.extend(["--", "."]);
    let raw = crate::git::bounded(root, &args, 5, 4_194_305)?;
    check(
        raw.len() <= 4_194_304 && (raw.is_empty() || raw.last() == Some(&0)),
        LIMIT,
    )?;
    let value = std::str::from_utf8(&raw)
        .map_err(|_| Error::Invalid("Project has a non-UTF-8 filename".into()))?;
    Ok(value
        .split_terminator('\0')
        .take(MAX_PATHS.saturating_add(1))
        .map(|s| s.trim_end_matches('/').to_owned())
        .collect())
}

fn inventory(root: &Path, dir: &File, total: &mut usize, count: &mut usize) -> Result<Files> {
    let mut files = Files::default();
    if root
        .ancestors()
        .take(128)
        .any(|dir| dir.join(".git").symlink_metadata().is_ok())
    {
        let ignored = paths(root, true)?;
        let candidates = paths(root, false)?;
        *count = count
            .saturating_add(ignored.len())
            .saturating_add(candidates.len());
        check(*count <= MAX_PATHS, LIMIT)?;
        files.excluded.extend(ignored);
        for name in candidates.into_iter().take(MAX_PATHS) {
            if !files.blocked(&name) {
                files.read(dir, &name, total)?;
            }
        }
    } else {
        let walker = walkdir::WalkDir::new(root)
            .min_depth(1)
            .max_depth(34)
            .follow_links(false)
            .same_file_system(true);
        let entries = walker
            .into_iter()
            .filter_entry(|e| e.file_name().to_str().is_some_and(eligible));
        for entry in entries.take(MAX_PATHS.saturating_add(1)) {
            *count = count.saturating_add(1);
            check(*count <= MAX_PATHS, LIMIT)?;
            let entry = entry.map_err(|_| Error::Invalid("Cannot scan project folder".into()))?;
            let relative = entry
                .path()
                .strip_prefix(root)
                .ok()
                .and_then(Path::to_str)
                .ok_or_else(|| Error::Invalid("Invalid recovery path".into()))?;
            if entry.file_type().is_file() {
                files.read(dir, relative, total)?;
            } else if !entry.file_type().is_dir() {
                files.excluded.insert(relative.into());
            }
        }
    }
    Ok(files)
}

pub(super) struct Folder {
    pub root: String,
    pub identity: String,
    files: Files,
}

pub(super) struct Delta {
    pub root: String,
    pub identity: String,
    pub path: String,
    pub before: Option<Image>,
    pub after: Option<Image>,
}

pub(super) fn snapshot(scopes: &[(String, String)]) -> Result<Vec<Folder>> {
    let (mut total, mut count) = (0, 0);
    let mut result = Vec::new();
    for (root, identity) in scopes.iter().take(32) {
        let dir = disk::root(root)?;
        check(
            crate::folder::mark::same(identity, &disk::identity(&dir)?),
            "Folder changed. Enable file history again.",
        )?;
        let files = inventory(Path::new(root), &dir, &mut total, &mut count)?;
        result.push(Folder {
            root: root.clone(),
            identity: identity.clone(),
            files,
        });
    }
    Ok(result)
}

pub(super) fn changes(before: Vec<Folder>, after: Vec<Folder>) -> Result<(Vec<Delta>, usize)> {
    check(before.len() == after.len(), "Folder list changed")?;
    let mut result = Vec::new();
    let mut skipped = 0usize;
    for (old, new) in before.into_iter().zip(after).take(32) {
        check(
            old.root == new.root && old.identity == new.identity,
            "Folder identity changed",
        )?;
        let (mut a, mut b) = (old.files, new.files);
        skipped = skipped.saturating_add(a.skipped).saturating_add(b.skipped);
        let names: BTreeSet<_> = a
            .images
            .keys()
            .chain(b.images.keys())
            .take(2 * MAX_PATHS)
            .cloned()
            .collect();
        for path in names.into_iter().take(2 * MAX_PATHS) {
            if a.blocked(&path) || b.blocked(&path) {
                continue;
            }
            let (before, after) = (a.images.remove(&path), b.images.remove(&path));
            if before == after {
                continue;
            }
            check(
                result.len() < 512,
                "More than 512 files changed during the turn",
            )?;
            result.push(Delta {
                root: old.root.clone(),
                identity: old.identity.clone(),
                path,
                before,
                after,
            });
        }
    }
    Ok((result, skipped))
}
