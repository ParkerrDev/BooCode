use super::{OptionalExtension, Result, Store, check, clean, invalid, params};
use crate::alerts::{get, sha};
use serde_json::Value;

fn commits(raw: &Value) -> Result<Vec<(String, String)>> {
    let list = raw
        .as_array()
        .ok_or_else(|| invalid("Missing upstream commits"))?;
    check(list.len() <= 100, "Unexpected page size")?;
    list.iter()
        .map(|item| {
            let id = crate::rpc::string(item, "sha")?;
            check(sha(id), "Invalid upstream commit")?;
            let title = crate::rpc::string(item, "title")?;
            Ok((
                id.to_owned(),
                clean(title.lines().next().unwrap_or_default(), 180),
            ))
        })
        .collect()
}

pub(super) async fn collect(store: &Store, repo: &str, branch: &str) -> Result<usize> {
    let prior = store
        .db()?
        .query_row("SELECT tip FROM upstream_heads WHERE repo=?", [repo], |r| {
            r.get::<_, String>(0)
        })
        .optional()?;
    let url = format!("repos/{repo}/commits?sha={branch}&per_page=1");
    let latest = commits(&get(&url, "[.[] | {sha,title:.commit.message}]").await?)?;
    let (tip, _) = latest.first().ok_or_else(|| invalid("No commits found"))?;
    let tip = tip.clone();
    if prior.as_ref() == Some(&tip) {
        return Ok(0);
    }
    let rows = if let Some(base) = &prior {
        check(sha(base), "Invalid checkpoint")?;
        compare(repo, base, &tip).await?
    } else {
        latest
    };
    store.write(|db| {
        let mut n = 0usize;
        for (hash, title) in &rows {
            n = n.saturating_add(db.execute(
                "INSERT OR IGNORE INTO upstream_reviews(repo,sha,title) VALUES(?,?,?)",
                params![repo, hash, title],
            )?);
        }
        db.execute(
            "INSERT OR REPLACE INTO upstream_heads(repo,tip) VALUES(?,?)",
            params![repo, tip],
        )?;
        Ok(n)
    })
}

async fn compare(repo: &str, base: &str, tip: &str) -> Result<Vec<(String, String)>> {
    let mut rows = Vec::new();
    for page in 1..=32 {
        let url = format!("repos/{repo}/compare/{base}...{tip}?per_page=100&page={page}");
        let raw = get(
            &url,
            "{status,total_commits,commits:[.commits[]|{sha,title:.commit.message}]}",
        )
        .await?;
        check(
            crate::rpc::string(&raw, "status")? == "ahead",
            "Upstream history changed",
        )?;
        let total = raw
            .get("total_commits")
            .and_then(Value::as_u64)
            .ok_or_else(|| invalid("Missing commit count"))?;
        let batch = commits(
            raw.get("commits")
                .ok_or_else(|| invalid("Missing commits"))?,
        )?;
        check(!batch.is_empty(), "Incomplete comparison")?;
        rows.extend(batch);
        if u64::try_from(rows.len()).ok() == Some(total)
            && rows.last().is_some_and(|(id, _)| id == tip)
        {
            let unique = rows
                .iter()
                .map(|(id, _)| id)
                .collect::<std::collections::BTreeSet<_>>();
            check(unique.len() == rows.len(), "Duplicate comparison page")?;
            return Ok(rows);
        }
    }
    Err(invalid("Comparison exceeds 3200 commits"))
}
