//! Reads the store beside the loop, so typing never waits for the disk. Asked
//! twice for the same thing before it got there, it reads it once.
use super::{
    Event, Tx,
    board::{self, Board},
    changes,
    page::{self, Calls, Leaf},
};
use crate::model::Changed;
use anyhow::Result;
use omarchycode::{Store, github::LinkedItem};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

/// What is behind the panel at the right.
#[derive(Default)]
pub struct Beside {
    pub files: Vec<Changed>,
    pub diff: String,
    pub links: Vec<LinkedItem>,
}

pub enum Loaded {
    Board(Result<Box<Board>>),
    Leaf(i64, Result<Box<Leaf>>),
    Beside(i64, Box<Beside>),
}

#[derive(Default)]
struct Wanted {
    board: Option<BTreeSet<i64>>,
    /// Threads, and how many pages of each.
    leaves: BTreeMap<i64, usize>,
    beside: Option<i64>,
    ended: bool,
}

/// The list is not read again sooner than this many times its own cost.
const REST: u32 = 4;
const PAUSE: Duration = Duration::from_millis(250);

pub struct Loader(Arc<(Mutex<Wanted>, Condvar)>);

fn lock(wanted: &Mutex<Wanted>) -> MutexGuard<'_, Wanted> {
    wanted.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Loader {
    pub fn start(store: Store, tx: Tx) -> Self {
        let shared = Arc::new((Mutex::new(Wanted::default()), Condvar::new()));
        let asked = shared.clone();
        std::thread::spawn(move || work(&store, &tx, &asked));
        Self(shared)
    }

    fn ask(&self, change: impl FnOnce(&mut Wanted)) {
        let (wanted, bell) = &*self.0;
        change(&mut lock(wanted));
        bell.notify_one();
    }

    pub fn board(&self, drafts: BTreeSet<i64>) {
        self.ask(|w| w.board = Some(drafts));
    }

    pub fn leaf(&self, id: i64, pages: usize) {
        self.ask(|w| {
            w.leaves.insert(id, pages);
        });
    }

    pub fn beside(&self, id: i64) {
        self.ask(|w| w.beside = Some(id));
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.ask(|w| w.ended = true);
    }
}

enum Job {
    Board(BTreeSet<i64>),
    Leaf(i64, usize),
    Beside(i64),
}

/// The next thing to read: open threads first, the list once it has rested.
fn next(shared: &(Mutex<Wanted>, Condvar), rested: Instant) -> Option<Job> {
    let (wanted, bell) = shared;
    let mut wanted = lock(wanted);
    loop {
        if wanted.ended {
            return None;
        }
        if let Some((id, pages)) = wanted.leaves.pop_first() {
            return Some(Job::Leaf(id, pages));
        }
        let wait = rested.saturating_duration_since(Instant::now());
        if wait.is_zero()
            && let Some(drafts) = wanted.board.take()
        {
            return Some(Job::Board(drafts));
        }
        if let Some(id) = wanted.beside.take() {
            return Some(Job::Beside(id));
        }
        wanted = if wanted.board.is_some() {
            let woken = bell.wait_timeout(wanted, wait);
            woken.unwrap_or_else(PoisonError::into_inner).0
        } else {
            bell.wait(wanted).unwrap_or_else(PoisonError::into_inner)
        };
    }
}

fn work(store: &Store, tx: &Tx, shared: &(Mutex<Wanted>, Condvar)) {
    let mut calls = Calls::default();
    let mut rested = Instant::now();
    while let Some(job) = next(shared, rested) {
        let loaded = match job {
            Job::Leaf(id, pages) => {
                let leaf = page::read(store, id, pages, &mut calls);
                Loaded::Leaf(id, leaf.map(Box::new))
            }
            Job::Beside(id) => Loaded::Beside(id, Box::new(beside(store, id))),
            Job::Board(drafts) => {
                let began = Instant::now();
                let board = board::read(store, &drafts);
                let rest = began.elapsed().saturating_mul(REST).max(PAUSE);
                rested = Instant::now().checked_add(rest).unwrap_or(rested);
                Loaded::Board(board.map(Box::new))
            }
        };
        if tx.send(Event::Loaded(loaded)).is_err() {
            return;
        }
    }
}

/// Files of a thread on another computer are not here.
pub fn beside(store: &Store, id: i64) -> Beside {
    let mut found = Beside::default();
    let Ok(thread) = store.thread_by_id(id) else {
        return found;
    };
    found.links = store.github_links(id).unwrap_or_default();
    if !matches!(store.origin(id), Ok(None)) {
        return found;
    }
    let review = store.review_changes(thread.project, thread.folder.as_deref(), false);
    let review = review.unwrap_or_default();
    found.files = changes::files(&review);
    found.diff = changes::diff(&review);
    found
}
