// The sender journals its plan before the request. A receipt on either machine
// is committed in the same SQLite transaction as the corresponding changes.
use super::{
    Checkpoint, Peer, Resolve, Shared, blocking, identity, interface, settings, state::Identity,
};
use anyhow::{Result, ensure};
use axum::{Json, extract::State, http::StatusCode};
use omarchycode::{
    Settings, Store,
    interface::{
        Interface, Snapshot,
        receipt::{Commit, Side, Stamp},
    },
};
use serde::{Deserialize, Serialize};
use std::{fs::File, io::Read};

pub(crate) const PATH: &str = "/v2/sync/receipt";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Lookup {
    id: Identity,
    stamp: Stamp,
}

pub(super) async fn settle(
    State(s): State<Shared>,
    Json(query): Json<Lookup>,
) -> Result<Json<Option<bool>>, StatusCode> {
    blocking(&s, move |store| {
        ensure!(
            identity(&store)? == query.id,
            "Different settings workspace"
        );
        Ok::<_, anyhow::Error>(store.settle_preferences(Side::Receiver, query.stamp)?)
    })
    .await
    .map(Json)
}

fn pair(store: &Store, peer: Identity) -> Result<[u8; 32]> {
    let mut hash = blake3::Hasher::new();
    hash.update(b"P3 preferences v1");
    hash.update(&identity(store)?);
    hash.update(&peer);
    Ok(*hash.finalize().as_bytes())
}

fn stamp(store: &Store, peer: Identity) -> Result<Stamp> {
    let pair = pair(store, peer)?;
    let last = store.preference_receipt(Side::Sender, &pair)?;
    let previous = last.map_or([0; 16], |r| r.request);
    let mut request = [0; 16];
    File::open("/dev/urandom")?.read_exact(&mut request)?;
    ensure!(
        request != [0; 16] && request != previous,
        "Invalid settings request"
    );
    Ok(Stamp {
        pair,
        previous,
        request,
    })
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Display {
    original: Interface,
    target: Snapshot,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    pub stamp: Option<Stamp>,
    local: Settings,
    target: Settings,
    display: Option<Display>,
    known: bool,
}

impl Plan {
    pub fn prepare(
        store: &Store,
        checkpoint: &Checkpoint,
        hello: &settings::Hello,
        settings: (Settings, Settings),
        display: Option<interface::Pair>,
    ) -> Result<Self> {
        let (local, mut target) = settings;
        let known = settings::available(store, &target)?;
        if !known {
            target.provider.clone_from(&hello.settings.provider);
        }
        let stamp = (hello.receipts == Some(1))
            .then(|| stamp(store, hello.id))
            .transpose()?;
        let plan = Self {
            stamp,
            local,
            target,
            known,
            display: display.map(|p| Display {
                original: p.original,
                target: p.local,
            }),
        };
        if stamp.is_some() {
            checkpoint.stage(&plan)?;
        }
        Ok(plan)
    }

    pub fn target(&self) -> Settings {
        self.target.clone()
    }

    // Rebase changes made on this device since the original send. Only values
    // that actually changed locally can override the earlier agreement.
    fn rebase(
        &self,
        store: &Store,
        target: &Settings,
    ) -> Result<(Settings, Settings, Option<Snapshot>)> {
        let current = store.settings()?;
        let next = Resolve::Local.merge(&self.local, &current, target)?;
        let mut snapshot = None;
        if let Some(ui) = &self.display {
            let mut now = store.interface()?;
            now.value =
                interface::combine(&ui.original, &now.value, &ui.target.value, Resolve::Local)?;
            snapshot = Some(now);
        }
        Ok((current, next, snapshot))
    }

    fn apply(&self, store: &Store, accepted: bool, recover: bool) -> Result<bool> {
        // The sender can disable a profile while the proposal is in flight.
        // Keep the last shared provider until both computers accept the new one.
        let shared = accepted && self.known && settings::available(store, &self.target)?;
        let mut target = self.target.clone();
        if !shared {
            target.provider.clone_from(&self.local.provider);
        }
        let (old, next, snapshot) = if recover {
            self.rebase(store, &target)?
        } else {
            (
                self.local.clone(),
                target,
                self.display.as_ref().map(|d| d.target.clone()),
            )
        };
        let applied = match self.stamp {
            Some(token) => store.commit_preferences(
                &old,
                &next,
                snapshot.as_ref(),
                Commit {
                    side: Side::Sender,
                    stamp: token,
                    accepted_provider: shared,
                },
            )?,
            None => store.apply_preferences(&old, &next, snapshot.as_ref())?,
        };
        ensure!(
            applied,
            "Local settings changed during sync. Run sync again."
        );
        Ok(shared)
    }

    fn save(self, checkpoint: &mut Checkpoint, accepted: bool) -> Result<bool> {
        let shared = self.known && accepted;
        checkpoint.position.agreed.theme = self.target.theme;
        if shared {
            checkpoint.position.agreed.provider = self.target.provider;
        }
        if let Some(ui) = self.display {
            checkpoint.save_interface(&ui.target.value)?;
        }
        checkpoint.save()?;
        if self.stamp.is_some() {
            checkpoint.finish()?;
        }
        Ok(shared)
    }

    pub fn complete(
        self,
        store: &Store,
        checkpoint: &mut Checkpoint,
        accepted: bool,
    ) -> Result<bool> {
        let shared = self.apply(store, accepted, false)?;
        self.save(checkpoint, shared)
    }
}

impl Peer {
    pub(super) async fn recover(
        &self,
        store: &Store,
        checkpoint: &mut Checkpoint,
        hello: &settings::Hello,
    ) -> Result<bool> {
        let Some(plan) = checkpoint.pending()? else {
            return Ok(false);
        };
        let token = plan
            .stamp
            .ok_or_else(|| anyhow::anyhow!("Missing settings stamp"))?;
        ensure!(
            token.pair == pair(store, hello.id)?,
            "Settings recovery belongs to another workspace"
        );
        let last = store.preference_receipt(Side::Sender, &token.pair)?;
        let saved = last.filter(|r| r.request == token.request);
        let outcome = if let Some(done) = saved {
            done.accepted_provider
        } else {
            ensure!(
                hello.receipts == Some(1),
                "Reconnect to the updated gateway to recover settings"
            );
            let query = Lookup {
                id: hello.id,
                stamp: token,
            };
            let result: Option<bool> = self.post(PATH, &query).await?;
            if let Some(accepted) = result {
                Some(plan.apply(store, accepted, true)?)
            } else {
                store.settle_preferences(Side::Sender, token)?;
                None
            }
        };
        if let Some(accepted) = outcome {
            plan.save(checkpoint, accepted)?;
        } else {
            checkpoint.finish()?;
        }
        Ok(true)
    }
}
