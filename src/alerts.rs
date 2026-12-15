//! Read-only GitHub workflow monitoring and scoped delivery.
mod github;
pub(crate) use github::get;
pub(crate) use routes::{claim_created, origin_repo};
pub(crate) mod inbox;
mod routes;
mod sync;

use crate::{Result, Store, check, rpc::invalid};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Failure {
    repo: String,
    branch: String,
    commit: String,
    workflow: String,
    job: Option<String>,
    run: i64,
    attempt: i64,
    link: String,
}

pub(crate) fn repository(raw: &str) -> Result<String> {
    let (owner, name) = raw
        .split_once('/')
        .ok_or_else(|| invalid("Use OWNER/REPO"))?;
    check(
        !owner.is_empty()
            && owner.len() <= 39
            && owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !name.is_empty()
            && name.len() <= 100
            && !matches!(name, "." | "..")
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "Invalid GitHub repository",
    )?;
    Ok(raw.to_ascii_lowercase())
}

pub(crate) fn sha(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Store {
    /// Subscribe one project to a repository or pause its alerts.
    /// # Errors
    /// Rejects invalid repositories and assignments to a second project.
    pub fn alerts_enable(&self, project: i64, repo: &str, enabled: bool) -> Result<()> {
        let repo = repository(repo)?;
        self.write(|db| {
            if enabled {
                db.execute(
                    "INSERT OR IGNORE INTO ci_repos(repo,project) VALUES(?,?)",
                    params![repo, project],
                )?;
            }
            check(
                db.execute(
                    "UPDATE ci_repos SET enabled=?,next_poll=0 WHERE project=? AND repo=?",
                    params![enabled, project, repo],
                )? == 1,
                "Check project and repository assignment",
            )
        })
    }

    /// Show subscribed repositories, poll errors and the latest 100 local failures.
    /// # Errors
    /// Returns storage failures.
    pub fn alerts(&self, project: i64) -> Result<serde_json::Value> {
        let db = self.db()?;
        let mut repos=db.prepare("SELECT repo,enabled,failures,next_poll FROM ci_repos WHERE project=? ORDER BY repo LIMIT 128")?;
        let subscriptions = repos
            .query_map([project], |r| {
                Ok(serde_json::json!({
                    "repo":r.get::<_,String>(0)?,"enabled":r.get::<_,bool>(1)?,
                    "failed_polls":r.get::<_,i64>(2)?,"next_poll":r.get::<_,i64>(3)?
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut stmt = db.prepare(
            "SELECT e.thread,e.event,r.id IS NOT NULL FROM ci_events e
            JOIN ci_repos p USING(repo) LEFT JOIN ci_receipts r USING(digest)
            WHERE p.project=? ORDER BY e.id DESC LIMIT 100",
        )?;
        let rows = stmt.query_map([project], |r| {
            Ok((
                r.get::<_, Option<i64>>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, bool>(2)?,
            ))
        })?;
        let mut events = Vec::new();
        for row in rows {
            let (thread, event, delivered) = row?;
            let failure: Failure = serde_json::from_str(&event)?;
            events
                .push(serde_json::json!({"thread":thread,"delivered":delivered,"failure":failure}));
        }
        Ok(serde_json::json!({"subscriptions":subscriptions,"events":events}))
    }

    /// Poll due subscriptions. Explicit checks can bypass the timer.
    /// # Errors
    /// Failed reads remain eligible for retry and are visible in project status.
    pub fn poll_actions(&self, force: bool) -> Result<usize> {
        self.check_workspace()?;
        let _guard = crate::lock::Lock::acquire(std::fs::File::create(
            self.directory().join("actions.lock"),
        )?)
        .map_err(|_| invalid("Actions poll already in progress"))?;
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT repo,project,since,CASE WHEN failures=0 THEN max(since,next_poll-300) ELSE since END
             FROM ci_repos WHERE enabled AND (? OR next_poll<=unixepoch()) ORDER BY next_poll LIMIT 32",
        )?;
        let repos = stmt
            .query_map([force], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if repos.is_empty() {
            return Ok(0);
        }
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let mut failed = false;
        let mut total = 0usize;
        for (repo, project, since, scan) in repos {
            if let Ok(count) = rt.block_on(github::poll(self, &repo, project, since, scan)) {
                total = total.saturating_add(count);
                self.change(
                    "UPDATE ci_repos SET failures=0,next_poll=unixepoch()+60 WHERE repo=?",
                    [repo],
                )?;
            } else {
                failed = true;
                self.change("UPDATE ci_repos SET failures=min(failures+1,6),next_poll=unixepoch()+min(900,30<<failures) WHERE repo=?",[repo])?;
            }
        }
        check(
            !failed,
            "GitHub Actions poll failed. Check gh read access. Failed repositories will retry.",
        )?;
        Ok(total)
    }

    /// Keep polling for the lifetime of this process. No GitHub access without an enabled project.
    pub fn monitor_actions(&self) {
        self.monitor_reviews();
        let store = self.clone();
        std::thread::spawn(move || {
            for _ in 0..u32::MAX {
                if matches!(store.poll_actions(false), Err(crate::Error::Incompatible)) {
                    break;
                }
                std::thread::sleep(Duration::from_secs(10));
            }
        });
    }
}
