use anyhow::{Result, bail, ensure};
use omarchycode::{Settings, Store};
use serde::{Deserialize, Serialize};

use super::state::{Checkpoint, Identity};

#[derive(Clone, Copy)]
pub enum Resolve {
    Stop,
    Local,
    Remote,
}

impl Resolve {
    fn field<T: Clone + Eq>(self, name: &str, base: &T, local: &T, remote: &T) -> Result<T> {
        if local == remote || remote == base {
            return Ok(local.clone());
        }
        if local == base {
            return Ok(remote.clone());
        }
        match self {
            Self::Local => Ok(local.clone()),
            Self::Remote => Ok(remote.clone()),
            Self::Stop => bail!(
                "Both devices changed {name}. Review settings, then rerun sync with --prefer-local or --prefer-remote."
            ),
        }
    }

    pub fn merge(self, baseline: &Settings, local: &Settings, peer: &Settings) -> Result<Settings> {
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
    pub alert_receipts: Option<u8>,
    pub id: Identity,
    pub settings: Settings,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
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
            store.compare_exchange_settings(&self.expected, &self.next)?,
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
        let agreed = &mut checkpoint.position.agreed;
        if local == hello.settings {
            if *agreed != local {
                *agreed = local;
                checkpoint.save()?;
            }
            return Ok(true);
        }
        let mut next = resolve.merge(agreed, &local, &hello.settings)?;
        let known = available(store, &next)?;
        if !known {
            next.provider.clone_from(&hello.settings.provider);
        }
        let proposal = Proposal {
            id: hello.id,
            expected: hello.settings,
            next: next.clone(),
        };
        let accepted: bool = self.post(super::SYNC, &proposal).await?;
        let shared = known && accepted;
        if !shared {
            next.provider.clone_from(&local.provider);
        }
        ensure!(
            store.compare_exchange_settings(&local, &next)?,
            "Local settings changed during sync. Run sync again."
        );
        agreed.theme = next.theme;
        if shared {
            agreed.provider = next.provider;
        }
        checkpoint.save()?;
        Ok(shared)
    }
}
