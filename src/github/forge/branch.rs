//! Switching a project folder to a pull request's branch.
use super::gh::{Answer, Trouble, block, command, exchange, trouble};
use crate::{Store, alerts::repository, check};
use std::time::Duration;

const SWITCH: Duration = Duration::from_secs(180);

impl Store {
    /// Check a pull request out in the project's own folder. Git refuses when
    /// that would overwrite changes that are not committed.
    /// # Errors
    /// Reports an unknown folder, another `origin` or what `gh` refused.
    pub fn forge_checkout(&self, project: i64, root: &str, repo: &str, number: u64) -> Answer<()> {
        let repo = repository(repo)?;
        self.verify_directory(project, root)?;
        check(
            self.github_repo(project, Some(root))?
                .eq_ignore_ascii_case(&repo),
            "GitHub origin changed",
        )?;
        let busy = self
            .snapshot()?
            .threads
            .iter()
            .any(|t| t.project == project && t.status == "running");
        check(
            !busy,
            "Stop this project's agents before switching its branch",
        )?;
        block(async {
            let mut cmd = command();
            cmd.current_dir(root)
                .args(["pr", "checkout", &number.to_string(), "--repo", &repo]);
            let reply = exchange(cmd, None, SWITCH).await?;
            if reply.code == Some(0) {
                return Ok(());
            }
            Err(match trouble(reply.code, &reply.errors) {
                Trouble::Slow => Trouble::Other("Checking out took too long.".into()),
                other => other,
            })
        })
    }
}
