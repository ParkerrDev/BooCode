use super::{Failure, Result, Store, check, invalid, repository, routes, sha};
use crate::rpc::exchange;
use serde_json::Value;
use tokio::process::Command;

fn label(value: Option<&Value>) -> Option<String> {
    let raw = value?.as_str()?;
    let text: String = raw
        .chars()
        .take(96)
        .map(|c| {
            if c.is_alphanumeric() || "._-/ ()+:".contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect();
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!clean.is_empty()).then_some(clean)
}

pub(crate) async fn get(url: &str, filter: &str) -> Result<Value> {
    let mut cmd = Command::new("gh");
    cmd.args([
        "api",
        "--hostname",
        "github.com",
        "--method",
        "GET",
        url,
        "--jq",
        filter,
    ])
    .env("GH_PROMPT_DISABLED", "1")
    .env("GH_NO_UPDATE_NOTIFIER", "1");
    let body = exchange(cmd, None).await?;
    Ok(serde_json::from_str(&body)?)
}

fn positive(row: &Value, key: &str) -> Option<i64> {
    row.get(key)?.as_i64().filter(|v| *v > 0)
}

fn updated(run: &Value) -> Option<i64> {
    let time = run.get("updated_at")?.as_str()?;
    let updated =
        time::OffsetDateTime::parse(time, &time::format_description::well_known::Rfc3339).ok()?;
    Some(updated.unix_timestamp())
}

fn parse(repo: &str, run: &Value, since: i64) -> Option<(Failure, Vec<i64>)> {
    if run.get("status")?.as_str()? != "completed"
        || !matches!(
            run.get("conclusion")?.as_str()?,
            "failure" | "timed_out" | "startup_failure"
        )
        || !run
            .pointer("/repository/full_name")?
            .as_str()?
            .eq_ignore_ascii_case(repo)
    {
        return None;
    }
    let commit = run.get("head_sha")?.as_str()?.to_ascii_lowercase();
    if updated(run)? < since || !sha(&commit) {
        return None;
    }
    let id = positive(run, "id")?;
    let attempt = positive(run, "run_attempt")?;
    let prs = run
        .get("pull_requests")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(64)
        .filter_map(|pr| positive(pr, "number"))
        .collect();
    Some((
        Failure {
            repo: repo.to_owned(),
            branch: label(run.get("head_branch")).unwrap_or_else(|| "unknown".into()),
            commit,
            workflow: label(run.get("name")).unwrap_or_else(|| "unnamed workflow".into()),
            job: None,
            run: id,
            attempt,
            link: format!("https://github.com/{repo}/actions/runs/{id}/attempts/{attempt}"),
        },
        prs,
    ))
}

async fn failed_job(event: &Failure) -> Option<String> {
    let url = format!(
        "repos/{}/actions/runs/{}/attempts/{}/jobs?per_page=100",
        event.repo, event.run, event.attempt
    );
    let jobs = get(&url, "[.jobs[] | {name,conclusion}]").await.ok()?;
    jobs.as_array()?.iter().take(100).find_map(|j| {
        matches!(
            j.get("conclusion")?.as_str()?,
            "failure" | "timed_out" | "startup_failure"
        )
        .then(|| label(j.get("name")))
        .flatten()
    })
}

async fn ingest(store: &Store, repo: &str, list: &[Value], since: i64) -> Result<usize> {
    let db = store.db()?;
    let mut count = 0usize;
    for row in list.iter().take(100).rev() {
        let Some((mut failure, prs)) = parse(repo, row, since) else {
            continue;
        };
        if db.query_row("SELECT EXISTS(SELECT 1 FROM ci_events WHERE digest=?1 UNION ALL SELECT 1 FROM ci_receipts WHERE digest=?1)",
            [failure.digest()], |r|r.get::<_,bool>(0))? {continue}
        failure.job = failed_job(&failure).await;
        count = count.saturating_add(store.record_failure(&failure, &prs)?);
    }
    Ok(count)
}

pub(super) async fn poll(
    store: &Store,
    repo: &str,
    project: i64,
    since: i64,
    scan: i64,
) -> Result<usize> {
    check(repository(repo)? == repo, "Invalid repository")?;
    routes::discover(store, project, repo).await?;
    let mut count = 0usize;
    for page in 1..=10 {
        let url = format!("repos/{repo}/actions/runs?status=completed&per_page=100&page={page}");
        let runs = get(&url, "[.workflow_runs[] | {id,run_attempt,status,conclusion,name,head_branch,head_sha,updated_at,
            repository:{full_name:.repository.full_name},pull_requests:[.pull_requests[]? | {number}]}]").await?;
        let list = runs
            .as_array()
            .ok_or_else(|| invalid("Invalid workflow list"))?;
        count = count.saturating_add(ingest(store, repo, list, since).await?);
        if list.len() < 100 || !list.iter().take(100).filter_map(updated).any(|t| t >= scan) {
            break;
        }
    }
    Ok(count)
}
