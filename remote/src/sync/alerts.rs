use super::{Checkpoint, Peer, Shared, Store, blocking, identity, state::Identity};
use anyhow::{Result, ensure};
use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};

pub(super) const PATH: &str = "/v2/sync/alerts";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Exchange {
    id: Identity,
    after: i64,
    keys: Vec<String>,
}

pub(super) async fn exchange(
    State(s): State<Shared>,
    Json(page): Json<Exchange>,
) -> Result<Json<Vec<(i64, String)>>, StatusCode> {
    blocking(&s, move |store| {
        ensure!(
            identity(&store)? == page.id && page.after >= 0,
            "Invalid alert cursor"
        );
        store.import_alert_receipts(&page.keys)?;
        Ok::<_, anyhow::Error>(store.alert_receipts(page.after)?)
    })
    .await
    .map(Json)
}

impl Peer {
    pub(super) async fn sync_alerts(
        &self,
        store: &Store,
        id: Identity,
        checkpoint: &Checkpoint,
    ) -> Result<()> {
        let mut position = checkpoint.alerts()?;
        for _ in 0..128 {
            let (sent, received) = position;
            let local = store.alert_receipts(sent)?;
            let request = Exchange {
                id,
                after: received,
                keys: local.iter().map(|(_, s)| s.clone()).collect(),
            };
            let remote: Vec<(i64, String)> = self.post(PATH, &request).await?;
            ensure!(remote.len() <= 256, "Oversized alert receipt page");
            let mut cursor = received;
            for (n, _) in &remote {
                ensure!(*n > cursor, "Invalid alert receipt sequence");
                cursor = *n;
            }
            if local.is_empty() && remote.is_empty() {
                return Ok(());
            }
            let keys: Vec<_> = remote.iter().map(|(_, s)| s.clone()).collect();
            store.import_alert_receipts(&keys)?;
            let uploaded = local.last().map_or(sent, |(n, _)| *n);
            position = (uploaded, cursor);
            checkpoint.save_alerts(position)?;
            if remote.len() < 256 && local.len() < 256 {
                return Ok(());
            }
        }
        anyhow::bail!("More receipts remain. Resume sync.")
    }
}
