//! Several computers' answers as one.
use super::{Fleet, Machine, Place, ids};
use crate::{
    net::Workspace,
    pocket::{Limits, Pulls, Quota, Spend, Usage},
};
use std::collections::{BTreeMap, BTreeSet};

fn mean(shares: &[crate::pocket::Share]) -> f64 {
    let count = u32::try_from(shares.len()).unwrap_or(1).max(1);
    (shares.iter().map(|s| s.left).sum::<f64>() / f64::from(count)).round()
}

/// An account signed in on both computers counts once.
fn add_quota(into: &mut Quota, from: Quota) {
    let before = into.accounts.len();
    for share in from.accounts {
        if !into.accounts.iter().any(|s| s.name == share.name) {
            into.accounts.push(share);
        }
    }
    if into.accounts.len() > before {
        into.left = mean(&into.accounts);
    }
}

fn add_limits(into: &mut Vec<Limits>, from: Limits) {
    let Some(known) = into.iter_mut().find(|l| l.title == from.title) else {
        into.push(from);
        return;
    };
    known.credits = known.credits.max(from.credits);
    for quota in from.quotas {
        match known.quotas.iter_mut().find(|q| q.label == quota.label) {
            Some(same) => add_quota(same, quota),
            None => known.quotas.push(quota),
        }
    }
}

fn add_spend(into: &mut Vec<Spend>, from: Spend) {
    let Some(known) = into.iter_mut().find(|s| s.command == from.command) else {
        into.push(from);
        return;
    };
    known.threads = known.threads.saturating_add(from.threads);
    known.tokens = known.tokens.saturating_add(from.tokens);
    known.cost = match (known.cost, from.cost) {
        (Some(a), Some(b)) => Some(a + b),
        (one, other) => one.or(other),
    };
    for (sum, more) in known.series.iter_mut().zip(from.series) {
        *sum = (sum.0.saturating_add(more.0), sum.1 + more.1);
    }
}

pub fn usage(all: Vec<Usage>) -> Usage {
    let mut all = all.into_iter();
    let mut whole = all.next().unwrap_or_default();
    for next in all {
        for limits in next.limits {
            add_limits(&mut whole.limits, limits);
        }
        for spend in next.spend {
            add_spend(&mut whole.spend, spend);
        }
        for (sum, more) in [
            (&mut whole.threads, next.threads),
            (&mut whole.replies, next.replies),
            (&mut whole.fresh, next.fresh),
            (&mut whole.cached, next.cached),
            (&mut whole.output, next.output),
            (&mut whole.unpriced, next.unpriced),
        ] {
            *sum = sum.saturating_add(more);
        }
    }
    whole
}

/// The same pull request seen from two computers is one.
pub fn pulls(all: Vec<Pulls>) -> Pulls {
    let mut whole = Pulls::default();
    let mut seen = BTreeSet::new();
    for next in all {
        whole.now = whole.now.max(next.now);
        whole.total = whole.total.max(next.total);
        whole.note = whole.note.or(next.note);
        let fresh = next.rows.into_iter();
        whole
            .rows
            .extend(fresh.filter(|p| seen.insert(p.url.clone())));
    }
    whole.rows.sort_by_key(|p| std::cmp::Reverse(p.updated));
    if !whole.rows.is_empty() {
        whole.note = None;
    }
    let count = u64::try_from(whole.rows.len()).unwrap_or(u64::MAX);
    whole.total = whole.total.max(count);
    whole
}

fn machine(slot: u16, ws: &mut Workspace) -> Machine {
    Machine {
        slot,
        name: ws.desk.computer.clone(),
        place: Place::Here,
        control: ws.control,
        file_uploads: ws.file_uploads,
        project_drafts: ws.project_drafts,
        draft_edits: ws.draft_edits,
        loose: ws.desk.loose,
        chats: ws.desk.chats.clone(),
        commands: ws.desk.commands.clone(),
        providers: ws.providers.iter().map(|p| p.name.clone()).collect(),
        addresses: std::mem::take(&mut ws.desk.addresses),
    }
}

impl Workspace {
    /// One list out of every computer's. Those without an answer are named.
    pub fn merged(fleet: &Fleet, answers: Vec<(u16, Self)>, gone: &BTreeSet<u16>) -> Self {
        let mut whole = Self::default();
        for (slot, ws) in answers {
            let mut ws = ws.numbered(slot);
            whole.machines.push(machine(slot, &mut ws));
            whole.add(ws);
        }
        for member in &fleet.members {
            if whole.machines.iter().any(|m| m.slot == member.slot) {
                continue;
            }
            whole.machines.push(Machine {
                slot: member.slot,
                name: member.home.name.clone(),
                place: if gone.contains(&member.slot) {
                    Place::Gone
                } else {
                    Place::Away
                },
                ..Machine::default()
            });
        }
        whole.machines.sort_by_key(|m| m.slot);
        whole.face(None);
        whole
    }

    fn add(&mut self, ws: Self) {
        self.projects.extend(ws.projects);
        self.threads.extend(ws.threads);
        self.pending_reviews.extend(ws.pending_reviews);
        self.desk.threads.extend(ws.desk.threads);
        self.desk.now = self.desk.now.max(ws.desk.now);
        for (name, command) in ws.desk.commands {
            self.desk.commands.entry(name).or_insert(command);
        }
        for provider in ws.providers {
            if !self.providers.iter().any(|p| p.name == provider.name) {
                self.providers.push(provider);
            }
        }
        for prompt in ws.prompts {
            if self.prompts.len() < 100 && !self.prompts.contains(&prompt) {
                self.prompts.push(prompt);
            }
        }
    }

    /// Keep the last known rows of a computer that did not answer this time.
    pub fn recall(&mut self, old: &mut Self) {
        for at in &mut self.machines {
            let known = old.machines.iter().position(|m| m.slot == at.slot);
            let Some(known) = known.filter(|_| at.place == Place::Away) else {
                continue;
            };
            let mut known = old.machines.swap_remove(known);
            known.place = Place::Away;
            *at = known;
            let slot = at.slot;
            let own = |id: i64| ids::slot(id) == slot;
            self.projects
                .extend(old.projects.extract_if(.., |p| own(p.id)));
            self.threads
                .extend(old.threads.extract_if(.., |t| own(t.id)));
            let facts = std::mem::take(&mut old.desk.threads);
            let (mut kept, rest): (BTreeMap<_, _>, _) =
                facts.into_iter().partition(|(id, _)| own(*id));
            old.desk.threads = rest;
            self.desk.threads.append(&mut kept);
            for (name, command) in &at.commands {
                let entry = self.desk.commands.entry(name.clone());
                entry.or_insert_with(|| command.clone());
            }
        }
    }

    /// Offer what one computer allows, or what any of them does.
    pub fn face(&mut self, slot: Option<u16>) {
        if self.machines.is_empty() {
            return;
        }
        let one = self.machines.iter().find(|m| Some(m.slot) == slot);
        let shown: Vec<&Machine> = one.map_or_else(|| self.machines.iter().collect(), |m| vec![m]);
        self.control = shown.iter().any(|m| m.control);
        self.file_uploads = shown.iter().any(|m| m.file_uploads);
        self.project_drafts = shown.iter().any(|m| m.project_drafts);
        self.draft_edits = shown.iter().find_map(|m| m.draft_edits);
        let mut names: Vec<String> = Vec::new();
        for name in shown.iter().flat_map(|m| &m.providers) {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        self.providers = names
            .into_iter()
            .map(|name| crate::net::Provider { name })
            .collect();
    }

    pub fn leave_out(&mut self, slot: u16) {
        let other = |id: i64| ids::slot(id) != slot;
        self.machines.retain(|m| m.slot != slot);
        self.projects.retain(|p| other(p.id));
        self.threads.retain(|t| other(t.id));
        self.desk.threads.retain(|id, _| other(*id));
        self.pending_reviews.retain(|id| other(*id));
    }

    pub fn machine(&self, slot: u16) -> Option<&Machine> {
        self.machines.iter().find(|m| m.slot == slot)
    }
}
