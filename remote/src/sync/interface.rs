use super::{Resolve, state::Checkpoint};
use anyhow::{Result, ensure};
use omarchycode::interface::{Chat, Interface, ModelKey, ModelPreferences, Snapshot};
use std::collections::BTreeSet;

type Keys = BTreeSet<ModelKey>;

fn membership(base: &Keys, local: &Keys, peer: &Keys) -> Keys {
    // A missing old entry is a removal. A new entry on either side is an addition.
    local
        .intersection(peer)
        .chain(
            local
                .symmetric_difference(peer)
                .filter(|key| !base.contains(*key)),
        )
        .cloned()
        .collect()
}

pub(super) fn combine(
    base: &Interface,
    left: &Interface,
    right: &Interface,
    resolve: Resolve,
) -> Result<Interface> {
    let (b, l, r) = (&base.models, &left.models, &right.models);
    let models = ModelPreferences {
        favorites: membership(&b.favorites, &l.favorites, &r.favorites),
        hidden: membership(&b.hidden, &l.hidden, &r.hidden),
        custom: membership(&b.custom, &l.custom, &r.custom),
        order: resolve.field("model order", &b.order, &l.order, &r.order)?,
        presets: resolve.field("model presets", &b.presets, &l.presets, &r.presets)?,
        accounts: resolve.field("accounts to use", &b.accounts, &l.accounts, &r.accounts)?,
        strategy: resolve.field("preset mode", &b.strategy, &l.strategy, &r.strategy)?,
        automatic: resolve.field(
            "automatic presets",
            &b.automatic,
            &l.automatic,
            &r.automatic,
        )?,
        auto: resolve.field("auto model", &b.auto, &l.auto, &r.auto)?,
        chart: resolve.field("saved chart", &b.chart, &l.chart, &r.chart)?,
    };
    let (b, l, r) = (base.chat, left.chat, right.chat);
    let chat = Chat {
        large: resolve.field("text size", &b.large, &l.large, &r.large)?,
        plain: resolve.field("plain text", &b.plain, &l.plain, &r.plain)?,
        command_send: resolve.field(
            "send shortcut",
            &b.command_send,
            &l.command_send,
            &r.command_send,
        )?,
    };
    let merged = Interface {
        models,
        chat,
        wide: resolve.field("chat width", &base.wide, &left.wide, &right.wide)?,
        compact: resolve.field("density", &base.compact, &left.compact, &right.compact)?,
        recent: resolve.field("sidebar order", &base.recent, &left.recent, &right.recent)?,
    };
    merged.validate()?;
    Ok(merged)
}

pub(super) struct Pair {
    pub local: Snapshot,
    pub original: Interface,
}

pub(super) fn merge(
    local: Option<Snapshot>,
    checkpoint: &Checkpoint,
    peer: Option<Snapshot>,
    resolve: Resolve,
) -> Result<Option<Pair>> {
    let Some(remote) = peer else {
        return Ok(None);
    };
    ensure!(remote.revision > 0, "Invalid remote preference revision");
    remote.value.validate()?;
    let mut local = local.ok_or_else(|| anyhow::anyhow!("Missing local settings"))?;
    let base = checkpoint.interface()?;
    if remote.value == local.value && base == local.value {
        return Ok(None);
    }
    let value = combine(&base, &local.value, &remote.value, resolve)?;
    let original = std::mem::replace(&mut local.value, value);
    Ok(Some(Pair { local, original }))
}
