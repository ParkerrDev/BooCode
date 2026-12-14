//! One explicitly paired thread per side. Local thread IDs never cross the wire.
use super::{Section, links::Location};
use crate::{Result, Store, check, rpc::invalid};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

type Links = BTreeSet<String>;

#[derive(Debug, Clone, Serialize)]
pub struct Share {
    pub channel: String,
    pub thread: i64,
    pub device: Option<i64>,
    pub round: i64,
    pub pending: bool,
    pub synced_at: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub channel: String,
    pub round: i64,
    pub ticket: String,
    pub urls: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub channel: String,
    pub round: i64,
    pub ticket: String,
    pub urls: Vec<String>,
}

fn valid_id(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn validate(urls: &[String]) -> Result<Links> {
    check(urls.len() <= 256, "Too many GitHub links")?;
    let mut set = Links::new();
    for url in urls {
        check(
            url.len() <= 256 && Location::parse(url)?.url() == *url && set.insert(url.clone()),
            "Invalid or duplicate GitHub link",
        )?;
    }
    Ok(set)
}

fn current(db: &Connection, thread: i64) -> Result<Links> {
    let mut rows =
        db.prepare("SELECT url FROM github_links WHERE thread=? ORDER BY url LIMIT 257")?;
    let urls = rows
        .query_map([thread], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    validate(&urls)
}

fn reconcile(db: &Connection, thread: i64, base: &Links, incoming: &Links) -> Result<Links> {
    let local = current(db, thread)?;
    let merged: Links = local
        .intersection(incoming)
        .chain(
            local
                .symmetric_difference(incoming)
                .filter(|url| !base.contains(*url)),
        )
        .cloned()
        .collect();
    check(
        merged.len() <= 256,
        "The combined list exceeds 256 links. Remove a link before syncing.",
    )?;
    for url in local.difference(&merged) {
        db.execute(
            "DELETE FROM github_links WHERE thread=? AND url=?",
            params![thread, url],
        )?;
    }
    for url in merged.difference(&local) {
        let item = Location::parse(url)?;
        let kind = if item.section == Section::Pr {
            "PR"
        } else {
            "Issue"
        };
        let title = format!("{} · {kind} #{}", item.repo, item.number);
        db.execute(
            "INSERT INTO github_links(thread,url,title) VALUES(?,?,?)",
            params![thread, url, title],
        )?;
    }
    Ok(merged)
}

fn bind(db: &Connection, thread: i64, peer: &str) -> Result<()> {
    check(valid_id(peer, 64), "Invalid paired device")?;
    let n: i64 = db.query_row(
        "SELECT count(*) FROM github_link_shares WHERE peer=?",
        [peer],
        |r| r.get(0),
    )?;
    check(n < 64, "A device can share up to 64 link lists")?;
    check(
        !db.query_row(
            "SELECT EXISTS(SELECT 1 FROM github_link_shares WHERE thread=? AND peer=?)",
            params![thread, peer],
            |r| r.get::<_, bool>(0),
        )?,
        "This thread already shares links with that device",
    )
}

impl Store {
    /// Offer a collection of URLs to one registered sync device.
    /// # Errors
    /// Requires a known thread, device and available share slot.
    pub fn offer_links(&self, thread: i64, device: i64, peer: &str) -> Result<String> {
        check(device > 0, "Choose a paired device")?;
        self.thread_by_id(thread)?;
        self.write(|db| {
            bind(db,thread,peer)?;
            Ok(db.query_row("INSERT INTO github_link_shares(thread,peer,device) VALUES(?,?,?) RETURNING channel",
                params![thread,peer,device],|r|r.get(0))?)
        })
    }

    /// Enroll a local thread in the explicitly selected channel from a paired device.
    /// # Errors
    /// Rejects invalid identifiers, missing threads and duplicate grants.
    pub fn join_links(&self, thread: i64, peer: &str, channel: &str) -> Result<()> {
        check(valid_id(channel, 16), "Invalid GitHub share code")?;
        self.thread_by_id(thread)?;
        self.write(|db| {
            bind(db, thread, peer)?;
            db.execute(
                "INSERT INTO github_link_shares(channel,thread,peer) VALUES(?,?,?)",
                params![channel, thread, peer],
            )?;
            Ok(())
        })
    }

    /// Stop sharing, retaining the current local links.
    /// # Errors
    /// Fails if this channel no longer exists.
    pub fn stop_links(&self, channel: &str) -> Result<()> {
        self.write(|db| {
            check(
                db.execute("DELETE FROM github_link_shares WHERE channel=?", [channel])? == 1,
                "No matching GitHub share",
            )
        })
    }

    /// Remove all channels associated with a revoked device.
    /// # Errors
    /// Returns local storage errors.
    pub fn revoke_links(&self, peer: &str) -> Result<()> {
        self.write(|db| {
            db.execute(
                "DELETE FROM github_link_shares WHERE peer=? AND device IS NOT NULL",
                [peer],
            )?;
            Ok(())
        })
    }

    /// Read the local pairs, optionally for a single authenticated device.
    /// # Errors
    /// Fails on unreadable storage.
    pub fn link_shares(&self, peer: Option<&str>) -> Result<Vec<Share>> {
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT channel,thread,device,round,device IS NULL AND proposal IS NOT NULL,synced_at
            FROM github_link_shares WHERE ?1 IS NULL OR peer=?1 ORDER BY thread,channel LIMIT 4096",
        )?;
        Ok(stmt
            .query_map([peer], |r| {
                Ok(Share {
                    channel: r.get(0)?,
                    thread: r.get(1)?,
                    device: r.get(2)?,
                    round: r.get(3)?,
                    pending: r.get(4)?,
                    synced_at: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
}

struct Binding {
    thread: i64,
    round: i64,
    proposal: Option<Proposal>,
    agreed: Links,
}

fn binding(db: &Connection, peer: &str, channel: &str, host: bool) -> Result<Binding> {
    let (thread, round, proposal, agreed) = db
        .query_row(
            "SELECT thread,round,proposal,agreed FROM github_link_shares
        WHERE channel=? AND peer=? AND (device IS NOT NULL)=?",
            params![channel, peer, host],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| invalid("This thread is not paired with that device"))?;
    Ok(Binding {
        thread,
        round,
        proposal: proposal.as_deref().map(serde_json::from_str).transpose()?,
        agreed: serde_json::from_str(&agreed)?,
    })
}

fn next(round: i64) -> Result<i64> {
    round
        .checked_add(1)
        .ok_or_else(|| invalid("GitHub sync round exhausted"))
}

impl Store {
    /// Persist a proposal before sending. A retry must use the original snapshot.
    /// # Errors
    /// Rejects missing grants and invalid links.
    pub fn propose_links(&self, peer: &str, channel: &str) -> Result<Proposal> {
        self.write(|db| {
            let state = binding(db, peer, channel, false)?;
            if let Some(proposal) = state.proposal {
                return Ok(proposal);
            }
            let proposal = Proposal {
                channel: channel.to_owned(),
                round: next(state.round)?,
                ticket: db.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?,
                urls: current(db, state.thread)?.into_iter().collect(),
            };
            db.execute(
                "UPDATE github_link_shares SET proposal=? WHERE channel=?",
                params![serde_json::to_string(&proposal)?, channel],
            )?;
            Ok(proposal)
        })
    }

    /// Apply the next round once and replay the saved answer on a lost response.
    /// # Errors
    /// Rejects wrong peers, invalid or overflowing lists and stale or divergent rounds.
    pub fn exchange_links(&self, peer: &str, p: &Proposal) -> Result<Receipt> {
        check(
            valid_id(&p.channel, 16) && valid_id(&p.ticket, 32),
            "Invalid GitHub proposal",
        )?;
        let urls = validate(&p.urls)?;
        self.write(|db| {
            let state = binding(db, peer, &p.channel, true)?;
            let agreed = if state.round == p.round {
                check(
                    state.proposal.as_ref() == Some(p),
                    "Different GitHub proposal in this round",
                )?;
                state.agreed
            } else {
                check(
                    next(state.round)? == p.round,
                    "Unexpected GitHub sync round",
                )?;
                let merged = reconcile(db, state.thread, &state.agreed, &urls)?;
                db.execute(
                    "UPDATE github_link_shares SET synced_at=unixepoch(),round=?,proposal=?,agreed=? WHERE channel=?",
                    params![
                        p.round,
                        serde_json::to_string(p)?,
                        serde_json::to_string(&merged)?,
                        p.channel
                    ],
                )?;
                merged
            };
            Ok(Receipt {
                channel: p.channel.clone(),
                round: p.round,
                ticket: p.ticket.clone(),
                urls: agreed.into_iter().collect(),
            })
        })
    }

    /// Apply a matching receipt while retaining local edits made during the transfer.
    /// # Errors
    /// Rejects an unsolicited receipt, a revoked binding or invalid data.
    pub fn accept_links(&self, peer: &str, r: &Receipt) -> Result<()> {
        let incoming = validate(&r.urls)?;
        self.write(|db| {
            let state = binding(db, peer, &r.channel, false)?;
            let p = state
                .proposal
                .ok_or_else(|| invalid("Missing GitHub proposal"))?;
            check(
                p.round == r.round && p.ticket == r.ticket && p.channel == r.channel,
                "Stale GitHub receipt",
            )?;
            reconcile(db, state.thread, &validate(&p.urls)?, &incoming)?;
            db.execute(
                "UPDATE github_link_shares SET synced_at=unixepoch(),round=?,proposal=NULL WHERE channel=?",
                params![r.round, r.channel],
            )?;
            Ok(())
        })
    }
}
