use anyhow::{Result, ensure};
use omarchycode::{
    Settings, Store,
    interface::receipt::{Commit, Side, Stamp},
};
use serde::{Deserialize, Serialize};

use super::state::{Checkpoint, Identity};

mod review;
pub use review::{Conflict, Resolve};

impl Resolve {
    pub(super) fn merge(
        self,
        baseline: &Settings,
        local: &Settings,
        peer: &Settings,
    ) -> Result<Settings> {
        Ok(Settings {
            theme: self.field("theme", &baseline.theme, &local.theme, &peer.theme)?,
            provider: self.field(
                "provider",
                &baseline.provider,
                &local.provider,
                &peer.provider,
            )?,
        })
    }
}

pub fn available(store: &Store, settings: &Settings) -> Result<bool> {
    match &settings.provider {
        Some(name) => Ok(store
            .profiles()?
            .iter()
            .any(|profile| profile.name == *name)),
        None => Ok(true),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hello {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipts: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_projects: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_versions: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface: Option<omarchycode::interface::Snapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_receipts: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threads: Option<u8>,
    pub id: Identity,
    pub settings: Settings,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stamp: Option<Stamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface: Option<omarchycode::interface::Snapshot>,
    pub id: Identity,
    pub expected: Settings,
    pub next: Settings,
}

impl Proposal {
    pub fn apply(mut self, store: &Store) -> Result<bool> {
        let supported = available(store, &self.next)?;
        if !supported {
            self.next.provider.clone_from(&self.expected.provider);
        }
        ensure!(
            match self.stamp {
                None =>
                    store.apply_preferences(&self.expected, &self.next, self.interface.as_ref())?,
                Some(stamp) => store.commit_preferences(
                    &self.expected,
                    &self.next,
                    self.interface.as_ref(),
                    Commit {
                        side: Side::Receiver,
                        stamp,
                        accepted_provider: supported
                    },
                )?,
            },
            "Settings changed during sync. Run sync again."
        );
        Ok(supported)
    }
}

impl super::Peer {
    pub async fn preferences(
        &self,
        store: &Store,
        checkpoint: &mut Checkpoint,
        hello: Hello,
        resolve: Resolve,
    ) -> Result<bool> {
        let local = store.settings()?;
        let ui = hello
            .interface
            .as_ref()
            .map(|_| store.interface())
            .transpose()?;
        let resolve = resolve.for_pair((
            &local,
            &ui,
            &hello.settings,
            &hello.interface,
            hello.id,
            &checkpoint.position.agreed,
        ))?;
        let updates = super::interface::merge(ui, checkpoint, hello.interface.clone(), resolve)?;
        let agreed = &mut checkpoint.position.agreed;
        if local == hello.settings && updates.is_none() {
            if *agreed != local {
                *agreed = local;
                checkpoint.save()?;
            }
            return Ok(true);
        }
        let next = resolve.merge(agreed, &local, &hello.settings)?;
        let interface = hello
            .interface
            .as_ref()
            .zip(updates.as_ref())
            .map(|(peer, pair)| omarchycode::interface::Snapshot {
                revision: peer.revision,
                value: pair.local.value.clone(),
            });
        let plan =
            super::receipt::Plan::prepare(store, checkpoint, &hello, (local, next), updates)?;
        let proposal = Proposal {
            stamp: plan.stamp,
            interface,
            id: hello.id,
            expected: hello.settings,
            next: plan.target(),
        };
        let accepted: bool = self.post(super::SYNC, &proposal).await?;
        plan.complete(store, checkpoint, accepted)
    }
}
