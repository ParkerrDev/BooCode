//! Moving in: what other apps left on this machine, and one call that brings
//! over exactly what the person picked. T3 Code can stay in use beside it,
//! with its new threads arriving here, or it is closed and emptied. `reset`
//! puts `BooCode` back to a first start and `undo` brings that back.
mod accounts;
mod close;
mod earlier;
mod leave;
mod moves;
mod reset;
#[cfg(test)]
mod reset_tests;
mod t3;
#[cfg(test)]
mod tests;

use crate::{
    Result, Source, Store, check,
    tools::{self, Tool},
};
pub use accounts::Account;
pub use earlier::Earlier;
pub(crate) use moves::finish;
pub use reset::{KEPT, reset, undo};
use std::{collections::BTreeSet, path::Path};
pub use t3::{Agent, T3};

/// What can be brought over.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub t3: Option<T3>,
    /// Conversations the person had with an agent itself, in a terminal.
    pub chats: Vec<(Source, usize)>,
    pub accounts: Vec<Account>,
}

/// The servers and skills of one agent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Toolbox {
    /// Its command.
    pub agent: String,
    pub name: String,
    pub servers: Vec<String>,
    pub skills: Vec<String>,
    /// Single ones can be left out.
    pub optional: bool,
}

/// What happens with T3 Code once its threads are here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum After {
    /// Both stay in use. What is new there keeps arriving here.
    #[default]
    Both,
    /// It is closed and emptied, so nothing is kept twice.
    Move,
}

/// What the person wants brought over.
#[derive(Clone, Debug, Default)]
pub struct Choice {
    /// Threads from T3 Code, and the providers there that are left out.
    pub threads: bool,
    pub without: Vec<String>,
    pub chats: Vec<Source>,
    /// The accounts to use, or all of them.
    pub accounts: Option<BTreeSet<String>>,
    /// Single servers and skills, on or off.
    pub tools: Vec<(Tool, bool)>,
    /// Servers of T3 Code's own.
    pub servers: Vec<String>,
    pub after: After,
}

/// One part of the setup, in the order they are done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Accounts,
    Tools,
    /// Stopping T3 Code before it is emptied.
    Close,
    Threads,
    Chats,
    Space,
}

#[derive(Clone, Debug, Default)]
pub struct Done {
    pub threads: usize,
    pub accounts: usize,
    /// Bytes given back by emptying T3 Code.
    pub freed: Option<u64>,
    /// T3 Code did not close, so it could not be emptied yet.
    pub waiting: bool,
}

impl Store {
    /// Look at what is here to bring over. Nothing is changed.
    /// # Errors
    /// Returns storage errors of this workspace only. Another app's data that
    /// cannot be read counts as not there.
    pub fn setup_look(&self, home: &Path) -> Result<Found> {
        let chats = [Source::Claude, Source::Codex, Source::OpenCode];
        Ok(Found {
            t3: T3::look(home),
            chats: chats
                .into_iter()
                .filter(|source| source.detected(home))
                .map(|source| (source, crate::history::conversations(home, source)))
                .filter(|(_, count)| *count > 0)
                .collect(),
            accounts: accounts::offers(home)
                .into_iter()
                .map(|o| o.shown)
                .collect(),
        })
    }

    /// The servers and skills of each agent there is an account for. It asks
    /// some of the agents, so it takes a moment.
    #[must_use]
    pub fn setup_tools(&self, home: &Path) -> Vec<Toolbox> {
        let mut seen = BTreeSet::new();
        let offers = accounts::offers(home);
        let agents = offers
            .into_iter()
            .filter(|o| seen.insert(o.shown.command.clone()));
        std::thread::scope(|scope| {
            let asked: Vec<_> = agents
                .map(|offer| scope.spawn(move || toolbox(&offer, home)))
                .collect();
            asked
                .into_iter()
                .filter_map(|one| one.join().ok())
                .filter(|b| !b.servers.is_empty() || !b.skills.is_empty())
                .collect()
        })
    }

    /// Bring everything chosen over. `say` hears each part as it begins, and
    /// how many threads are here so far.
    /// # Errors
    /// Stops at the first part that fails. What came before stays, and doing
    /// it again goes on from there without repeating anything.
    pub fn set_up(&self, home: &Path, choice: &Choice, say: &dyn Fn(Step, usize)) -> Result<Done> {
        let moving = choice.threads && choice.after == After::Move;
        check(
            !moving || choice.without.is_empty(),
            "Move takes all threads. Choose them all, or use both apps",
        )?;
        let mut done = Done::default();
        say(Step::Accounts, 0);
        done.accounts = self.bring_accounts(home, choice.accounts.as_ref())?;
        if !choice.tools.is_empty() || !choice.servers.is_empty() {
            say(Step::Tools, 0);
            self.set_tools(&choice.tools)?;
            self.bring_servers(home, &choice.servers);
        }
        if let Some(database) = t3::database(home).filter(|_| choice.threads) {
            if moving {
                say(Step::Close, 0);
                close::close(home)?;
            }
            self.follow(!moving, &choice.without)?;
            say(Step::Threads, 0);
            self.take_over(&database, &choice.without, &|n| say(Step::Threads, n))?;
        }
        if !choice.chats.is_empty() {
            say(Step::Chats, 0);
            for source in &choice.chats {
                self.import_local(home, *source)?;
            }
        }
        self.drop_first_project()?;
        done.threads = self.count_threads()?;
        if moving {
            say(Step::Space, 0);
            done.freed = self.leave_t3(home)?;
            done.waiting = done.freed.is_none();
        }
        Ok(done)
    }

    /// Threads of this computer. A copy of one elsewhere is not among them.
    fn count_threads(&self) -> Result<usize> {
        let count: i64 = self.db()?.query_row(
            "SELECT count(*) FROM threads WHERE coalesce(source,'') NOT GLOB 'away:*'",
            [],
            |r| r.get(0),
        )?;
        Ok(usize::try_from(count).unwrap_or_default())
    }

    /// Servers T3 Code gave every agent do the same here.
    fn bring_servers(&self, home: &Path, names: &[String]) {
        for offer in t3::servers(home) {
            let (id, manifest) =
                crate::market::plain_server(&offer.name, &offer.server, &offer.asks);
            if names.contains(&offer.name) && !self.extension_home().join(&id).exists() {
                // One that cannot start must not hold up the rest. It is
                // listed under Extensions, switched off.
                let _added = self.add_server((id, manifest), "T3 Code");
            }
        }
    }

    /// The empty project a first start makes is in the way once there are
    /// real ones.
    fn drop_first_project(&self) -> Result<()> {
        let first = self.directory().join("Projects");
        self.write(|db| {
            let empty: Vec<i64> = db
                .prepare(
                    "SELECT id FROM projects p WHERE source IS NULL
                     AND json_extract(roots,'$[0]')=?
                     AND NOT EXISTS(SELECT 1 FROM threads WHERE project=p.id)
                     AND EXISTS(SELECT 1 FROM projects o JOIN threads t ON t.project=o.id
                                WHERE o.id<>p.id AND coalesce(o.source,'') NOT GLOB 'away:*')
                     LIMIT 8",
                )?
                .query_map([first.to_string_lossy()], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for id in empty {
                crate::threads::drop_project(db, id)?;
            }
            Ok(())
        })
    }
}

/// What the person gave this agent: not what its maker or a project did.
fn toolbox(offer: &accounts::Offer, home: &Path) -> Toolbox {
    let found = offer.profile.abilities(home);
    let own = |s: &crate::abilities::Skill| s.origin == crate::abilities::Origin::Personal;
    let mut skills: Vec<_> = found
        .skills
        .into_iter()
        .filter(own)
        .map(|s| s.name)
        .collect();
    skills.sort_by_key(|name| name.to_lowercase());
    skills.dedup();
    let mut servers: Vec<_> = found
        .servers
        .into_iter()
        .filter(|s| s.on && !s.project)
        .map(|s| s.name)
        .collect();
    servers.sort_by_key(|name| name.to_lowercase());
    Toolbox {
        agent: offer.shown.command.clone(),
        name: accounts::called(&offer.shown.command).into(),
        servers,
        skills,
        optional: tools::optional(&offer.shown.command),
    }
}
