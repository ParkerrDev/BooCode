//! Every computer this phone is paired with, used as one. Each keeps its own
//! key and answers for its own threads. A request goes to the computer its
//! numbers belong to; lists come from all of them at the same time.
pub mod ids;
mod merge;

use crate::{
    home::Home,
    link::Scope,
    net::{Gateway, Query, Reply, TUNNEL, Workspace, removed},
    vault,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, PoisonError, mpsc},
    time::{Duration, Instant},
};

pub const MOST: usize = 8;
/// How long the others may take once one computer has answered.
const GRACE: Duration = Duration::from_millis(2600);
/// The same while the first page is still empty.
const FIRST: Duration = Duration::from_millis(350);
const PATIENCE: Duration = Duration::from_secs(25);
/// A computer that is off is not asked again before this.
const REST: Duration = Duration::from_secs(20);

#[derive(Clone, Serialize, Deserialize)]
pub struct Member {
    /// Its place in every number, for as long as the phone knows it.
    pub slot: u16,
    #[serde(with = "written")]
    pub home: Home,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Fleet {
    pub members: Vec<Member>,
    next: u16,
    /// Computers that still have to be introduced to each other.
    pub strangers: Vec<(u16, u16)>,
    /// The workspace that names the file with drafts and queues.
    pub archive: String,
    /// Nothing is on the screen yet: show the first answer at once.
    #[serde(skip)]
    pub eager: bool,
    #[serde(skip)]
    quiet: Arc<Mutex<BTreeMap<u16, Instant>>>,
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Here,
    /// It does not answer now.
    #[default]
    Away,
    /// It no longer knows this phone.
    Gone,
}

/// One computer as the pages see it.
#[derive(Default, Clone)]
pub struct Machine {
    pub slot: u16,
    pub name: String,
    pub place: Place,
    pub control: bool,
    pub file_uploads: bool,
    pub project_drafts: bool,
    pub draft_edits: Option<u8>,
    pub loose: Option<i64>,
    pub chats: BTreeSet<i64>,
    pub commands: BTreeMap<String, String>,
    pub providers: Vec<String>,
    pub addresses: Vec<String>,
}

/// A computer is kept as the code it came from, with its own key.
mod written {
    use super::{Home, TUNNEL};
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(home: &Home, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&home.encode())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Home, D::Error> {
        let raw = String::deserialize(from)?;
        Home::parse(&raw, TUNNEL).map_err(D::Error::custom)
    }
}

/// Take the addresses the computer has now. Anything odd is ignored.
fn moved(home: &mut Home, addresses: &[String]) -> bool {
    let mut next = home.clone();
    next.addresses = addresses.to_vec();
    if next.addresses == home.addresses || next.check_addresses(TUNNEL).is_err() {
        return false;
    }
    *home = next;
    true
}

impl Fleet {
    pub fn of(home: Home) -> Self {
        let mut fleet = Self::default();
        fleet.put(home);
        fleet
    }

    pub fn check_room(&self, home: &Home) -> Result<()> {
        let known = self
            .members
            .iter()
            .any(|m| m.home.workspace == home.workspace);
        ensure!(
            known || self.members.len() < MOST,
            "Remove a computer before adding another."
        );
        Ok(())
    }

    /// Add a computer, or give one it knows its new key. Returns its place.
    pub fn put(&mut self, home: Home) -> u16 {
        let known = self
            .members
            .iter_mut()
            .find(|m| m.home.workspace == home.workspace);
        if let Some(member) = known {
            member.home = home;
            return member.slot;
        }
        if self.archive.is_empty() {
            self.archive.clone_from(&home.workspace);
        }
        let slot = self.next;
        self.next = self.next.saturating_add(1);
        let others = self.members.iter().map(|m| (m.slot, slot));
        self.strangers.extend(others);
        self.members.push(Member { slot, home });
        slot
    }

    pub fn drop_member(&mut self, slot: u16) -> Option<Member> {
        self.met(|(a, b)| a == slot || b == slot);
        let at = self.members.iter().position(|m| m.slot == slot)?;
        Some(self.members.remove(at))
    }

    /// These pairs need no introduction any more.
    pub fn met(&mut self, those: impl Fn((u16, u16)) -> bool) {
        self.strangers.retain(|pair| !those(*pair));
    }

    pub fn member(&self, slot: u16) -> Option<&Member> {
        self.members.iter().find(|m| m.slot == slot)
    }

    pub fn controls(&self) -> bool {
        self.members.iter().any(|m| m.home.scope == Scope::Control)
    }

    /// Take a computer's new addresses. Says whether they changed.
    pub fn follow(&mut self, slot: u16, addresses: &[String]) -> bool {
        self.members
            .iter_mut()
            .find(|m| m.slot == slot)
            .is_some_and(|m| moved(&mut m.home, addresses))
    }

    /// Ask resting computers again now.
    pub fn wake(&self) {
        self.resting(BTreeMap::clear);
    }

    fn resting<T>(&self, f: impl FnOnce(&mut BTreeMap<u16, Instant>) -> T) -> T {
        f(&mut self.quiet.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Those worth asking. All of them, if every one is resting.
    fn awake(&self) -> Vec<Member> {
        let resting = self.resting(|quiet| {
            quiet.retain(|_, at| at.elapsed() < REST);
            quiet.keys().copied().collect::<BTreeSet<_>>()
        });
        let up = self.members.iter().filter(|m| !resting.contains(&m.slot));
        let up: Vec<Member> = up.cloned().collect();
        if up.is_empty() {
            self.members.clone()
        } else {
            up
        }
    }

    /// Ask several computers the same thing at the same time.
    fn everyone(
        &self,
        grace: Duration,
        ask: fn(&Gateway, Query) -> Result<Reply>,
        make: impl Fn() -> Query,
    ) -> Result<Vec<(u16, Result<Reply>)>> {
        let (tell, heard) = mpsc::channel();
        let asked = self.awake();
        for member in &asked {
            let (tell, slot, query) = (tell.clone(), member.slot, make());
            let gateway = Gateway::Home(member.home.clone());
            std::thread::Builder::new()
                .name("computer".into())
                .spawn(move || {
                    let _late = tell.send((slot, ask(&gateway, query)));
                })?;
        }
        drop(tell);
        let mut end = Instant::now().checked_add(PATIENCE).context("Clock")?;
        let mut answers: Vec<(u16, Result<Reply>)> = Vec::new();
        for _ in &asked {
            let left = end.saturating_duration_since(Instant::now());
            let Ok(answer) = heard.recv_timeout(left) else {
                break;
            };
            if answer.1.is_ok() {
                end = end.min(Instant::now().checked_add(grace).context("Clock")?);
            }
            answers.push(answer);
        }
        // The first page only looks. Nobody rests for being second there.
        if grace > FIRST {
            self.resting(|quiet| {
                for member in &asked {
                    let answer = answers.iter().find(|(slot, _)| *slot == member.slot);
                    if answer.is_some_and(|(_, a)| a.is_ok()) {
                        quiet.remove(&member.slot);
                    } else {
                        quiet.insert(member.slot, Instant::now());
                    }
                }
            });
        }
        answers.sort_by_key(|(slot, _)| *slot);
        Ok(answers)
    }

    /// The answers that arrived, or why there is none.
    fn heard(&self, grace: Duration, make: impl Fn() -> Query) -> Result<Heard> {
        let mut found = Heard::default();
        let mut trouble = None;
        for (slot, answer) in self.everyone(grace, Gateway::execute, make)? {
            match answer {
                Ok(reply) => found.replies.push((slot, reply)),
                Err(error) if removed(&error) => {
                    found.gone.insert(slot);
                    trouble = trouble.or(Some(error));
                }
                Err(error) => trouble = Some(error),
            }
        }
        if found.replies.is_empty() {
            return Err(trouble.unwrap_or_else(|| {
                anyhow::anyhow!("Could not reach your computers. Refresh before retrying.")
            }));
        }
        Ok(found)
    }

    fn workspaces(&self) -> Result<Reply> {
        let grace = if self.eager { FIRST } else { GRACE };
        let found = self.heard(grace, || Query::Projects)?;
        let answers = found
            .replies
            .into_iter()
            .filter_map(|(slot, reply)| match reply {
                Reply::Projects(ws) => Some((slot, ws)),
                _ => None,
            })
            .collect();
        let ws = Workspace::merged(self, answers, &found.gone);
        let moved: Vec<(u16, Vec<String>)> = ws
            .machines
            .iter()
            .filter(|m| {
                let mut next = self.clone();
                m.place == Place::Here && next.follow(m.slot, &m.addresses)
            })
            .map(|m| (m.slot, m.addresses.clone()))
            .collect();
        if !moved.is_empty() {
            // It is saved again with the next list if this fails.
            let _kept = vault::change(|fleet| {
                for (slot, addresses) in &moved {
                    fleet.follow(*slot, addresses);
                }
            });
        }
        Ok(Reply::Projects(ws))
    }

    fn usage(&self, range: &'static str) -> Result<Reply> {
        let found = self.heard(GRACE, || Query::Usage(range))?;
        let all = found.replies.into_iter().filter_map(|(_, r)| match r {
            Reply::Usage(usage) => Some(*usage),
            _ => None,
        });
        Ok(Reply::Usage(Box::new(merge::usage(all.collect()))))
    }

    fn pulls(&self) -> Result<Reply> {
        let found = self.heard(GRACE, || Query::Pulls)?;
        let all = found.replies.into_iter().filter_map(|(_, r)| match r {
            Reply::Pulls(pulls) => Some(pulls),
            _ => None,
        });
        Ok(Reply::Pulls(merge::pulls(all.collect())))
    }

    /// Give up every key, here first and then on each computer.
    fn disconnect(&self) -> Result<Reply> {
        vault::forget();
        self.wake();
        let told = self.everyone(PATIENCE, Gateway::execute, || Query::Disconnect)?;
        let all = told.len() == self.members.len() && told.iter().all(|(_, a)| a.is_ok());
        ensure!(
            all,
            "Disconnected here. Check the computer's device list to confirm removal."
        );
        Ok(Reply::Disconnected)
    }

    pub fn execute(&self, query: Query) -> Result<Reply> {
        match query {
            Query::Projects => self.workspaces(),
            Query::Usage(range) => self.usage(range),
            Query::Pulls => self.pulls(),
            Query::Disconnect => self.disconnect(),
            Query::Introduce(one, other) => {
                let met = self.introduce(one, other).is_ok();
                Ok(Reply::Introduced((one, other), met))
            }
            one => self.direct(one),
        }
    }

    /// One computer makes a code and the other uses it, as if the person had
    /// carried it over. Nothing happens if they sync already.
    fn introduce(&self, one: u16, other: u16) -> Result<()> {
        let find = |slot| self.member(slot).context("No such computer");
        let (one, other) = (find(one)?.home.clone(), find(other)?.home.clone());
        let ask = Query::Invite(other.workspace.clone());
        let Reply::Invitation(code) = Gateway::Home(one).execute(ask)? else {
            bail!("Unexpected answer")
        };
        if let Some(code) = code {
            Gateway::Home(other).execute(Query::Meet(code))?;
        }
        Ok(())
    }

    /// Send a request to the computer its numbers belong to.
    fn direct(&self, mut query: Query) -> Result<Reply> {
        let mut slot = None;
        let mut mixed = false;
        query.each(|id| {
            if *id > 0 {
                mixed |= *slot.get_or_insert(ids::slot(*id)) != ids::slot(*id);
                *id = ids::local(*id);
            }
        });
        if mixed {
            bail!("That belongs to another computer.");
        }
        // A computer without a project yet is asked about none.
        let first = || self.members.first().map(|m| m.slot);
        let slot = slot.or_else(first).context("Invalid request")?;
        let member = self
            .member(slot)
            .context("This phone no longer knows that computer.")?;
        let mut reply = Gateway::Home(member.home.clone()).execute(query)?;
        reply.each(|id| *id = ids::joined(slot, *id));
        Ok(reply)
    }
}

#[derive(Default)]
struct Heard {
    replies: Vec<(u16, Reply)>,
    gone: BTreeSet<u16>,
}

#[cfg(test)]
pub mod tests;
