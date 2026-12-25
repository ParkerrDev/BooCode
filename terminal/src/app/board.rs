//! The list at the left, read from the store as the desktop's sidebar reads
//! it, so both show the same threads in the same state.
use super::clock::{self, When};
use crate::model::{Card, Meter, State};
use anyhow::Result;
use omarchycode::{
    Project, Provider, Store, Thread,
    away::Origin,
    quota,
    tasks::{State as TaskState, Task},
    thread_link,
    threads::{Facts, Sidebar},
};
use omarchycode_remote::{Away, Elsewhere};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};

/// Rows one list draws.
const ROWS: usize = 256;
/// A list of another computer older than this says nothing about work there.
const CURRENT: i64 = 15 * 60;

/// A thread of another computer that was not opened here yet.
#[derive(Clone, Debug)]
pub struct Distant {
    pub at: Origin,
    pub thread: Away,
}

#[derive(Clone, Default)]
pub struct Board {
    /// False until the store was read once.
    pub read: bool,
    pub cards: Vec<Card>,
    /// The time of each card, in the same order.
    pub times: Vec<When>,
    /// Every thread here, archived ones too, for search.
    pub threads: Vec<Card>,
    pub projects: Vec<Project>,
    pub loose: BTreeSet<i64>,
    pub providers: Vec<Provider>,
    pub meters: Vec<Meter>,
    /// Words about accounts, for the page of usage.
    pub notes: Vec<(String, String)>,
    /// Cards with a number below zero, which stand for threads elsewhere.
    pub distant: BTreeMap<i64, Distant>,
    /// Names of the paired computers.
    pub computers: BTreeMap<String, String>,
    pub tasks: BTreeMap<i64, Vec<Task>>,
    /// Seconds this computer's clock is ahead of UTC.
    pub offset: i64,
}

struct Reader {
    projects: BTreeMap<i64, Project>,
    loose: BTreeSet<i64>,
    sidebar: Sidebar,
    tasks: BTreeMap<i64, Vec<Task>>,
    origins: BTreeMap<i64, Origin>,
    computers: BTreeMap<String, String>,
    drafts: BTreeSet<i64>,
    now: i64,
    /// The program behind each account.
    programs: BTreeMap<String, String>,
}

/// Reads everything again. `drafts` are threads with something unsent here.
pub fn read(store: &Store, drafts: &BTreeSet<i64>) -> Result<Board> {
    let snapshot = store.snapshot()?;
    let copies = store.copies()?;
    let elsewhere = omarchycode_remote::elsewhere(store).unwrap_or_default();
    let mut drafts = drafts.clone();
    drafts.extend(store.left_unsent().unwrap_or_default());
    let mut loose = store.loose_projects(&snapshot.projects);
    loose.extend(&copies.loose);
    let all = snapshot.projects.iter().chain(&copies.projects);
    let reader = Reader {
        projects: all.map(|p| (p.id, p.clone())).collect(),
        loose,
        sidebar: store.sidebar()?,
        tasks: store.task_lists()?,
        origins: copies.threads,
        computers: names(store, &elsewhere),
        drafts,
        now: clock::unix(),
        programs: programs(store)?,
    };
    let (meters, notes) = limits(store, &snapshot.providers).unwrap_or_default();
    let mut board = Board {
        read: true,
        meters,
        notes,
        ..Board::default()
    };
    let mut rows: Vec<Row> = Vec::new();
    for thread in &snapshot.threads {
        let row = reader.row(thread);
        board.threads.push(row.card.clone());
        if reader.listed(thread) {
            rows.push(row);
        }
    }
    rows.extend(reader.distant(&elsewhere, &mut board.distant));
    // What waits below comes last, then the last one worked on first.
    rows.sort_by_key(|r| (r.card.settled, r.card.snoozed, Reverse(r.active)));
    rows.truncate(ROWS);
    for row in rows {
        board.cards.push(row.card);
        board.times.push(row.when);
    }
    board.projects = snapshot.projects;
    board.providers = snapshot.providers;
    board.loose = reader.loose;
    board.computers = reader.computers;
    board.tasks = reader.tasks;
    board.offset = reader.sidebar.offset;
    Ok(board)
}

/// The file name of the program each account runs with.
fn programs(store: &Store) -> Result<BTreeMap<String, String>> {
    let all = store.profiles()?.into_iter().map(|p| {
        let program = p.command.rsplit('/').next().unwrap_or_default();
        (p.name, program.to_owned())
    });
    Ok(all.collect())
}

/// What each computer is called here: the name of its pairing first.
fn names(store: &Store, elsewhere: &[Elsewhere]) -> BTreeMap<String, String> {
    let told = elsewhere.iter().filter(|e| !e.name.is_empty());
    let mut names: BTreeMap<_, _> = told.map(|e| (e.device.clone(), e.name.clone())).collect();
    let known = omarchycode_remote::computers(store.directory()).unwrap_or_default();
    names.extend(known.into_iter().map(|c| (c.id, c.name)));
    names
}

struct Row {
    card: Card,
    when: When,
    active: Option<i64>,
}

impl Reader {
    fn facts(&self, id: i64) -> Option<&Facts> {
        self.sidebar.threads.get(&id)
    }

    /// Neither archived, nor only opened, nor on another computer, whose own
    /// list has it.
    fn listed(&self, t: &Thread) -> bool {
        let facts = self.facts(t.id);
        let blank = facts.is_some_and(|f| f.blank) && !self.drafts.contains(&t.id);
        let archived = facts.is_some_and(|f| f.archived.is_some());
        !blank && !archived && !self.origins.contains_key(&t.id)
    }

    /// The folder a thread works in: its own, or its project's first.
    fn branch(&self, t: &Thread) -> Option<String> {
        let own = t.folder.as_ref();
        let root = own.or_else(|| self.projects.get(&t.project)?.roots.first())?;
        self.sidebar.places.get(root).map(|p| p.branch.clone())
    }

    fn state(&self, t: &Thread) -> State {
        let facts = self.facts(t.id);
        if facts.is_some_and(|f| f.approval) {
            State::Waiting
        } else if t.status == "running" {
            State::Working
        } else if t.status == "failed" {
            State::Failed
        } else if facts.is_some_and(|f| f.unread || f.woke(self.now)) {
            State::Fresh
        } else if self.drafts.contains(&t.id) {
            State::Draft
        } else {
            State::Idle
        }
    }

    fn row(&self, t: &Thread) -> Row {
        let facts = self.facts(t.id);
        let state = self.state(t);
        let chat = self.loose.contains(&t.project);
        let project = self.projects.get(&t.project).filter(|_| !chat);
        let asleep = facts.is_some_and(|f| f.asleep(self.now));
        let started = facts.and_then(|f| f.started).map(|ms| ms.div_euclid(1_000));
        let active = facts.and_then(|f| f.active);
        let when = match started.filter(|_| t.status == "running") {
            Some(at) => When::Working(at),
            None if asleep && state == State::Idle => When::Wakes(facts.and_then(|f| f.wake)),
            None => active.map_or(When::Never, When::Last),
        };
        let origin = self.origins.get(&t.id);
        let card = Card {
            id: t.id,
            title: t.title.clone(),
            project: project.map_or_else(String::new, |p| p.name.clone()),
            agent: self.agent(&t.provider),
            branch: self.branch(t).filter(|_| !chat),
            computer: origin.map(|at| self.computer(&at.device)),
            state,
            time: when.words(self.now),
            tasks: self.tasks.get(&t.id).and_then(|list| done(list)),
            issue: facts.and_then(|f| issues(f.issues)),
            pull: t.pull.as_deref().and_then(number),
            settled: facts.is_some_and(|f| f.settled.is_some()),
            snoozed: asleep,
            parent: t.parent,
            ..Card::default()
        };
        Row { card, when, active }
    }

    /// The program, or the account's own name where nobody knows it here.
    fn agent(&self, account: &str) -> String {
        let program = self.programs.get(account).map(String::as_str);
        let named = program.filter(|p| !p.is_empty() && account != "ChatGPT");
        named.unwrap_or(account).to_owned()
    }

    fn computer(&self, device: &str) -> String {
        let name = self.computers.get(device);
        name.map_or_else(|| "Another computer".to_owned(), Clone::clone)
    }

    /// Threads of paired computers. One with a copy here keeps the copy's
    /// number, the others count down from zero.
    fn distant(&self, lists: &[Elsewhere], found: &mut BTreeMap<i64, Distant>) -> Vec<Row> {
        let copies: BTreeMap<&Origin, i64> =
            self.origins.iter().map(|(id, at)| (at, *id)).collect();
        let mut rows = Vec::new();
        for (list, thread) in lists
            .iter()
            .take(32)
            .flat_map(|list| list.threads.iter().take(64).map(move |t| (list, t)))
        {
            let at = Origin {
                device: list.device.clone(),
                thread: thread.id,
            };
            let below = i64::try_from(found.len()).unwrap_or(i64::MAX);
            let id = copies.get(&at).copied();
            let id = id.unwrap_or_else(|| below.saturating_add(1).saturating_neg());
            rows.push(self.away_row(id, thread, list));
            if id < 0 {
                let thread = thread.clone();
                found.insert(id, Distant { at, thread });
            }
        }
        rows
    }

    fn away_row(&self, id: i64, t: &Away, list: &Elsewhere) -> Row {
        let current = self.now.saturating_sub(list.at) < CURRENT;
        let state = match t.status.as_str() {
            "running" if current => State::Working,
            "failed" => State::Failed,
            _ => State::Idle,
        };
        let when = t.active.map_or(When::Never, When::Last);
        let card = Card {
            id,
            title: t.title.clone(),
            project: if t.loose { "" } else { t.project.as_str() }.to_owned(),
            agent: self.agent(&t.provider),
            branch: t.branch.clone().filter(|_| !t.loose),
            computer: Some(self.computer(&list.device)),
            state,
            time: when.words(self.now),
            ..Card::default()
        };
        Row {
            card,
            when,
            active: t.active,
        }
    }
}

/// Tasks that are done, and all of them.
fn done(list: &[Task]) -> Option<(usize, usize)> {
    let ready = list.iter().filter(|t| t.state == TaskState::Done).count();
    (!list.is_empty()).then_some((ready, list.len()))
}

fn issues(count: u32) -> Option<String> {
    match count {
        0 => None,
        1 => Some("1 issue".to_owned()),
        n => Some(format!("{n} issues")),
    }
}

/// `#42` of a pull request's address.
pub fn number(url: &str) -> Option<String> {
    let label = thread_link::pull_label(url);
    let number = label.split_whitespace().last()?;
    number.starts_with('#').then(|| number.to_owned())
}

/// What is used of each account's windows.
/// Then what else is known of an account: that it is offline, or what it has
/// saved up.
pub fn limits(store: &Store, providers: &[Provider]) -> Result<Limits> {
    let usage = (store.codex_usage()?, store.other_usage()?);
    let groups = quota::groups((&usage.0, &usage.1), providers, &store.profiles()?);
    let now = clock::unix();
    let (mut meters, mut notes) = (Vec::new(), Vec::new());
    for group in &groups {
        let several = group.accounts.iter().filter(|a| a.enabled).count() > 1;
        for account in group.accounts.iter().filter(|a| a.enabled).take(32) {
            let name = if several { &account.name } else { &group.title };
            if TROUBLES.contains(&account.status.as_str()) {
                notes.push((name.clone(), account.status.clone()));
            }
            if account.credits.is_some_and(|n| n > 0) {
                notes.push((name.clone(), quota::credits_line(account, now)));
            }
            for window in account.windows.iter().take(8) {
                meters.push(Meter {
                    account: name.clone(),
                    window: window.label.clone(),
                    used: share(100.0 - quota::left(window)),
                    resets: quota::resets_in(window, now),
                });
            }
        }
    }
    let known = |name: &str| {
        let mut all = groups.iter().flat_map(|g| &g.accounts);
        all.any(|a| a.name == name)
    };
    for provider in providers.iter().take(64) {
        let status = provider.usage_status.as_str();
        if TROUBLES.contains(&status) && !known(&provider.name) {
            notes.push((provider.name.clone(), status.to_owned()));
        }
    }
    Ok((meters, notes))
}

/// Meters, and words about accounts.
pub type Limits = (Vec<Meter>, Vec<(String, String)>);

/// What a person can do something about.
const TROUBLES: [&str; 6] = [
    "Offline",
    "Not connected",
    "Stale",
    "Unavailable",
    "Account unavailable",
    "Select an account",
];

/// Percent as a part of one.
#[expect(clippy::cast_possible_truncation, reason = "it is between 0 and 1")]
pub fn share(percent: f64) -> f32 {
    (percent / 100.0).clamp(0.0, 1.0) as f32
}
