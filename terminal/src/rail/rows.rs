//! Which line of the list shows what, and which of them the keys stop at.
use crate::model::{Card, Group, Rail, State};
use std::collections::{BTreeMap, BTreeSet};

/// Agents shown under one thread. The panel at the right has them all.
const AGENTS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Gap,
    /// The name of a group, and how many threads it has.
    Name(Group, usize),
    /// The first and the second line of a card, by its place in the list.
    Title(usize),
    Facts(usize),
    /// An agent of the card above.
    Agent(usize),
    More(usize),
    /// A thread on one line, for what is done with.
    Thin(usize),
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
            Self::Title(at) | Self::Agent(at) | Self::Thin(at) => Some(Stop::Card(at)),
            Self::Name(group, _) if folds(group) || !unfolded(rail, group) => {
                Some(Stop::Name(group))
            }
            _ => None,
        }
    }

    /// Belongs to what the keys are on.
    pub fn of(self, stop: Stop) -> bool {
        match (self, stop) {
            (
                Self::Title(at) | Self::Facts(at) | Self::Agent(at) | Self::Thin(at),
                Stop::Card(on),
            ) => at == on,
            (Self::Name(group, _), Stop::Name(on)) => group == on,
            _ => false,
        }
    }
}

/// These stay at the bottom and start folded.
pub fn folds(group: Group) -> bool {
    matches!(group, Group::Snoozed | Group::Settled)
}

pub fn unfolded(rail: &Rail, group: Group) -> bool {
    rail.turned.contains(&group) == folds(group)
}

const GROUPS: [Group; 5] = [
    Group::Needs,
    Group::Working,
    Group::Recent,
    Group::Snoozed,
    Group::Settled,
];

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

/// What a card is about, its agents included.
fn group(card: &Card, agents: &[&Card]) -> Group {
    let any = |state| agents.iter().any(|a| a.state == state);
    if card.state == State::Waiting || any(State::Waiting) {
        Group::Needs
    } else if card.state == State::Working || any(State::Working) {
        Group::Working
    } else if card.settled {
        Group::Settled
    } else if card.snoozed {
        Group::Snoozed
    } else if card.state == State::Failed {
        Group::Needs
    } else {
        Group::Recent
    }
}

pub fn tree(cards: &[Card]) -> Tree {
    let known: BTreeMap<i64, usize> = cards.iter().zip(0..).map(|(c, at)| (c.id, at)).collect();
    let mut tree = Tree::default();
    let mut leads = Vec::new();
    for at in 0..cards.len() {
        let top = head(cards, &known, at);
        // Threads that name each other as parents have no head.
        if top == at
            || cards
                .get(top)
                .is_some_and(|c| c.parent.is_some_and(|p| known.contains_key(&p)))
        {
            leads.push(at);
        } else {
            tree.agents.entry(top).or_default().push(at);
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for at in leads {
        let Some(card) = cards.get(at) else { continue };
        let own = tree.agents.get(&at).into_iter().flatten();
        let own: Vec<&Card> = own.filter_map(|a| cards.get(*a)).collect();
        let found = group(card, &own);
        let place = GROUPS.iter().position(|g| *g == found).unwrap_or_default();
        groups.entry(place).or_default().push(at);
    }
    let named = groups.into_iter();
    tree.groups = named
        .filter_map(|(place, cards)| Some((*GROUPS.get(place)?, cards)))
        .collect();
    tree
}

/// Every line of the list. What folds goes to the bottom of `room` lines.
pub fn rows(rail: &Rail, room: usize) -> Vec<Row> {
    let tree = tree(&rail.cards);
    let mut rows = Vec::new();
    let mut low = Vec::new();
    for (group, cards) in &tree.groups {
        let out = if folds(*group) { &mut low } else { &mut rows };
        if folds(*group) || !out.is_empty() {
            out.push(Row::Gap);
        }
        out.push(Row::Name(*group, cards.len()));
        if !unfolded(rail, *group) {
            continue;
        }
        for (n, at) in cards.iter().enumerate() {
            if folds(*group) {
                out.push(Row::Thin(*at));
                continue;
            }
            if n > 0 {
                out.push(Row::Gap);
            }
            out.extend([Row::Title(*at), Row::Facts(*at)]);
            let busy = matches!(group, Group::Needs | Group::Working);
            agents(out, rail, tree.agents.get(at), busy);
        }
    }
    let used = rows.len().saturating_add(low.len());
    if !low.is_empty() {
        rows.extend(std::iter::repeat_n(Row::Gap, room.saturating_sub(used)));
    }
    rows.append(&mut low);
    rows
}

/// Agents that work come first. The others show only while the thread is busy.
fn agents(out: &mut Vec<Row>, rail: &Rail, own: Option<&Vec<usize>>, busy: bool) {
    let mut own = own.cloned().unwrap_or_default();
    let idle = |at: &usize| rail.cards.get(*at).is_none_or(|c| c.state == State::Idle);
    if !busy {
        own.retain(|at| !idle(at));
    }
    own.sort_by_key(idle);
    let more = own.len().saturating_sub(AGENTS);
    out.extend(own.iter().take(AGENTS).map(|at| Row::Agent(*at)));
    if more > 0 {
        out.push(Row::More(more));
    }
}

/// The first line to show, so that `stop` can be seen.
pub fn follow(rows: &[Row], stop: Option<Stop>, top: usize, room: usize) -> usize {
    let most = rows.len().saturating_sub(room);
    let top = top.min(most);
    let own = |row: &Row| stop.is_some_and(|stop| row.of(stop));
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
pub fn whole(rows: &[Row], stop: Option<Stop>, top: usize) -> usize {
    let cut = matches!(rows.get(top), Some(Row::Facts(_) | Row::Agent(_)));
    let rest = rows.iter().skip(top);
    let gone = rest.take_while(|r| !matches!(r, Row::Title(_) | Row::Name(..)));
    let gone: Vec<&Row> = gone.collect();
    if !cut || top == 0 || gone.iter().any(|r| stop.is_some_and(|s| r.of(s))) {
        return top;
    }
    top.saturating_add(gone.len())
}
