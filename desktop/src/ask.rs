//! Work that leaves the window for a moment: a task with what to do with its
//! answer, and the upkeep that runs by itself while the app is open.
use crate::{Event, Studio, notices::Place};
use omarchycode::{Result, Store, leftovers::Room, notices::Kind};
use rune::Tx;
use std::time::{Duration, Instant};

const MINUTE: Duration = Duration::from_secs(30);
const HOUR: Duration = Duration::from_hours(1);
/// Less room than this part of the disk is worth telling about.
const TIGHT: u64 = 20;

#[derive(Default)]
pub struct Upkeep {
    /// When routines are looked at again.
    routines: Option<Instant>,
    /// When folders are swept again.
    sweep: Option<Instant>,
    pub room: Option<Room>,
}

fn past(at: Option<Instant>) -> bool {
    at.is_none_or(|at| at <= Instant::now())
}

/// Clears what is due, and warns once a day when the disk is nearly full.
fn sweep(store: &Store) -> Result<Room> {
    store.sweep_work()?;
    store.sweep_builds()?;
    let room = store.room()?;
    if room.free < room.total.checked_div(TIGHT).unwrap_or_default() {
        let safe = store.leftovers()?.map_or(0, |(_, found)| {
            found.bytes(omarchycode::leftovers::Verdict::Safe)
        });
        let day = crate::threads::clock::unix().div_euclid(86_400);
        let body = if safe > 0 {
            format!("{} is safe to clear.", crate::storage::size(safe))
        } else {
            "See what agents left behind.".into()
        };
        let title = format!("Only {} free on the disk", crate::storage::size(room.free));
        store.notify_once(
            &format!("disk:{day}"),
            Kind::Info,
            (&title, &body),
            &Place::Storage,
        )?;
    }
    Ok(room)
}

impl Studio {
    /// Runs `work` away from the window and hands its answer to `then`.
    pub fn ask<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&Store) -> Result<T> + Send + 'static,
        then: impl FnOnce(&mut Self, Result<T>, &mut Tx) + Send + 'static,
    ) {
        self.ask_as(true, work, then);
    }

    /// The same for what comes often and must not move the page.
    pub fn ask_still<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&Store) -> Result<T> + Send + 'static,
        then: impl FnOnce(&mut Self, Result<T>, &mut Tx) + Send + 'static,
    ) {
        self.ask_as(false, work, then);
    }

    fn ask_as<T: Send + 'static>(
        &mut self,
        glide: bool,
        work: impl FnOnce(&Store) -> Result<T> + Send + 'static,
        then: impl FnOnce(&mut Self, Result<T>, &mut Tx) + Send + 'static,
    ) {
        let Some(worker) = &self.worker else { return };
        let task = worker.task(move |store| {
            let answer = work(store);
            Event::Then(glide, Box::new(move |s, tx| then(s, answer, tx)))
        });
        if let Err(e) = task {
            self.note = Some(e.to_string());
        }
    }

    /// The answer, or a note on what went wrong.
    pub fn got<T>(&mut self, answer: Result<T>) -> Option<T> {
        match answer {
            Ok(value) => Some(value),
            Err(error) => {
                self.note = Some(error.to_string());
                None
            }
        }
    }

    pub fn start_upkeep(&mut self) {
        self.read_extensions();
        if let Some(store) = &self.store {
            store.fire(omarchycode::extensions::Event::AppStarted, None);
        }
    }

    pub fn poll_upkeep(&mut self, tx: &mut Tx) -> bool {
        if !self.library_ui.interactive || self.worker.is_none() {
            return false;
        }
        if past(self.upkeep.sweep) {
            self.upkeep.sweep = Instant::now().checked_add(HOUR);
            self.ask_still(sweep, |s, room, _| {
                s.upkeep.room = room.ok();
            });
        }
        if past(self.upkeep.routines) {
            self.upkeep.routines = Instant::now().checked_add(MINUTE);
            self.run_due_routines();
        }
        tx.wake_after(MINUTE);
        false
    }
}
