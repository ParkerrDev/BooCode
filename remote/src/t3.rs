//! New turns go to T3 Code too. It takes whole threads from an environment
//! linked to it, so this app links itself as one, with a code the person made
//! there. What goes and what is put away is decided by the workspace. This is
//! the way there.
mod client;
mod link;

use anyhow::{Result, bail};
use client::{Fault, T3};
use link::{Link, Server};
use omarchycode::{Parcel, ParcelPlace, Store};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs::File,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

/// Threads sent in one go. The rest follow with the next.
const ONCE: usize = 16;
const CLOSED: &str = "T3 Code is closed. New turns go there once it is open.";
const ENDED: &str = "The link to T3 Code ended. Make a new one there and paste it here.";

/// Whether this app can send to T3 Code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum T3Link {
    #[default]
    None,
    Linked,
    /// T3 Code takes it no longer.
    Ended,
}

/// What one look at both sides did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Round {
    /// Messages that came from T3 Code.
    pub brought: usize,
    /// Threads that went there.
    pub sent: usize,
    /// Something is left to do, whether or not anything changes.
    pub more: bool,
    /// When the next thread is quiet enough to go.
    pub later: Option<Duration>,
    pub link: T3Link,
    /// Why something did not go, for the person to read.
    pub problem: Option<String>,
}

/// How the link stands, without asking T3 Code.
#[must_use]
pub fn t3_link(store: &Store) -> T3Link {
    match Link::load(store) {
        Ok(Some(link)) if link.ended => T3Link::Ended,
        Ok(Some(_)) => T3Link::Linked,
        Ok(None) => T3Link::None,
        // A file nobody can use is as good as a link that ended.
        Err(_) => T3Link::Ended,
    }
}

/// Link with the T3 Code of this computer. `typed` is a code made there, or
/// the whole link that holds one.
/// # Errors
/// Says in plain words why T3 Code did not take it.
pub fn link_t3(store: &Store, home: &Path, typed: &str) -> Result<()> {
    let code = link::code(typed)?;
    let Some(server) = Server::find(home)? else {
        bail!("Open T3 Code first, then link.");
    };
    let linked = crate::pairing::runtime()?.block_on(client::link(&server, &code));
    linked.map_err(plain)?.save(store)
}

/// Give the link up, there as well when T3 Code is open.
/// # Errors
/// Reports a file that cannot be removed.
pub fn unlink_t3(store: &Store, home: &Path) -> Result<()> {
    if let (Ok(Some(link)), Ok(Some(server))) = (Link::load(store), Server::find(home)) {
        let _told = crate::pairing::runtime()?.block_on(client::unlink(&server, &link));
    }
    Link::forget(store)
}

fn plain(fault: Fault) -> anyhow::Error {
    anyhow::anyhow!(match fault {
        Fault::Closed => "T3 Code does not answer. Open it and try again.".into(),
        Fault::Ended => ENDED.into(),
        Fault::Refused { message, .. } => message,
        Fault::Other(error) => error.to_string(),
    })
}

/// Bring what is new in T3 Code, then send what is new here: threads that are
/// quiet, or with `at_once` all of them. Nothing is sent without a link, and a
/// T3 Code that is closed only makes it wait.
/// # Errors
/// Reports a workspace or a T3 Code database that cannot be read.
pub fn both_ways(store: &Store, home: &Path, at_once: bool) -> Result<Round> {
    let brought = store.catch_up(home)?.messages;
    let mut round = one_way(store, home, at_once)?;
    round.brought = brought;
    if round.link == T3Link::Linked && store.following()?.active {
        round.later = store.t3_waiting(false)?.1;
    }
    Ok(round)
}

/// Send what waits before the app is gone, for as long as `within` at most.
/// It can be cut off anywhere: the next start goes on from there.
#[must_use]
pub fn last_round(store: &Store, home: PathBuf, within: Duration) -> Option<Round> {
    let linked = t3_link(store) == T3Link::Linked;
    if !linked || !store.t3_waiting(true).is_ok_and(|(ready, _)| ready) {
        return None;
    }
    let end = Instant::now().checked_add(within)?;
    let (store, (done, told)) = (store.clone(), mpsc::sync_channel(1));
    let work = move || {
        let mut round = one_way(&store, &home, true);
        // An earlier look may still hold the lock, or there are many.
        while round.as_ref().is_ok_and(|r| r.more && r.problem.is_none()) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
            round = one_way(&store, &home, true);
        }
        let _gone = done.send(round);
    };
    std::thread::Builder::new().spawn(work).ok()?;
    told.recv_timeout(within).ok()?.ok()
}

fn one_way(store: &Store, home: &Path, at_once: bool) -> Result<Round> {
    let mut round = Round {
        link: t3_link(store),
        ..Round::default()
    };
    if round.link != T3Link::Linked || !store.following()?.active {
        return Ok(round);
    }
    let Some(link) = Link::load(store)? else {
        return Ok(round);
    };
    let (waiting, _) = store.t3_waiting(at_once)?;
    if !waiting && !link.rusty() {
        return Ok(round);
    }
    // Another window may be at it already.
    let lock = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .mode(0o600)
        .open(store.directory().join("t3.lock"))?;
    if lock.try_lock().is_err() {
        round.more = true;
        return Ok(round);
    }
    let sent = crate::pairing::runtime()?.block_on(send(store, home, (&link, at_once), &mut round));
    match sent {
        Ok(()) => link.used(store)?,
        Err(Fault::Closed) => round.problem = waiting.then(|| CLOSED.into()),
        Err(Fault::Ended) => {
            link.ended(store)?;
            round.link = T3Link::Ended;
        }
        Err(fault) => round.problem = Some(plain(fault).to_string()),
    }
    round.more = round.problem.is_some() || round.more;
    Ok(round)
}

async fn send(
    store: &Store,
    home: &Path,
    (link, at_once): (&Link, bool),
    round: &mut Round,
) -> Result<(), Fault> {
    let server = Server::find(home)?.ok_or(Fault::Closed)?;
    let mut t3 = T3::open(&server, link).await?;
    let mut tried = BTreeSet::new();
    while tried.len() < ONCE {
        let Some(parcel) = store
            .t3_parcel(home, &tried, at_once)
            .map_err(anyhow::Error::from)?
        else {
            break;
        };
        tried.insert(parcel.thread);
        match deliver(&mut t3, &parcel).await {
            Ok(there) => {
                store
                    .t3_landed(&parcel, &there)
                    .map_err(anyhow::Error::from)?;
                round.sent = round.sent.saturating_add(1);
            }
            // One thread that is refused does not hold up the others.
            Err(Fault::Refused { message, .. }) => {
                round.problem = Some(format!("A thread did not go to T3 Code: {message}"));
            }
            Err(fault) => return Err(fault),
        }
    }
    round.more = tried.len() >= ONCE;
    for there in store.t3_outdated(home).map_err(anyhow::Error::from)? {
        let asked = json!({"threadId": there, "action": "archive"});
        match t3.call("t3_thread_organize", asked).await {
            Ok(_) => store.t3_archived(&there).map_err(anyhow::Error::from)?,
            Err(Fault::Refused { code, .. }) if code == "thread_not_found" => {
                store.t3_archived(&there).map_err(anyhow::Error::from)?;
            }
            // It stays old, so the next look tries again.
            Err(Fault::Refused { message, .. }) => {
                round.problem = Some(format!("T3 Code still shows an older copy: {message}"));
            }
            Err(fault) => return Err(fault),
        }
    }
    Ok(())
}

/// Returns what T3 Code calls the thread. Asking twice makes one thread.
async fn deliver(t3: &mut T3, parcel: &Parcel) -> Result<String, Fault> {
    let project = match &parcel.place {
        ParcelPlace::Known(id) => id.clone(),
        ParcelPlace::New { root, title } => {
            let asked = json!({"workspaceRoot": root, "title": title});
            named(&t3.call("t3_project_create", asked).await?, "id")?
        }
    };
    let made = t3
        .call("t3_thread_import", parcel.arguments(&project))
        .await?;
    named(&made, "threadId")
}

fn named(answer: &Value, field: &str) -> Result<String, Fault> {
    let name = answer.get(field).and_then(Value::as_str);
    name.map(str::to_owned)
        .ok_or_else(|| Fault::Other(anyhow::anyhow!("T3 Code gave an answer without a name")))
}

#[cfg(test)]
mod tests;
