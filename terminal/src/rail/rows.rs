//! Which line of the list shows what, and which of them the keys stop at.
use crate::model::{Card, Group, Rail, State};
use std::collections::{BTreeMap, BTreeSet};

/// Agents shown under one thread. The panel at the right has them all.
const AGENTS: usize = 5;
/// Cards have a border in a list that is at least this high.
pub const BOXES: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Gap,
    /// The name of a group, and how many threads it has.
    Name(Group, usize),
    /// The edges of a card, by its place in the list.
    Top(usize),
    Bottom(usize),
    /// The first and the second line of a card.
    Title(usize),
    Facts(usize),
    /// An agent, and the card it is in.
    Agent(usize, usize),
    /// So many more agents of this card.
    More(usize, usize),
    /// A thread on one line, for what is done with.
    Thin(usize),
    /// A project without threads, by its place among the projects.
    Bare(usize),
}

/// Something the keys can be on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Card(usize),
    Name(Group),
}

impl Row {
    pub fn stop(self, rail: &Rail) -> Option<Stop> {
        match self {
            Self::Title(at) | Self::Agent(at, _) | Self::Thin(at) => Some(Stop::Card(at)),
            Self::Name(group, count) if folds(group) || count == 0 || !unfolded(rail, group) => {
                Some(Stop::Name(group))
            }
            Self::Bare(at) => rail
                .projects
                .get(at)
                .map(|(_, name)| Stop::Name(Group::project(name))),
            _ => None,
        }
    }

    /// The card this line is a part of.
    pub fn card(self) -> Option<usize> {
        match self {
            Self::Top(at)
            | Self::Bottom(at)
            | Self::Title(at)
            | Self::Facts(at)
            | Self::More(at, _)
            | Self::Thin(at)
            | Self::Agent(_, at) => Some(at),
            Self::Gap | Self::Name(..) | Self::Bare(_) => None,
        }
    }

    /// Belongs to what the keys are on.
    pub fn of(self, stop: Stop, rail: &Rail) -> bool {
        match (self, stop) {
            (Self::Agent(at, _), Stop::Card(on)) => at == on,
            (Self::Name(group, _), Stop::Name(on)) => group == on,
            (Self::Bare(_), Stop::Name(_)) => self.stop(rail) == Some(stop),
            (_, Stop::Card(on)) => self.card() == Some(on),
            _ => false,
        }
    }

    /// What is above this line has nothing to do with it.
    fn first(self) -> bool {
        matches!(
            self,
            Self::Gap | Self::Name(..) | Self::Top(_) | Self::Thin(_) | Self::Bare(_)
        )
    }
}

/// These stay at the bottom and start folded.
pub fn folds(group: Group) -> bool {
    matches!(group, Group::Bare | Group::Snoozed | Group::Settled)
}

pub fn unfolded(rail: &Rail, group: Group) -> bool {
    // With nothing else in the list, its projects are what there is to see.
    let folded = folds(group) && !(group == Group::Bare && rail.cards.is_empty());
    rail.turned.contains(&group) == folded
}

/// The cards that lead, by group, and the agents below each.
#[derive(Default)]
pub struct Tree {
    pub groups: Vec<(Group, Vec<usize>)>,
    pub agents: BTreeMap<usize, Vec<usize>>,
}

/// The thread at the head of a chain of agents, when it is in the list.
fn head(cards: &[Card], known: &BTreeMap<i64, usize>, at: usize) -> usize {
    let mut top = at;
    let mut seen = BTreeSet::from([at]);
    for _ in 0..16 {
        let parent = cards.get(top).and_then(|c| c.parent);
        match parent.and_then(|id| known.get(&id)) {
            Some(next) if seen.insert(*next) => top = *next,
            _ => break,
        }
    }
    top
}

/// Something goes on in it or in one of its agents.
fn busy(card: &Card, agents: &[&Card]) -> bool {
    let works = |c: &Card| matches!(c.state, State::Waiting | State::Working);
    works(card) || agents.iter().any(|a| works(a))
}

fn group(card: &Card, agents: &[&Card], recent: bool) -> Group {
    if !busy(card, agents) && card.settled {
        Group::Settled
    } else if !busy(card, agents) && card.snoozed {
        Group::Snoozed
    } else if recent {
        Group::All
    } else if card.project.is_empty() {
        Group::Loose
    } else {
        Group::project(&card.project)
    }
}

/// Every group in its order: chats, the projects as the person has them, then
/// those only another computer has, and what is done with.
fn order(rail: &Rail, found: &BTreeMap<Group, Vec<usize>>) -> Vec<Group> {
    let mut all = vec![Group::All, Group::Loose];
    all.extend(rail.projects.iter().map(|(_, name)| Group::project(name)));
    all.extend(rail.cards.iter().map(|c| Group::project(&c.project)));
    all.extend([Group::Snoozed, Group::Settled]);
    let mut seen = BTreeSet::new();
    all.retain(|group| found.contains_key(group) && seen.insert(*group));
    all
}

pub fn tree(rail: &Rail) -> Tree {
    let cards = rail.cards.as_slice();
    let known: BTreeMap<i64, usize> = cards.iter().zip(0..).map(|(c, at)| (c.id, at)).collect();
    let mut tree = Tree::default();
    let mut leads = Vec::new();
    for at in 0..cards.len() {
        let top = head(cards, &known, at);
        // Threads that name each other as parents have no head.
        let parent = cards.get(top).and_then(|c| c.parent);
        if top == at || parent.is_some_and(|p| known.contains_key(&p)) {
            leads.push(at);
        } else {
            tree.agents.entry(top).or_default().push(at);
        }
    }
    let mut found: BTreeMap<Group, Vec<usize>> = BTreeMap::new();
    for at in leads {
        let Some(card) = cards.get(at) else { continue };
        let own = tree.agents.get(&at).into_iter().flatten();
        let own: Vec<&Card> = own.filter_map(|a| cards.get(*a)).collect();
        found
            .entry(group(card, &own, rail.recent))
            .or_default()
            .push(at);
    }
    let named = order(rail, &found).into_iter();
    tree.groups = named
        .filter_map(|group| Some((group, found.remove(&group)?)))
        .collect();
    tree
}

/// Every line of the list. What folds goes to the bottom of `room` lines.
pub fn rows(rail: &Rail, room: usize) -> Vec<Row> {
    let tree = tree(rail);
    let (mut rows, mut low) = (Vec::new(), Vec::new());
    for (group, cards) in &tree.groups {
        if folds(*group) {
            low.push(Row::Name(*group, cards.len()));
            if unfolded(rail, *group) {
                low.extend(cards.iter().map(|at| Row::Thin(*at)));
            }
            continue;
        }
        if matches!(group, Group::Project(_)) {
            if !rows.is_empty() && room >= BOXES {
                rows.push(Row::Gap);
            }
            rows.push(Row::Name(*group, cards.len()));
        }
        if unfolded(rail, *group) {
            for at in cards {
                card(&mut rows, rail, (*at, tree.agents.get(at)), room >= BOXES);
            }
        }
    }
    let mut low = [bare(rail, &tree), low].concat();
    let used = rows.len().saturating_add(low.len());
    if !low.is_empty() && !rows.is_empty() {
        let free = room.saturating_sub(used).max(1);
        rows.extend(std::iter::repeat_n(Row::Gap, free));
    }
    rows.append(&mut low);
    rows
}

/// Projects that have nothing in the list, only where projects are shown.
fn bare(rail: &Rail, tree: &Tree) -> Vec<Row> {
    let shown = |name: &str| tree.groups.iter().any(|(g, _)| *g == Group::project(name));
    let all = rail.projects.iter().enumerate().take(256);
    let found = all.filter(|(_, (_, name))| !rail.recent && !shown(name));
    let found: Vec<Row> = found.map(|(at, _)| Row::Bare(at)).collect();
    if found.is_empty() {
        return found;
    }
    let mut rows = vec![Row::Name(Group::Bare, found.len())];
    if unfolded(rail, Group::Bare) {
        rows.extend(found);
    }
    rows
}

/// One thread with its agents, in a border when there is room.
fn card(out: &mut Vec<Row>, rail: &Rail, (at, own): (usize, Option<&Vec<usize>>), boxed: bool) {
    if boxed {
        out.push(Row::Top(at));
    }
    out.extend([Row::Title(at), Row::Facts(at)]);
    let mut own = own.cloned().unwrap_or_default();
    let idle = |at: &usize| rail.cards.get(*at).is_none_or(|c| c.state == State::Idle);
    let cards: Vec<&Card> = own.iter().filter_map(|a| rail.cards.get(*a)).collect();
    // Agents that work come first. The others show only while it is busy.
    if !rail.cards.get(at).is_some_and(|c| busy(c, &cards)) {
        own.retain(|at| !idle(at));
    }
    own.sort_by_key(idle);
    let more = own.len().saturating_sub(AGENTS);
    out.extend(own.iter().take(AGENTS).map(|agent| Row::Agent(*agent, at)));
    if more > 0 {
        out.push(Row::More(at, more));
    }
    if boxed {
        out.push(Row::Bottom(at));
    }
}

/// The first line to show, so that `stop` can be seen.
pub fn follow(rows: &[Row], (stop, rail): (Option<Stop>, &Rail), top: usize, room: usize) -> usize {
    let most = rows.len().saturating_sub(room);
    let top = top.min(most);
    let own = |row: &Row| stop.is_some_and(|stop| row.of(stop, rail));
    let Some(first) = rows.iter().position(own) else {
        return top;
    };
    let last = rows.iter().rposition(own).unwrap_or(first);
    let named = first.checked_sub(1).and_then(|at| rows.get(at));
    let first = match named {
        Some(Row::Name(..)) => first.saturating_sub(1),
        _ => first,
    };
    if first < top {
        first
    } else if last >= top.saturating_add(room) {
        last.saturating_add(1).saturating_sub(room)
    } else {
        top
    }
}

/// Leaves out the second half of a card that is cut at the top, as long as
/// everything below it still fits.
pub fn whole(rows: &[Row], (stop, rail): (Option<Stop>, &Rail), top: usize) -> usize {
    let above = top.checked_sub(1).and_then(|at| rows.get(at));
    let here = rows.get(top);
    let same = here.and_then(|r| r.card()) == above.and_then(|r| r.card());
    let cut = same && here.is_some_and(|r| !r.first());
    if !cut {
        return top;
    }
    let card = here.and_then(|r| r.card());
    let gone = rows.iter().skip(top).take_while(|r| r.card() == card);
    let gone: Vec<&Row> = gone.collect();
    if gone.iter().any(|r| stop.is_some_and(|s| r.of(s, rail))) {
        return top;
    }
    top.saturating_add(gone.len())
}
