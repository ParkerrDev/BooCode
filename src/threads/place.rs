//! The branch a folder has checked out, read from Git's own files.
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub branch: String,
    /// The folder is a linked worktree, not the main checkout.
    pub worktree: bool,
}

fn small(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(4096)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

/// Git's folder for a checkout, and whether the checkout is a linked worktree.
fn git_folder(root: &Path) -> Option<(PathBuf, bool)> {
    root.ancestors().take(32).find_map(|dir| {
        let entry = dir.join(".git");
        let kind = entry.symlink_metadata().ok()?;
        if kind.is_dir() {
            return Some((entry, false));
        }
        let text = small(&entry)?;
        let path = Path::new(text.strip_prefix("gitdir:")?.trim());
        let git = dir.join(path);
        let linked = git.parent().is_some_and(|p| p.ends_with("worktrees"));
        Some((git, linked))
    })
}

impl Place {
    /// `None` for a folder outside Git or one with no branch checked out.
    #[must_use]
    pub fn of(root: &Path) -> Option<Self> {
        let (git, worktree) = git_folder(root)?;
        let head = small(&git.join("HEAD"))?;
        let branch = head.trim().strip_prefix("ref: refs/heads/")?;
        (!branch.is_empty() && branch.len() <= 256).then(|| Self {
            branch: branch.to_owned(),
            worktree,
        })
    }
}
