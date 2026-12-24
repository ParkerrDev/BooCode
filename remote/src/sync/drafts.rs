use super::{Checkpoint, Peer, Shared, Store, blocking, identity, state::Identity};
use anyhow::{Result, ensure};
use axum::{Json, extract::State, http::StatusCode};
use omarchycode::drafts::Change;
use serde::{Deserialize, Serialize};

pub(crate) const PATH: &str = "/v2/sync/drafts";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Exchange {
    id: Identity,
    projects: Vec<String>,
    after: i64,
    sent: i64,
    changes: Vec<Change>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    versions: Option<u8>,
}

fn changes(store: &Store, projects: &[String], after: i64, versions: bool) -> Result<Vec<Change>> {
    let mut rows = store.draft_changes(projects, after)?;
    if !versions {
        for row in &mut rows {
            row.family = None;
        }
    }
    Ok(rows)
}

pub(super) async fn exchange(
    State(s): State<Shared>,
    Json(page): Json<Exchange>,
) -> Result<Json<Vec<Change>>, StatusCode> {
    blocking(&s, move |store| {
        ensure!(
            identity(&store)? == page.id && page.after >= 0,
            "Invalid draft workspace or cursor"
        );
        let out = changes(&store, &page.projects, page.after, page.versions == Some(1))?;
        store.import_drafts(&page.projects, page.sent, &page.changes)?;
        Ok::<_, anyhow::Error>(out)
    })
    .await
    .map(Json)
}

impl Peer {
    pub(super) async fn sync_drafts(
        &self,
        store: &Store,
        id: Identity,
        checkpoint: &Checkpoint,
        capabilities: (&[String], bool),
    ) -> Result<()> {
        let (remote, versions) = capabilities;
        ensure!(
            remote.len() <= 2048 && remote.windows(2).all(|v| v.first() < v.last()),
            "Unexpected projects"
        );
        let mut projects = store.draft_projects()?;
        projects.retain(|name| remote.binary_search(name).is_ok());
        let group = blake3::hash(&serde_json::to_vec(&(versions, &projects))?)
            .to_hex()
            .to_string();
        let (mut sent, mut received) = checkpoint.drafts(&group)?;
        for _ in 0..128 {
            let changes = changes(store, &projects, sent, versions)?;
            let uploaded = changes.last().map_or(sent, |row| row.seq);
            let request = Exchange {
                id,
                projects: projects.clone(),
                after: received,
                sent,
                changes,
                versions: versions.then_some(1),
            };
            let incoming: Vec<Change> = self.post(PATH, &request).await?;
            if request.changes.is_empty() && incoming.is_empty() {
                return Ok(());
            }
            received = store.import_drafts(&projects, received, &incoming)?;
            sent = uploaded;
            checkpoint.save_drafts(&group, sent, received)?;
        }
        anyhow::bail!("More saved drafts remain. Resume sync.")
    }
}
