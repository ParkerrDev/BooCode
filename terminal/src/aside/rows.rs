//! Which line of the panel shows what.
use crate::{
    act::{Act, Over},
    model::{Aside, Card, Page, Side, TaskState},
};
use std::collections::{BTreeMap, BTreeSet};

/// Files and tasks shown before the rest is only counted.
const FILES: usize = 8;
const TASKS: usize = 12;
const AGENTS: usize = 24;
const MOST_DEEP: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Gap,
    Folder,
    Branch,
    Pull,
    Name(Side),
    File(usize),
    Task(usize),
    /// An agent, and how many agents it is under.
    Agent(usize, u16),
    Queued(usize),
    Meter(usize),
    /// So many more, and where to see them.
    More(usize, Side),
}

impl Row {
    /// What enter or a click does here.
    pub fn act(&self, aside: &Aside) -> Option<Act> {
        Some(match self {
            Self::Pull => Act::Link(aside.pull_link.clone()?),
            Self::Name(side) => Act::Section(*side),
            Self::File(at) => Act::File(*at),
            Self::Agent(at, _) => Act::Open {
                thread: aside.agents.get(*at)?.id,
                beside: false,
            },
            Self::Queued(_) | Self::More(_, Side::Queue) => Act::Over(Over::Queue),
            Self::Meter(_) => Act::Page(Page::Usage),
            Self::More(_, Side::Place) => Act::Page(Page::Changes),
            Self::Folder => Act::Copy(aside.folder.clone()),
            Self::Branch => Act::Copy(aside.branch.clone()?),
            Self::Gap | Self::Task(_) | Self::More(..) => return None,
        })
    }

    /// The keys stop here. What is copied is only for the mouse.
    pub fn stops(&self, aside: &Aside) -> bool {
        !matches!(self, Self::Folder | Self::Branch) && self.act(aside).is_some()
    }
}

/// How much waits in the queue and how many meters there are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Beside {
    pub queue: usize,
    pub meters: usize,
}

fn open(aside: &Aside, side: Side) -> bool {
    !aside.closed.contains(&side)
}

struct Lines<'a> {
    rows: Vec<Row>,
    aside: &'a Aside,
}

impl Lines<'_> {
    /// One section with `count` things, `most` of them shown.
    fn section(&mut self, side: Side, (count, most): (usize, usize), row: impl Fn(usize) -> Row) {
        if count == 0 {
            return;
        }
        if !self.rows.is_empty() {
            self.rows.push(Row::Gap);
        }
        self.rows.push(Row::Name(side));
        if !open(self.aside, side) {
            return;
        }
        // One more line is not worth a line that says so.
        let shown = if count <= most.saturating_add(1) {
            count
        } else {
            most
        };
        self.rows.extend((0..shown).map(row));
        if shown < count {
            self.rows.push(Row::More(count.saturating_sub(shown), side));
        }
    }
}

pub fn rows(aside: &Aside, beside: Beside) -> Vec<Row> {
    let mut rows = Vec::new();
    if !aside.folder.is_empty() {
        rows.push(Row::Folder);
    }
    if aside.branch.is_some() {
        rows.push(Row::Branch);
    }
    if aside.pull.is_some() {
        rows.push(Row::Pull);
    }
    let mut lines = Lines { rows, aside };
    lines.section(Side::Place, (aside.changed.len(), FILES), Row::File);
    let first = first_task(aside);
    lines.section(Side::Tasks, (aside.tasks.len(), TASKS), |at| {
        Row::Task(at.saturating_add(first))
    });
    let agents = tree(&aside.agents);
    lines.section(Side::Agents, (agents.len(), AGENTS), |at| {
        let (card, deep) = agents.get(at).copied().unwrap_or_default();
        Row::Agent(card, deep)
    });
    lines.section(Side::Queue, (beside.queue, 5), Row::Queued);
    lines.section(Side::Usage, (beside.meters, 12), Row::Meter);
    lines.rows
}

/// A long list starts one before the task that runs.
fn first_task(aside: &Aside) -> usize {
    let over = aside.tasks.len().saturating_sub(TASKS);
    if over <= 1 {
        return 0;
    }
    let next = |state| state != TaskState::Done;
    let at = aside.tasks.iter().position(|(_, state)| next(*state));
    at.unwrap_or_default().saturating_sub(1).min(over)
}

/// Agents in the order of a tree: each one right below what started it.
fn tree(cards: &[Card]) -> Vec<(usize, u16)> {
    let ids: BTreeSet<i64> = cards.iter().map(|c| c.id).collect();
    let mut below: BTreeMap<Option<i64>, Vec<usize>> = BTreeMap::new();
    for (at, card) in cards.iter().enumerate() {
        let parent = card.parent.filter(|p| ids.contains(p) && *p != card.id);
        below.entry(parent).or_default().push(at);
    }
    let mut out = Vec::new();
    let roots = below.remove(&None).unwrap_or_default();
    let mut left: Vec<(usize, usize)> = roots.into_iter().rev().map(|at| (at, 0)).collect();
    // Each card is taken once, so this ends.
    while let Some((at, deep)) = left.pop() {
        out.push((at, u16::try_from(deep.min(MOST_DEEP)).unwrap_or_default()));
        let id = cards.get(at).map(|c| c.id);
        let own = id
            .and_then(|id| below.remove(&Some(id)))
            .unwrap_or_default();
        let next = deep.saturating_add(1);
        left.extend(own.into_iter().rev().map(|at| (at, next)));
    }
    // What names each other in a circle has no root.
    out.extend(below.into_values().flatten().map(|at| (at, 0)));
    out
}

/// The first line to show, so that the line `on` can be seen.
pub fn follow(count: usize, on: Option<usize>, top: usize, room: usize) -> usize {
    let top = top.min(count.saturating_sub(room));
    match on {
        Some(on) if on < top => on,
        Some(on) if on >= top.saturating_add(room) => on.saturating_add(1).saturating_sub(room),
        _ => top,
    }
}
