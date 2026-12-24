use super::{Connection, Failure, Result, Store, check, invalid, params, repository, sha};
use crate::rpc::exchange;
use rusqlite::OptionalExtension;
use tokio::process::Command;

fn target(key: &str) -> Result<String> {
    if let Some(pr) = key.strip_prefix("pr:") {
        let id = pr.parse::<i64>().map_err(|_| invalid("Use pr:NUMBER"))?;
        check(id > 0, "Invalid pull request")?;
        return Ok(format!("pr:{id}"));
    }
    check(sha(key), "Use the full commit SHA or pr:NUMBER")?;
    Ok(key.to_ascii_lowercase())
}

fn owner(db: &Connection, repo: &str, commit: &str, prs: &[i64]) -> Result<Option<i64>> {
    let lookup = |key: &str| -> Result<Option<i64>> {
        Ok(db
            .query_row(
                "SELECT thread FROM ci_owners WHERE repo=? AND target=?",
                params![repo, key],
                |row| row.get(0),
            )
            .optional()?)
    };
    if let Some(id) = lookup(commit)? {
        return Ok(Some(id));
    }
    let mut matched = None;
    for pr in prs.iter().take(64) {
        if let Some(id) = lookup(&format!("pr:{pr}"))? {
            if matched.is_some_and(|other| other != id) {
                return Ok(None);
            }
            matched = Some(id);
        }
    }
    Ok(matched)
}

fn reconcile(db: &Connection, repo: &str) -> Result<()> {
    let mut stmt=db.prepare("SELECT id,sha,prs FROM ci_events WHERE repo=? AND digest NOT IN (SELECT digest FROM ci_receipts)
        ORDER BY id DESC LIMIT 4096")?;
    let rows = stmt.query_map([repo], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    for row in rows {
        let (id, commit, prs) = row?;
        let numbers: Vec<i64> = serde_json::from_str(&prs)?;
        let thread = owner(db, repo, &commit, &numbers)?;
        db.execute(
            "UPDATE ci_events SET thread=? WHERE id=? AND thread IS NOT ?",
            params![thread, id, thread],
        )?;
    }
    Ok(())
}

pub(crate) fn claim_created(db: &Connection, thread: i64, repo: &str, number: u64) -> Result<()> {
    let added = db.execute(
        "INSERT OR IGNORE INTO ci_owners(repo,target,thread)
         SELECT repo,?2,?3 FROM ci_repos JOIN threads USING(project)
         WHERE repo=?1 AND enabled AND threads.id=?3",
        params![repo, format!("pr:{number}"), thread],
    )?;
    if added != 0 {
        reconcile(db, repo)?;
    }
    Ok(())
}

impl Store {
    /// Link an exact commit or PR to one thread in its subscribed project.
    /// # Errors
    /// Rejects malformed keys, foreign threads and conflicting ownership.
    pub fn link_alert(&self, thread: i64, repo: &str, key: &str) -> Result<()> {
        let repo = repository(repo)?;
        let key = target(key)?;
        self.write(|db|{
            let count=db.execute("INSERT INTO ci_owners(repo,target,thread)
                SELECT repo,?2,?3 FROM ci_repos JOIN threads USING(project)
                WHERE repo=?1 AND enabled AND threads.id=?3
                ON CONFLICT(repo,target) DO UPDATE SET thread=excluded.thread WHERE thread=excluded.thread",
                params![repo,key,thread])?;
            check(count==1,"Check the project subscription and existing owner")?;
            reconcile(db,&repo)
        })
    }

    pub(super) fn record_failure(&self, event: &Failure, prs: &[i64]) -> Result<usize> {
        let digest = event.digest();
        self.write(|db|{
            let thread=owner(db,&event.repo,&event.commit,prs)?;
            Ok(db.execute("INSERT OR IGNORE INTO ci_events(repo,run,attempt,digest,sha,prs,event,thread)
                SELECT ?1,?2,?3,?4,?5,?6,?7,?8 WHERE EXISTS(SELECT 1 FROM ci_repos WHERE repo=?1 AND enabled)
                AND NOT EXISTS(SELECT 1 FROM ci_receipts WHERE digest=?4)",
                params![event.repo,event.run,event.attempt,digest,event.commit,serde_json::to_string(prs)?,serde_json::to_string(event)?,thread])?)
        })
    }
}

impl Failure {
    pub(super) fn digest(&self) -> String {
        blake3::hash(
            format!("github-actions/{}/{}/{}", self.repo, self.run, self.attempt).as_bytes(),
        )
        .to_hex()
        .to_string()
    }
}

pub(crate) fn origin_repo(address: &str) -> Option<&str> {
    let url = address.trim();
    let path = [
        "https://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ]
    .iter()
    .find_map(|prefix| url.strip_prefix(prefix));
    path.map(|p| p.strip_suffix(".git").unwrap_or(p))
}

fn origin_matches(address: &str, repo: &str) -> bool {
    origin_repo(address).is_some_and(|p| p.eq_ignore_ascii_case(repo))
}

async fn git(root: &str, args: &[&str]) -> Result<String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0");
    exchange(cmd, None).await
}

pub(super) async fn discover(store: &Store, project: i64, repo: &str) -> Result<()> {
    let roots = Store::scope(&store.db()?, project, None)?;
    for root in roots.iter().take(32) {
        if store.verify_directory(project, root).is_err() {
            continue;
        }
        let Ok(remote) = git(root, &["remote", "get-url", "origin"]).await else {
            continue;
        };
        if !origin_matches(&remote, repo) {
            continue;
        }
        let Ok(log) = git(
            root,
            &[
                "reflog",
                "show",
                "-n",
                "512",
                "--format=%H%x00%gs%x00%s",
                "HEAD",
            ],
        )
        .await
        else {
            continue;
        };
        store.write(|db| {
            let mut changed=false;
            for line in log.lines().take(512){
                if let Some((commit,tag))=provenance(line) {
                    let count=db.execute("INSERT OR IGNORE INTO ci_owners(repo,target,thread)
                        SELECT ?1,?2,t.thread FROM ci_turns t JOIN threads h ON h.id=t.thread
                        JOIN ci_repos r ON r.project=h.project WHERE t.tag=?3 AND r.repo=?1 AND r.enabled",
                        params![repo,commit,tag])?;
                    changed |= count>0;
                }
            }
            if changed {reconcile(db,repo)?}
            Ok(())
        })?;
    }
    Ok(())
}

fn provenance(line: &str) -> Option<(&str, &str)> {
    let (commit, body) = line.split_once('\0')?;
    let (action, subject) = body.split_once('\0')?;
    let (tag, message) = action
        .strip_prefix("p3code/")
        .or_else(|| action.strip_prefix("tasto/"))
        .or_else(|| action.strip_prefix("pbraincode/"))?
        .split_once(": ")?;
    (sha(commit) && tag.len() == 32 && !subject.is_empty() && subject == message)
        .then_some((commit, tag))
}

#[test]
fn reflog_ownership_survives_the_rename() {
    let commit = "a".repeat(40);
    let tag = "b".repeat(32);
    for prefix in ["p3code", "tasto", "pbraincode"] {
        let line = format!("{commit}\0{prefix}/{tag}: change\0change");
        assert_eq!(provenance(&line), Some((commit.as_str(), tag.as_str())));
    }
}
