use crate::{Page, Query, State, Workspace, net::Thread};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Summary {
    pub total: usize,
    pub running: usize,
    pub reviews: usize,
}

pub struct Agent<'a> {
    pub thread: &'a Thread,
    pub parent: Option<i64>,
    pub depth: usize,
    pub root: i64,
    pub children: Summary,
    pub review: bool,
}

impl Agent<'_> {
    fn absorb(&mut self, child: &Agent<'_>) {
        let running = usize::from(child.thread.status == "running");
        let review = usize::from(child.review);
        let count = &mut self.children;
        count.total = count
            .total
            .saturating_add(child.children.total.saturating_add(1));
        count.running = count
            .running
            .saturating_add(child.children.running.saturating_add(running));
        count.reviews = count
            .reviews
            .saturating_add(child.children.reviews.saturating_add(review));
    }
}

pub fn tree(ws: &Workspace, project: i64) -> Vec<Agent<'_>> {
    group(
        ws,
        ws.threads.iter().filter(|t| t.project == project).collect(),
    )
}

pub fn projects(ws: &Workspace) -> BTreeMap<i64, Vec<Agent<'_>>> {
    let mut by_project = BTreeMap::<i64, Vec<&Thread>>::new();
    for thread in &ws.threads {
        by_project.entry(thread.project).or_default().push(thread);
    }
    by_project
        .into_iter()
        .map(|(id, threads)| (id, group(ws, threads)))
        .collect()
}

fn group<'a>(ws: &Workspace, threads: Vec<&'a Thread>) -> Vec<Agent<'a>> {
    let ids: BTreeSet<_> = threads.iter().map(|t| t.id).collect();
    let mut children = BTreeMap::<i64, Vec<&Thread>>::new();
    let mut roots = Vec::new();
    for &thread in &threads {
        if let Some(id) = thread.parent.filter(|p| *p != thread.id && ids.contains(p)) {
            children.entry(id).or_default().push(thread);
        } else {
            roots.push(thread);
        }
    }
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    // A missing parent or an imported cycle must leave every conversation reachable.
    for top in roots.into_iter().chain(threads) {
        if seen.contains(&top.id) {
            continue;
        }
        let mut stack = vec![(top, None, 0_usize)];
        for _ in 0..=ids.len() {
            let Some((thread, parent, depth)) = stack.pop() else {
                break;
            };
            if !seen.insert(thread.id) {
                continue;
            }
            rows.push(Agent {
                thread,
                parent,
                depth,
                root: top.id,
                review: ws.control
                    && thread.status == "running"
                    && ws.pending_reviews.contains(&thread.id),
                children: Summary::default(),
            });
            if let Some(next) = children.remove(&thread.id) {
                stack.extend(
                    next.into_iter()
                        .rev()
                        .map(|t| (t, Some(thread.id), depth.saturating_add(1))),
                );
            }
        }
    }
    summarize(&mut rows);
    rows
}

fn summarize(rows: &mut [Agent<'_>]) {
    let indices: BTreeMap<_, _> = rows
        .iter()
        .enumerate()
        .map(|(i, a)| (a.thread.id, i))
        .collect();
    for i in (0..rows.len()).rev() {
        let Some((before, rest)) = rows.split_at_mut_checked(i) else {
            return;
        };
        if let Some(agent) = rest.first()
            && let Some(idx) = agent.parent.and_then(|id| indices.get(&id))
            && let Some(parent) = before.get_mut(*idx)
        {
            parent.absorb(agent);
        }
    }
}

pub fn visible<'a>(
    rows: &'a [Agent<'a>],
    folded: &'a BTreeSet<i64>,
    family: Option<i64>,
) -> impl Iterator<Item = &'a Agent<'a>> {
    let mut hidden = 0_usize;
    rows.iter().filter(move |a| {
        if family.is_some_and(|root| a.root != root) {
            return false;
        }
        if hidden > 0 {
            hidden = hidden.saturating_sub(1);
            return false;
        }
        if folded.contains(&a.thread.id) {
            hidden = a.children.total;
        }
        true
    })
}

impl State {
    pub fn open_agents(&mut self) {
        if self.busy || self.held.is_some() || self.page != Page::Chat {
            return;
        }
        self.page = Page::Agents;
        self.refresh = None;
        self.reveal_agent();
        self.request(Query::Projects);
    }

    fn reveal_agent(&mut self) {
        let Some(project) = self.project() else {
            return;
        };
        let rows = tree(&self.ws, project);
        let mut path = Some(self.thread);
        for agent in rows.iter().rev() {
            if path == Some(agent.thread.id) {
                self.folded.remove(&agent.thread.id);
                path = agent.parent;
            }
        }
    }

    pub fn install_workspace(&mut self, mut ws: Workspace) {
        ws.face(self.here());
        // Among several computers, one that joins may add what others lack.
        let changed = self.ws.control != ws.control && (ws.machines.len() < 2 || !ws.control);
        if self.page != Page::Connect && changed {
            if self.page == Page::Agents {
                self.persist_private();
                self.pause_queue();
                self.transcript.activity = None;
                self.transcript.turn = None;
            }
            self.error = "Access changed. Reconnect for control access.".into();
            ws.control = false;
        }
        if !ws.control {
            ws.pending_reviews.clear();
        }
        self.take_list(ws);
        let ids: BTreeSet<_> = self.ws.threads.iter().map(|t| t.id).collect();
        self.folded.retain(|id| ids.contains(id));
    }

    pub fn update_agents(&mut self, ws: Workspace, tx: &mut rune::Tx) {
        self.refresh = None;
        self.install_workspace(ws);
        let Some(project) = self.project() else {
            return;
        };
        let rows = tree(&self.ws, project);
        if let Some(current) = rows.iter().find(|r| r.thread.id == self.thread)
            && rows
                .iter()
                .any(|r| r.root == current.root && r.thread.status == "running")
        {
            self.refresh = Some(Instant::now());
            tx.wake_after(Duration::from_secs(2));
        }
    }

    pub fn select_agent(&mut self, id: i64) {
        if self.busy {
            return;
        }
        if self.page == Page::Agents {
            if self.thread == id {
                self.back();
                return;
            }
            self.save_draft();
        }
        self.chat(id);
    }
}
