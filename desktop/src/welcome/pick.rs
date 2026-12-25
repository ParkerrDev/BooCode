//! What is chosen on the first page. Only what was left out is kept, so
//! anything found later is chosen too.
use super::{Part, State};
use omarchycode::{
    Source,
    setup::{After, Choice, Toolbox},
    tools::{Kind, Tool},
};
use std::collections::BTreeSet;

/// One thing with a switch of its own.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    /// The threads of one agent in T3 Code.
    Agent(String),
    /// The conversations of one agent on its own.
    Chats(Source),
    Account(String),
    /// A server T3 Code gives to every agent.
    Server(String),
    Tool(Tool),
}

/// The group of T3 Code's own servers, beside those of each agent.
pub const T3: &str = "t3";

pub fn kind(part: Part) -> Kind {
    if part == Part::Skills {
        Kind::Skill
    } else {
        Kind::Server
    }
}

pub fn names(part: Part, tools: &Toolbox) -> &[String] {
    if part == Part::Skills {
        &tools.skills
    } else {
        &tools.servers
    }
}

impl State {
    pub(super) fn on(&self, item: &Item) -> bool {
        !self.off.contains(item)
    }

    /// Everything in a row that can be left out, or in one group of it.
    pub(super) fn items(&self, part: Part, group: Option<&str>) -> Vec<Item> {
        let found = self.found.as_ref();
        let t3 = found.and_then(|f| f.t3.as_ref());
        match part {
            Part::Threads => {
                let agents = t3.into_iter().flat_map(|t3| &t3.agents);
                let chats = found.into_iter().flat_map(|f| &f.chats);
                agents
                    .map(|a| Item::Agent(a.name.clone()))
                    .chain(chats.map(|(source, _)| Item::Chats(*source)))
                    .collect()
            }
            Part::Accounts => found
                .into_iter()
                .flat_map(|f| &f.accounts)
                .map(|a| Item::Account(a.id.clone()))
                .collect(),
            Part::Servers | Part::Skills => {
                let own = t3
                    .filter(|_| part == Part::Servers && group.is_none_or(|g| g == T3))
                    .into_iter()
                    .flat_map(|t3| &t3.servers)
                    .map(|name| Item::Server(name.clone()));
                let boxes = self.tools.iter().flatten();
                let theirs = boxes
                    .filter(|b| b.optional && group.is_none_or(|g| g == b.agent))
                    .flat_map(|b| {
                        names(part, b).iter().map(|name| {
                            Item::Tool(Tool {
                                agent: b.agent.clone(),
                                kind: kind(part),
                                name: name.clone(),
                            })
                        })
                    });
                own.chain(theirs).collect()
            }
        }
    }

    pub(super) fn any(&self, part: Part, group: Option<&str>) -> bool {
        self.items(part, group).iter().any(|item| self.on(item))
    }

    pub(super) fn turn_all(&mut self, part: Part, group: Option<&str>) {
        let items = self.items(part, group);
        if items.iter().any(|item| self.on(item)) {
            self.off.extend(items);
        } else {
            for item in &items {
                self.off.remove(item);
            }
        }
        self.keep_whole();
    }

    pub(super) fn turn(&mut self, item: &Item) {
        if self.off.remove(item) {
            return;
        }
        // Without any account there is nobody to talk to.
        let last = matches!(item, Item::Account(_)) && {
            let accounts = self.items(Part::Accounts, None);
            accounts.iter().filter(|a| self.on(a)).count() < 2
        };
        if !last {
            self.off.insert(item.clone());
            self.keep_whole();
        }
    }

    /// A move takes every thread, so one that is left out ends it.
    fn keep_whole(&mut self) {
        if self.off.iter().any(|item| matches!(item, Item::Agent(_))) {
            self.after = After::Both;
        }
    }

    pub(super) fn choose_after(&mut self, after: After) {
        self.after = after;
        if after == After::Move {
            self.off.retain(|item| !matches!(item, Item::Agent(_)));
        }
    }

    pub(super) fn t3_threads(&self) -> bool {
        let agents = self.items(Part::Threads, None);
        agents
            .iter()
            .any(|a| matches!(a, Item::Agent(_)) && self.on(a))
    }

    pub(super) fn choice(&self) -> Choice {
        let found = self.found.as_ref();
        let t3 = found.and_then(|f| f.t3.as_ref());
        let agents = t3.into_iter().flat_map(|t3| &t3.agents);
        let accounts: BTreeSet<String> = found
            .into_iter()
            .flat_map(|f| &f.accounts)
            .filter(|a| self.on(&Item::Account(a.id.clone())))
            .map(|a| a.id.clone())
            .collect();
        let off = self.off.iter().filter_map(|item| match item {
            Item::Tool(tool) => Some(tool),
            _ => None,
        });
        let back = self
            .was_off
            .iter()
            .filter(|t| self.on(&Item::Tool((*t).clone())));
        Choice {
            threads: self.t3_threads(),
            without: agents
                .filter(|a| !self.on(&Item::Agent(a.name.clone())))
                .flat_map(|a| a.providers.clone())
                .collect(),
            chats: found
                .into_iter()
                .flat_map(|f| &f.chats)
                .map(|(source, _)| *source)
                .filter(|source| self.on(&Item::Chats(*source)))
                .collect(),
            accounts: self
                .off
                .iter()
                .any(|item| matches!(item, Item::Account(_)))
                .then_some(accounts),
            tools: off
                .map(|t| (t.clone(), false))
                .chain(back.map(|t| (t.clone(), true)))
                .collect(),
            servers: t3
                .into_iter()
                .flat_map(|t3| t3.servers.clone())
                .filter(|name| self.on(&Item::Server(name.clone())))
                .collect(),
            after: self.after,
        }
    }
}
