use crate::{Error, Result, Store, check};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command};

impl Store {
    /// Return the staged and unstaged changes in each project folder.
    /// # Errors
    /// Requires a project and a working Git executable.
    pub fn review(&self, project: i64) -> Result<String> {
        self.review_folder(project, None)
    }
    /// Review an exact folder, or all project folders when omitted.
    /// # Errors
    /// Returns errors for unknown projects and folders.
    pub fn review_folder(&self, project: i64, folder: Option<&str>) -> Result<String> {
        self.review_changes(project, folder, false)
    }

    /// `review_folder`, leaving out edits that only change spaces when `spaces` is set.
    /// # Errors
    /// Reports an unknown project and storage failures.
    pub fn review_changes(
        &self,
        project: i64,
        folder: Option<&str>,
        spaces: bool,
    ) -> Result<String> {
        let mut sections = self.project_failures(project)?;
        let db = self.writer()?;
        for root in Self::scope(&db, project, folder)?.iter().take(32) {
            let path = Path::new(root);
            let changes = crate::folder::verify_root(&db, project, root)
                .and_then(|()| diff(path, spaces))
                .unwrap_or_else(|err| err.to_string());
            sections.push(format!("{root}\n{changes}"));
        }
        Ok(sections.join("\n\n"))
    }

    /// Check out a new branch at HEAD as an independent single-root project.
    /// # Errors
    /// Rejects non-repositories, invalid or existing branches, and checkout failures.
    pub fn worktree(&self, project: i64, branch: &str) -> Result<i64> {
        self.worktree_in(project, branch, None)
    }
    /// Create a branch in a named project directory.
    /// # Errors
    /// Requires an unambiguous, available project root and valid branch.
    pub fn worktree_in(&self, project: i64, branch: &str, folder: Option<&str>) -> Result<i64> {
        let root = self.worktree_root(project, folder)?;
        self.checkout(Path::new(&root), branch, "HEAD")
    }

    pub(crate) fn worktree_root(&self, project: i64, folder: Option<&str>) -> Result<String> {
        let roots = Self::scope(&self.db()?, project, folder)?;
        check(
            roots.len() == 1,
            "Select a project folder before creating a worktree",
        )?;
        let root = roots.into_iter().next().ok_or_else(missing)?;
        self.verify_directory(project, &root)?;
        Ok(root)
    }

    pub(crate) fn checkout(&self, repo: &Path, branch: &str, commit: &str) -> Result<i64> {
        check(
            !branch.starts_with('-')
                && !branch.is_empty()
                && branch.len() <= 100
                && branch
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c)),
            "Enter a new branch name",
        )?;
        git(repo, &["check-ref-format", "--branch", branch])?;
        let parent = self.directory().join("worktrees");
        std::fs::create_dir_all(&parent)?;
        let base = tempfile::Builder::new()
            .prefix("project-")
            .tempdir_in(parent)?;
        let path = base.path().join("checkout");
        let folder = path.to_str().ok_or_else(missing)?;
        git(repo, &["worktree", "add", "-b", branch, folder, commit])?;
        let _persistent = base.keep();
        self.project(branch, &[folder.to_owned()]).map_err(|e| {
            Error::Invalid(format!(
                "Worktree created at {folder}. Could not add project: {e}"
            ))
        })
    }
}

fn missing() -> Error {
    Error::Invalid("Cannot find a usable project folder".into())
}

fn diff(root: &Path, spaces: bool) -> Result<String> {
    let mut status = git(root, &["status", "--short", "--branch", "--", "."])?;
    for (label, mode) in [("Staged", "--cached"), ("Working tree", "--patch")] {
        let mut args = vec!["diff", mode, "--no-ext-diff", "--no-textconv", "--no-color"];
        if spaces {
            args.push("--ignore-all-space");
        }
        args.extend(["--", "."]);
        let patch = git(root, &args)?;
        if !patch.is_empty() {
            status.push('\n');
            status.push_str(label);
            status.push('\n');
            status.push_str(&patch);
        }
    }
    Ok(status)
}

pub(crate) fn git(root: &Path, args: &[&str]) -> Result<String> {
    let seconds = if matches!(args.first(), Some(&"fetch" | &"clone")) {
        180
    } else {
        30
    };
    let out = bounded(root, args, seconds, 131_073)?;
    if out.len() > 131_072 {
        return Ok(format!(
            "{}\n[Truncated at 128 KiB]",
            String::from_utf8_lossy(&out)
        ));
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

pub(super) fn bounded(root: &Path, args: &[&str], seconds: u64, limit: u64) -> Result<Vec<u8>> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(seconds), output(root, args, limit))
                .await
                .map_err(|_| Error::Invalid("Git timed out".into()))?
        })
}
async fn output(root: &Path, args: &[&str], limit: u64) -> Result<Vec<u8>> {
    let mut child = Command::new("git")
        .current_dir(root)
        .args([
            "--no-pager",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
        ])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut stdout = child.stdout.take().ok_or_else(missing)?.take(limit);
    let mut stderr = child.stderr.take().ok_or_else(missing)?.take(8193);
    let (_n, m) = tokio::try_join!(
        async {
            let n = stdout.read_to_end(&mut out).await?;
            drop(stdout);
            Ok::<_, std::io::Error>(n)
        },
        async {
            let m = stderr.read_to_end(&mut err).await?;
            drop(stderr);
            Ok::<_, std::io::Error>(m)
        }
    )?;
    let status = child.wait().await?;
    check(m <= 8192, "Git diagnostics exceed 8 KiB")?;
    if !status.success() {
        return Err(Error::Invalid(String::from_utf8_lossy(&err).trim().into()));
    }
    Ok(out)
}

/// Private repositories open with the account `gh` is signed in to, after any
/// helper Git already has.
fn clone(root: &Path, url: &str) -> Result<String> {
    let helper = "credential.https://github.com.helper=!gh auth git-credential";
    let args = ["-c", helper, "clone", "--quiet", "--", url, "."];
    bounded(root, &args, 180, 131_072).map(|out| String::from_utf8_lossy(&out).into_owned())
}

/// `owner/name` with GitHub's own limits on both.
fn shorthand(input: &str) -> bool {
    let word = |s: &str, extra: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
    };
    input.split_once('/').is_some_and(|(owner, name)| {
        owner.len() <= 39
            && word(owner, "-")
            && !owner.starts_with('-')
            && word(name, "-._")
            && !matches!(name, "." | "..")
    })
}

/// The address to clone for what a person types: `owner/name`, a page on
/// GitHub, an SSH address or an HTTPS one.
/// # Errors
/// Says when only the owner was given.
pub fn clone_address(input: &str) -> Result<String> {
    let text = input.trim().trim_end_matches('/');
    let secure = |path: &str| {
        let path = path.strip_suffix(".git").unwrap_or(path);
        format!("https://github.com/{path}.git")
    };
    if shorthand(text) && !text.starts_with("github.com/") {
        return Ok(secure(text));
    }
    check(
        text.contains(['/', ':']) || text.is_empty(),
        "Enter the full owner/repository name",
    )?;
    let plain = text.split(['?', '#']).next().unwrap_or(text);
    let hosted = [
        "https://github.com/",
        "http://github.com/",
        "https://www.github.com/",
        "github.com/",
        "ssh://git@github.com/",
        "git@github.com:",
    ]
    .into_iter()
    .find_map(|start| plain.strip_prefix(start));
    let Some(path) = hosted else {
        return Ok(text.to_owned());
    };
    let repo: Vec<&str> = path.split('/').take(2).collect();
    let repo = repo.join("/");
    check(shorthand(&repo), "Enter the full owner/repository name")?;
    Ok(secure(&repo))
}

fn remote_path(raw: &str) -> Result<&str> {
    let Some((host, path)) = raw.strip_prefix("https://").and_then(|s| s.split_once('/')) else {
        return Err(Error::Invalid("Enter an HTTPS Git URL".into()));
    };
    check(
        raw.len() <= 2048
            && !host.is_empty()
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
            && path.split('/').all(|part| {
                !matches!(part, "" | "." | "..")
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "._-+".contains(c))
            }),
        "Use an HTTPS repository URL without credentials or query parameters",
    )?;
    Ok(path)
}

impl Store {
    /// Create a Git repository in a new folder or clone a remote into it.
    /// # Errors
    /// Refuses an existing destination, invalid names and credential-bearing URLs.
    pub fn new_repository(&self, parent: &str, name: &str, remote: Option<&str>) -> Result<i64> {
        let remote = remote.map(clone_address).transpose()?;
        let repo = remote.as_deref().map(remote_path).transpose()?;
        let folder = if name.trim().is_empty() {
            let leaf = repo
                .and_then(|path| path.rsplit('/').next())
                .unwrap_or_default();
            leaf.strip_suffix(".git").unwrap_or(leaf)
        } else {
            name.trim()
        };
        check(
            !folder.is_empty()
                && folder.len() <= 128
                && !folder.starts_with(['.', '-'])
                && !folder.contains(['/', '\\'])
                && !folder.chars().any(char::is_control),
            "Use one folder name without a leading dot or dash",
        )?;
        let parent = Path::new(parent);
        check(
            parent.is_absolute() && parent.is_dir(),
            "Choose an existing parent folder",
        )?;
        let root = parent.canonicalize()?.join(folder);
        let path = root
            .to_str()
            .ok_or_else(|| Error::Invalid("Folder name needs UTF-8".into()))?;
        if let Some(url) = &remote
            && let Some(id) = self.already(&root, path, url)?
        {
            return Ok(id);
        }
        std::fs::create_dir(&root)
            .map_err(|error| Error::Invalid(format!("Could not create {folder}. {error}")))?;
        let created = if let Some(url) = &remote {
            clone(&root, url)
        } else {
            git(&root, &["init", "-b", "master"])
        };
        if let Err(error) = created {
            // Remove only an empty directory. Preserve any files created in the meantime.
            let _empty = std::fs::remove_dir(&root);
            return Err(error);
        }
        self.project(folder, &[path.to_owned()])
    }

    /// The project for a repository that was cloned here before.
    fn already(&self, root: &Path, path: &str, url: &str) -> Result<Option<i64>> {
        if !root.join(".git").exists() {
            return Ok(None);
        }
        let origin = git(root, &["remote", "get-url", "origin"])?;
        if !clone_address(&origin)?.eq_ignore_ascii_case(url) {
            return Ok(None);
        }
        let known = self
            .snapshot()?
            .projects
            .into_iter()
            .find(|p| p.roots.iter().any(|r| r == path));
        if let Some(project) = known {
            return Ok(Some(project.id));
        }
        let name = root.file_name().and_then(|n| n.to_str());
        self.project(name.unwrap_or("Project"), &[path.to_owned()])
            .map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::clone_address;

    #[test]
    fn a_repository_can_be_named_the_short_way() -> crate::Result<()> {
        let wanted = "https://github.com/ParkerrDev/vetro.git";
        for typed in [
            "ParkerrDev/vetro",
            " ParkerrDev/vetro.git ",
            "github.com/ParkerrDev/vetro",
            "https://github.com/ParkerrDev/vetro",
            "https://github.com/ParkerrDev/vetro/tree/master/src?tab=readme#top",
            "git@github.com:ParkerrDev/vetro.git",
        ] {
            assert_eq!(clone_address(typed)?, wanted, "{typed}");
        }
        let other = "https://codeberg.org/someone/tool.git";
        assert_eq!(clone_address(other)?, other);
        for bad in ["ParkerrDev", "ParkerrDev/", "https://github.com/ParkerrDev"] {
            assert!(clone_address(bad).is_err(), "{bad}");
        }
        Ok(())
    }
}
