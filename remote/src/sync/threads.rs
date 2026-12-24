//! What each paired computer is working on. A computer tells the others the
//! names and states of its latest threads, never what was said in them.
use super::{Peer, Shared, Store, blocking, identity, state::Identity};
use crate::grants::{database, digest, workspace};
use anyhow::{Result, ensure};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;

pub(crate) const PATH: &str = "/v2/sync/threads";
/// Threads one computer tells about, and letters in one of their names.
const MOST: usize = 60;
const NAME: usize = 200;
/// Computers whose list is kept, and for how many days without a new one.
const COMPUTERS: i64 = 32;
const DAYS: i64 = 30;

const TABLE: &str = "CREATE TABLE IF NOT EXISTS elsewhere(
    device TEXT PRIMARY KEY, digest TEXT, name TEXT NOT NULL, threads TEXT NOT NULL, at INTEGER NOT NULL)";

/// A thread on another computer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Away {
    pub id: i64,
    pub title: String,
    pub project: String,
    pub provider: String,
    pub status: String,
    /// Unix seconds of its last message or tool.
    pub active: Option<i64>,
}

/// One computer's latest threads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Elsewhere {
    /// Its workspace, as pairings name it.
    pub device: String,
    /// What it calls itself.
    pub name: String,
    /// When it told them, in Unix seconds.
    pub at: i64,
    pub threads: Vec<Away>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Exchange {
    id: Identity,
    from: String,
    name: String,
    threads: Vec<Away>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Reply {
    name: String,
    threads: Vec<Away>,
}

fn short(words: &str) -> String {
    let flat = words.chars().take(NAME);
    flat.map(|c| if c.is_control() { ' ' } else { c }).collect()
}

fn own_name() -> String {
    let url = crate::local_name().unwrap_or_default();
    let host = url.strip_prefix("https://").unwrap_or(&url);
    short(host.strip_suffix(".local").unwrap_or(host))
}

/// The threads worked on last here. Side threads, archived ones and those
/// nobody wrote in stay out.
fn latest(store: &Store) -> Result<Vec<Away>> {
    let now = store.snapshot()?;
    let facts = store.sidebar()?.threads;
    let mut found: Vec<Away> = now
        .threads
        .iter()
        .filter(|t| t.parent.is_none())
        .filter_map(|t| {
            let known = facts.get(&t.id)?;
            let project = now.projects.iter().find(|p| p.id == t.project)?;
            (!known.blank && known.archived.is_none()).then(|| Away {
                id: t.id,
                title: short(&t.title),
                project: short(&project.name),
                provider: short(&t.provider),
                status: t.status.clone(),
                active: known.active,
            })
        })
        .collect();
    found.sort_by_key(|t| Reverse((t.active, t.id)));
    found.truncate(MOST);
    Ok(found)
}

fn tidy(threads: Vec<Away>) -> Vec<Away> {
    let clean = |t: Away| Away {
        title: short(&t.title),
        project: short(&t.project),
        provider: short(&t.provider),
        status: short(&t.status),
        ..t
    };
    threads.into_iter().take(MOST).map(clean).collect()
}

fn open(store: &Store) -> Result<Connection> {
    let db = database(store)?;
    db.execute_batch(TABLE)?;
    Ok(db)
}

/// Keeps a list. One that came in through a grant goes when the grant does.
fn keep(store: &Store, list: Elsewhere, grant: Option<&str>) -> Result<()> {
    let db = open(store)?;
    let paired = |digest: &str| {
        let ask = "SELECT EXISTS(SELECT 1 FROM devices WHERE digest=?)";
        db.query_row(ask, [digest], |r| r.get::<_, bool>(0))
    };
    if let Some(grant) = grant
        && !paired(grant)?
    {
        return Ok(());
    }
    let threads = serde_json::to_string(&tidy(list.threads))?;
    let changed = db.execute(
        "INSERT INTO elsewhere(device,digest,name,threads,at) SELECT ?1,?2,?3,?4,unixepoch()
         WHERE EXISTS(SELECT 1 FROM elsewhere WHERE device=?1) OR (SELECT count(*) FROM elsewhere)<?5
         ON CONFLICT(device) DO UPDATE SET digest=excluded.digest,name=excluded.name,
         threads=excluded.threads,at=excluded.at",
        params![list.device, grant, short(&list.name), threads, COMPUTERS],
    )?;
    if changed > 0 {
        // Open windows read the workspace again when this file changes.
        std::fs::write(store.directory().join("changed"), b"")?;
    }
    Ok(())
}

/// The latest threads of every computer that is still paired.
/// # Errors
/// Reports failures reading the pairing database.
pub fn elsewhere(store: &Store) -> Result<Vec<Elsewhere>> {
    if !store.directory().join("pairing.db").exists() {
        return Ok(Vec::new());
    }
    let db = open(store)?;
    let mut rows = db.prepare(
        "SELECT device,name,threads,at FROM elsewhere WHERE at>unixepoch()-?1*86400
         AND (digest IS NULL OR digest IN (SELECT digest FROM devices)) ORDER BY name LIMIT ?2",
    )?;
    let found = rows.query_map([DAYS, COMPUTERS], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get(3)?))
    })?;
    let mut lists = Vec::new();
    for row in found {
        let (device, name, threads, at) = row?;
        lists.push(Elsewhere {
            device,
            name,
            at,
            threads: serde_json::from_str(&threads).unwrap_or_default(),
        });
    }
    Ok(lists)
}

/// Drop what a computer told once it is no longer paired.
/// # Errors
/// Reports failures updating the pairing database.
pub fn forget_elsewhere(store: &Store, device: &str) -> Result<()> {
    open(store)?.execute("DELETE FROM elsewhere WHERE device=?", [device])?;
    Ok(())
}

pub(super) async fn exchange(
    State(s): State<Shared>,
    headers: HeaderMap,
    Json(page): Json<Exchange>,
) -> Result<Json<Reply>, StatusCode> {
    let grant = digest(&headers);
    blocking(&s, move |store| {
        ensure!(identity(&store)? == page.id, "Different workspace");
        let named = page.from.len() == 32 && page.from.bytes().all(|b| b.is_ascii_hexdigit());
        ensure!(named && page.from != workspace(&store)?, "Invalid computer");
        let list = Elsewhere {
            device: page.from,
            name: page.name,
            threads: page.threads,
            ..Elsewhere::default()
        };
        keep(&store, list, grant.as_deref())?;
        Ok::<_, anyhow::Error>(Reply {
            name: own_name(),
            threads: latest(&store)?,
        })
    })
    .await
    .map(Json)
}

impl Peer {
    pub(super) async fn sync_threads(&self, store: &Store, id: Identity) -> Result<()> {
        let request = Exchange {
            id,
            from: workspace(store)?,
            name: own_name(),
            threads: latest(store)?,
        };
        let reply: Reply = self.post(PATH, &request).await?;
        let list = Elsewhere {
            device: format!("{:032x}", u128::from_be_bytes(id)),
            name: reply.name,
            threads: reply.threads,
            ..Elsewhere::default()
        };
        keep(store, list, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn away(title: &str) -> Away {
        Away {
            title: title.into(),
            ..Away::default()
        }
    }

    #[test]
    fn a_list_goes_with_the_grant_it_came_through() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        assert_eq!(elsewhere(&store)?, []);
        let list = |device: &str, title: &str| Elsewhere {
            device: device.into(),
            name: "Laptop".into(),
            threads: vec![away(title)],
            ..Elsewhere::default()
        };
        keep(&store, list("a", "Unknown grant"), Some("gone"))?;
        assert_eq!(elsewhere(&store)?, []);
        keep(&store, list("b", "Fix\nlogin"), None)?;
        keep(&store, list("b", "Fix\nthe login"), None)?;
        let found = elsewhere(&store)?;
        let [one] = found.as_slice() else {
            anyhow::bail!("Expected one computer, found {}", found.len())
        };
        assert_eq!(one.threads, [away("Fix the login")]);
        forget_elsewhere(&store, "b")?;
        assert_eq!(elsewhere(&store)?, []);
        Ok(())
    }

    #[test]
    fn only_written_threads_are_told() -> Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::write(
            dir.path().join("providers.json"),
            r#"[{"name":"Echo","command":"cat","args":[]}]"#,
        )?;
        let store = Store::at(dir.path())?;
        store.thread(1, "Echo", None)?;
        let named = store.thread(1, "Echo", None)?;
        store.rename_thread(named, "Plan the trip")?;
        let told = latest(&store)?;
        assert_eq!(told.len(), 1);
        assert!(told.iter().all(|t| t.id == named && t.provider == "Echo"));
        Ok(())
    }
}
