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
        let mut sections = self.project_failures(project)?;
        let db = self.db()?;
        for root in Self::scope(&db, project, folder)?.iter().take(32) {
            let path = Path::new(root);
            let changes = crate::folder::verify_root(&db, project, root)
                .and_then(|()| diff(path))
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

fn diff(root: &Path) -> Result<String> {
    let mut status = git(root, &["status", "--short", "--branch", "--", "."])?;
    for (label, mode) in [("Staged", "--cached"), ("Working tree", "--patch")] {
        let patch = git(
            root,
            &[
                "diff",
                mode,
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--",
                ".",
            ],
        )?;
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
    let seconds = if args.first() == Some(&"fetch") {
        180
    } else {
        30
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(seconds), output(root, args))
                .await
                .map_err(|_| Error::Invalid("Git timed out".into()))?
        })
}
async fn output(root: &Path, args: &[&str]) -> Result<String> {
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
    let mut stdout = child.stdout.take().ok_or_else(missing)?.take(131_073);
    let mut stderr = child.stderr.take().ok_or_else(missing)?.take(8193);
    let (n, m) = tokio::try_join!(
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
    if n > 131_072 {
        return Ok(format!(
            "{}\n[Truncated at 128 KiB]",
            String::from_utf8_lossy(&out)
        ));
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}
