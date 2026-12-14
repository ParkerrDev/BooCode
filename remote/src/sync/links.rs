use super::{Peer, Report, Shared, Store, blocking};
use crate::{grants, link::Scope};
use anyhow::{Context, Result, ensure};
use axum::{
    Extension, Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use omarchycode::github::sharing::{Proposal, Receipt, Share};
use serde::{Deserialize, Serialize};

pub(crate) const PATH: &str = "/v2/sync/github";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Offers {
    workspace: String,
    channels: Vec<Channel>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Channel {
    pub code: String,
    pub round: i64,
}

fn device(grant: Option<Extension<Scope>>, headers: &HeaderMap) -> Result<String, StatusCode> {
    if !matches!(grant, Some(Extension(Scope::Sync))) {
        return Err(StatusCode::FORBIDDEN);
    }
    grants::digest(headers).ok_or(StatusCode::UNAUTHORIZED)
}

pub(super) async fn offers(
    State(s): State<Shared>,
    grant: Option<Extension<Scope>>,
    headers: HeaderMap,
) -> Result<Json<Offers>, StatusCode> {
    let peer = device(grant, &headers)?;
    blocking(&s, move |store| {
        let channels = store
            .link_shares(Some(&peer))?
            .into_iter()
            .filter(|row| row.device.is_some())
            .map(|row| Channel {
                code: row.channel,
                round: row.round,
            })
            .collect();
        Ok::<_, anyhow::Error>(Offers {
            workspace: grants::workspace(&store)?,
            channels,
        })
    })
    .await
    .map(Json)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Input {
    workspace: String,
    proposal: Proposal,
}

pub(super) async fn exchange(
    State(s): State<Shared>,
    grant: Option<Extension<Scope>>,
    headers: HeaderMap,
    Json(input): Json<Input>,
) -> Result<Json<Receipt>, StatusCode> {
    let peer = device(grant, &headers)?;
    blocking(&s, move |store| {
        ensure!(
            input.workspace == grants::workspace(&store)?,
            "Different workspace"
        );
        Ok::<_, anyhow::Error>(store.exchange_links(&peer, &input.proposal)?)
    })
    .await
    .map(Json)
}

impl Peer {
    fn paired_device(&self) -> Result<String> {
        ensure!(self.expected.is_some(), "Choose a paired sync profile");
        Ok(grants::fingerprint(self.auth.to_str()?))
    }

    pub(crate) async fn channels(&self) -> Result<Vec<Channel>> {
        let workspace = self
            .expected
            .as_ref()
            .context("Choose a paired sync profile")?;
        let request = self.client.get(self.origin.join(PATH)?);
        let reply: Offers = self.request(request, 16384).await?;
        ensure!(
            &reply.workspace == workspace && reply.channels.len() <= 64,
            "Unexpected workspace or channel list"
        );
        for item in &reply.channels {
            ensure!(
                item.code.len() == 16
                    && item.code.bytes().all(|b| b.is_ascii_hexdigit())
                    && item.round >= 0,
                "Invalid shared channel"
            );
        }
        Ok(reply.channels)
    }

    pub(crate) async fn join(&self, store: &Store, thread: i64, code: &str) -> Result<()> {
        let peer = self.paired_device()?;
        ensure!(
            self.channels()
                .await?
                .iter()
                .any(|c| c.code == code && c.round == 0),
            "Choose an unused offer from this device"
        );
        store.join_links(thread, &peer, code)?;
        Ok(())
    }

    async fn transfer(&self, store: &Store, peer: &str, share: &Share) -> Result<()> {
        let workspace = self.expected.clone().context("Choose a paired profile")?;
        let proposal = store.propose_links(peer, &share.channel)?;
        let reply: Receipt = self
            .post(
                PATH,
                &Input {
                    workspace,
                    proposal,
                },
            )
            .await
            .context("GitHub link sync failed. Check both link lists and the share, then retry.")?;
        ensure!(share.channel == reply.channel, "Unexpected GitHub share");
        store.accept_links(peer, &reply)?;
        Ok(())
    }

    pub(crate) async fn sync_links(
        &self,
        store: &Store,
        report: &mut Report,
        thread: Option<i64>,
    ) -> Result<()> {
        let peer = self.paired_device()?;
        let shares = store
            .link_shares(Some(&peer))?
            .into_iter()
            .filter(|row| row.device.is_none() && thread.is_none_or(|id| row.thread == id))
            .collect::<Vec<_>>();
        if shares.is_empty() {
            ensure!(
                thread.is_none(),
                "This thread has no link list for the selected profile"
            );
            return Ok(());
        }
        let channels = self.channels().await?;
        for share in shares {
            if !channels.iter().any(|c| c.code == share.channel) {
                report.missing_links = report.missing_links.saturating_add(1);
                continue;
            }
            if share.pending {
                self.transfer(store, &peer, &share).await?;
            }
            self.transfer(store, &peer, &share).await?;
            report.link_lists = report.link_lists.saturating_add(1);
        }
        Ok(())
    }
}
