//! Review default-branch commits without giving the reviewer tools or workspace access.
pub(crate) mod agent;
mod feed;
use crate::{Result, Store, check, rpc::invalid};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::fs::File;

const SOURCES: [(&str, &str); 2] = [("pingdotgg/t3code", "main"), ("herdrdev/herdr", "master")];

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Analysis {
    pub recommendation: String,
    pub change: String,
    pub rationale: String,
    pub risks: String,
    pub plan: String,
    pub tests: String,
}

#[derive(Clone, Serialize)]
pub struct Review {
    pub id: i64,
    pub repo: String,
    pub sha: String,
    pub title: String,
    pub state: String,
    pub model: Option<String>,
    pub analysis: Option<Analysis>,
    pub detail: Option<String>,
}

impl Review {
    #[must_use]
    pub fn url(&self) -> String {
        format!("https://github.com/{}/commit/{}", self.repo, self.sha)
    }
}

#[derive(Serialize, Default)]
pub struct Poll {
    pub queued: usize,
    pub ready: Vec<i64>,
    pub failed: Vec<String>,
}

fn clean(s: &str, max: usize) -> String {
    s.chars()
        .take(max)
        .map(|c| {
            if c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

impl Store {
    /// Queue a historical commit without changing the live feed checkpoint.
    /// # Errors
    /// Rejects unknown sources, ambiguous references and mismatched responses.
    pub fn include_upstream(&self, repo: &str, sha: &str) -> Result<bool> {
        check(
            SOURCES.iter().any(|(name, _)| repo == *name) && crate::alerts::sha(sha),
            "Choose T3 Code or Herdr and a full commit hash",
        )?;
        let url = format!("repos/{repo}/commits/{sha}");
        let raw = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(crate::alerts::get(&url, "{sha,title:.commit.message}"))?;
        check(
            crate::rpc::string(&raw, "sha")? == sha,
            "Upstream commit changed",
        )?;
        let title = clean(
            crate::rpc::string(&raw, "title")?
                .lines()
                .next()
                .unwrap_or_default(),
            180,
        );
        Ok(self.change(
            "INSERT OR IGNORE INTO upstream_reviews(repo,sha,title) VALUES(?,?,?)",
            params![repo, sha, title],
        )? == 1)
    }

    /// Collect new commits from both default branches. Retry failed analyses independently.
    /// # Errors
    /// An exclusive watcher and a writable store are required.
    pub fn poll_upstream(&self) -> Result<Poll> {
        self.check_workspace()?;
        let _guard =
            crate::lock::Lock::acquire(File::create(self.directory().join("upstream.lock"))?)
                .map_err(|_| invalid("Upstream check already running"))?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let mut result = Poll::default();
        for (repo, branch) in SOURCES {
            match rt.block_on(feed::collect(self, repo, branch)) {
                Ok(n) => result.queued = result.queued.saturating_add(n),
                Err(_) => result
                    .failed
                    .push(format!("{repo} feed unavailable or diverged")),
            }
        }
        let db = self.db()?;
        let mut stmt=db.prepare("SELECT id,repo,sha FROM upstream_reviews WHERE state='queued' AND retry<=unixepoch() ORDER BY attempts,id LIMIT 6")?;
        let jobs = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, repo, sha) in jobs {
            match rt.block_on(agent::review(&repo, &sha)) {
                Ok((model, analysis, sample)) => {
                    let count=self.change("UPDATE upstream_reviews SET state='ready',analysis=?,sample=?,model=?,detail=NULL WHERE id=? AND state='queued'",params![serde_json::to_string(&analysis)?,sample,model,id])?;
                    if count == 1 {
                        result.ready.push(id);
                    }
                }
                Err(reason) => {
                    let message = clean(&reason.to_string(), 160);
                    result
                        .failed
                        .push(format!("Review {id} deferred. {message}"));
                    self.change("UPDATE upstream_reviews SET detail=?,retry=unixepoch()+min(3600,60<<attempts),attempts=min(6,attempts+1) WHERE id=? AND state='queued'",params![message,id])?;
                }
            }
        }
        Ok(result)
    }

    /// Page through the decision history, most recent first.
    /// # Errors
    /// Returns storage or decoding errors.
    pub fn upstream(&self, before: Option<i64>) -> Result<Vec<Review>> {
        let db = self.db()?;
        let mut stmt=db.prepare("SELECT id,repo,sha,title,state,model,analysis,detail FROM upstream_reviews WHERE id<? ORDER BY id DESC LIMIT 40")?;
        let mut rows = stmt.query([before.unwrap_or(i64::MAX)])?;
        let mut result = Vec::new();
        for _ in 0..40 {
            let Some(r) = rows.next()? else { break };
            result.push(Review {
                id: r.get(0)?,
                repo: r.get(1)?,
                sha: r.get(2)?,
                title: r.get(3)?,
                state: r.get(4)?,
                model: r.get(5)?,
                analysis: r
                    .get::<_, Option<String>>(6)?
                    .map(|s| serde_json::from_str(&s))
                    .transpose()?,
                detail: r.get(7)?,
            });
        }
        Ok(result)
    }

    /// One decision authorizes the entire port, checks and publication.
    /// # Errors
    /// A stale approval cannot start a second job.
    pub fn decide_port(&self, id: i64, sha: &str, approve: bool) -> Result<()> {
        check(crate::alerts::sha(sha), "Select an exact upstream commit")?;
        let state = if approve { "approved" } else { "declined" };
        self.write(|db|check(db.execute("UPDATE upstream_reviews SET state=? WHERE id=? AND sha=? AND state='ready' AND analysis IS NOT NULL",params![state,id,sha])?==1,"Decision expired. Refresh upstream reviews."))
    }
}

pub struct Port {
    pub id: i64,
    pub sha: String,
    pub repo: String,
    pub context: String,
}

impl Store {
    /// Run an explicitly approved implementation exactly once.
    /// # Errors
    /// Storage failure or another active runner. Failed pushes stay pending inspection.
    pub fn run_port(
        &self,
        execute: impl FnOnce(&Port) -> std::result::Result<String, String>,
    ) -> Result<Option<i64>> {
        let _guard = crate::lock::Lock::acquire(File::create(self.directory().join("ports.lock"))?)
            .map_err(|_| invalid("Another implementation is active"))?;
        let job=self.write(|db|{
            db.execute("UPDATE upstream_reviews SET state='interrupted',detail='Check master and the local port directory before continuing.' WHERE state='working'",[])?;
            let candidate=db.query_row("SELECT id,repo,sha,analysis,sample FROM upstream_reviews WHERE state='approved' ORDER BY id LIMIT 1",[],|row|{
                Ok(Port{id:row.get(0)?,repo:row.get(1)?,sha:row.get(2)?,context:format!("Review: {}\nCommit sample: {}",row.get::<_,String>(3)?,row.get::<_,String>(4)?)})
            }).optional()?;
            if let Some(job)=&candidate{
                check(crate::alerts::sha(&job.sha) && SOURCES.iter().any(|(r,_)|*r==job.repo),"Invalid port source")?;
                db.execute("UPDATE upstream_reviews SET state='working' WHERE id=?",[job.id])?;
            }
            Ok(candidate)
        })?;
        let Some(job) = job else {
            return Ok(None);
        };
        let (state, note) = match execute(&job) {
            Ok(hash) if crate::alerts::sha(&hash) => (
                "published",
                format!("https://github.com/ParkerrDev/pBrainCode/commit/{hash}"),
            ),
            Ok(_) => (
                "interrupted",
                "Unknown push result. Inspect master.".to_owned(),
            ),
            Err(error) => ("stopped", clean(&error, 240)),
        };
        self.change(
            "UPDATE upstream_reviews SET state=?,detail=? WHERE id=? AND state='working'",
            params![state, note, job.id],
        )?;
        Ok(Some(job.id))
    }
}

#[cfg(test)]
mod tests {
    use super::Store;
    use anyhow::Result;
    use rusqlite::params;

    #[test]
    fn only_a_current_approved_review_can_run_once() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let s = Store::at(dir.path())?;
        let sha = "a".repeat(40);
        let db = s.writer()?;
        for repo in ["pingdotgg/t3code", "herdrdev/herdr"] {
            db.execute(
                "INSERT INTO upstream_reviews(repo,sha,title) VALUES(?,?,'Test')",
                params![repo, sha],
            )?;
        }
        assert!(s.decide_port(1, &sha, true).is_err());
        db.execute(
            "UPDATE upstream_reviews SET analysis='{}',sample='{}',state='ready'",
            [],
        )?;
        assert!(s.decide_port(1, &"b".repeat(40), true).is_err());
        s.decide_port(2, &sha, false)?;
        assert!(s.decide_port(2, &sha, true).is_err());
        let mut calls = 0;
        let mut run = || {
            s.run_port(|job| {
                calls += 1;
                assert_eq!(job.id, 1);
                Ok("c".repeat(40))
            })
        };
        assert!(run()?.is_none());
        s.decide_port(1, &sha, true)?;
        assert!(s.decide_port(1, &sha, true).is_err());
        assert_eq!(run()?, Some(1));
        assert!(run()?.is_none());
        assert_eq!(calls, 1);
        db.execute("UPDATE upstream_reviews SET state='working' WHERE id=1", [])?;
        let restarted = Store::at(dir.path())?;
        assert!(
            restarted
                .run_port(|_| Err("Unexpected replay".into()))?
                .is_none()
        );
        assert_eq!(
            db.query_row("SELECT state FROM upstream_reviews WHERE id=1", [], |r| {
                r.get::<_, String>(0)
            })?,
            "interrupted"
        );
        Ok(())
    }
}
