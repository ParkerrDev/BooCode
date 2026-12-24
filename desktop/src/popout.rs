//! Moves a pane or a panel to the terminal app, and back when its thread is
//! opened here again. A pane leaves only once the terminal has what was
//! written in it.
mod start;
#[cfg(test)]
mod tests;
mod view;

use crate::{
    Panel, Studio, Target,
    layout::{DRAFT_LIMIT, Pane},
    side::Tab,
    worker::Event,
};
use omarchycode::seat::{Place, Unsent};
use rune::Tx;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::{Duration, Instant},
};

/// A killed terminal tells nobody, so while one is open it is looked for.
const PULSE: Duration = Duration::from_secs(1);
/// The least time between two looks, however much is written there.
const REST: Duration = Duration::from_millis(150);
/// How long a terminal has to give a thread back.
const ANSWER: Duration = Duration::from_secs(8);

#[derive(Default)]
pub struct State {
    held: BTreeSet<Place>,
    going: Option<Going>,
    /// Asked for once the message being sent is on its way.
    soon: Option<Input>,
    /// Threads asked back from a terminal, and until when.
    asked: BTreeMap<i64, Instant>,
    /// Drafts that cannot be taken in now, so they are said only once.
    stuck: BTreeSet<i64>,
    looked: Option<Instant>,
    fresh: bool,
    /// Runs in place of a real terminal.
    #[cfg(test)]
    stand_in: Option<Vec<String>>,
}

/// What is on its way, as it was when it was handed over.
struct Going {
    place: Place,
    unsent: Unsent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Pane(u8),
    /// A thread of the list, on screen or not.
    Thread(i64),
    Usage,
    Changes,
    /// Opens it here again and closes it in the terminal.
    Back(Target),
}

/// Whether a file says who sits where. Drafts are left out: they are written
/// all the time and are not this window's while somebody sits there.
pub fn is_seat(path: &Path) -> bool {
    let kind = path.extension().and_then(|e| e.to_str());
    let folder = path.parent().and_then(Path::file_name);
    folder.is_some_and(|f| f == "seats") && matches!(kind, Some("seat" | "show" | "refused"))
}

/// Has the window look at who sits where.
pub fn look() -> Event {
    Event::Then(false, Box::new(|s, _| s.popout.fresh = false))
}

/// What nobody sent yet in a pane.
fn unsent(pane: &Pane) -> Unsent {
    let (queue, running) = pane.queue.waiting();
    Unsent {
        draft: crate::references::markdown(&pane.draft),
        files: pane.files.clone(),
        quotes: pane.citations(),
        organizer: pane.organizer,
        queue,
        running,
    }
}

impl Pane {
    /// Whether what a terminal left fits beside what is here.
    fn has_room(&self, left: &Unsent) -> bool {
        let files = left.files.iter().filter(|f| !self.files.contains(f));
        let own = self.citations();
        let quotes = left.quotes.iter().filter(|q| !own.contains(q));
        self.queue.fits(&left.queue)
            && self.files.len().saturating_add(files.count()) <= omarchycode::MAX_FILES
            && own.len().saturating_add(quotes.count()) <= omarchycode::MAX_CITATIONS
            && self.draft.text.len().saturating_add(left.draft.len())
                <= omarchycode::MAX_PROMPT_BYTES.saturating_mul(2)
    }

    /// Puts what a terminal left before what was written here since. Taking
    /// the same in twice changes nothing.
    fn rejoin(&mut self, left: Unsent, running: bool, workspace: Option<u128>) {
        let own = crate::references::markdown(&self.draft);
        if !left.draft.is_empty() && !own.contains(&left.draft) {
            let text = if own.trim().is_empty() {
                left.draft
            } else {
                format!("{}\n\n{own}", left.draft)
            };
            let focused = self.draft.focused;
            self.draft = crate::references::restore(&text, workspace);
            self.draft.set_caret(self.draft.text.len());
            self.draft.focused = focused;
        }
        for file in left.files {
            if !self.files.contains(&file) {
                self.files.push(file);
            }
        }
        let own = self.citations();
        let new = left.quotes.into_iter().filter(|q| !own.contains(q));
        self.quotes.extend(new.map(Into::into));
        self.organizer |= left.organizer;
        self.queue.rejoin(left.queue, running);
    }

    /// Lets go of what the terminal has. What changed since stays.
    fn give(&mut self, given: &Unsent) {
        let now = unsent(self);
        if now.queue == given.queue {
            self.queue = crate::outbox::Queue::default();
        }
        if now.draft == given.draft && now.files == given.files && now.quotes == given.quotes {
            self.draft.clear();
            self.files.clear();
            self.quotes.clear();
            self.organizer = false;
        }
    }
}

impl Studio {
    pub fn popout_input(&mut self, input: Input, tx: &mut Tx) {
        self.close_thread_menus();
        match input {
            Input::Back(target) => self.call_back(target, tx),
            Input::Usage => self.pop_page(Place::Usage),
            Input::Changes => self.pop_page(Place::Changes),
            Input::Pane(_) | Input::Thread(_) if self.panel.is_none() => {
                self.popout.soon = Some(input);
                self.pop_soon(tx);
            }
            Input::Pane(_) | Input::Thread(_) => (),
        }
    }

    /// Whether a thread is open in a terminal.
    pub fn popped(&self, thread: i64) -> bool {
        self.popout.held.contains(&Place::Thread(thread))
    }

    /// Whether this place can go now, and says why not.
    fn may_go(&mut self, place: Place) -> bool {
        let why = if self.popout.going.is_some() {
            "Another terminal is still opening."
        } else if self.popout.held.contains(&place) {
            "It is open in a terminal already."
        } else {
            return true;
        };
        self.note = Some(why.into());
        false
    }

    /// Goes as soon as nothing of the pane is halfway anywhere else.
    fn pop_soon(&mut self, tx: &mut Tx) {
        let number = match self.popout.soon {
            Some(Input::Pane(n)) => Some(n),
            Some(Input::Thread(id)) => {
                let shown = self.panes().find(|p| p.target.thread == Some(id));
                shown.map(|p| p.number)
            }
            _ => return,
        };
        let thread = match self.popout.soon {
            Some(Input::Thread(id)) => Some(id),
            _ => number
                .and_then(|n| self.pane(n))
                .and_then(|p| p.target.thread),
        };
        let why = if number.is_some_and(|n| self.dictating(n)) {
            Some("Finish dictating first.")
        } else if self.changing(thread) {
            Some("Save or leave the message you are changing first.")
        } else {
            None
        };
        if let Some(why) = why {
            self.popout.soon = None;
            self.note = Some(why.into());
            return;
        }
        if self.halfway(thread) {
            tx.wake_after(REST);
            return;
        }
        self.popout.soon = None;
        if let Some(id) = thread.or_else(|| self.begin_thread(number)) {
            self.pop_thread(id);
        }
    }

    fn dictating(&self, number: u8) -> bool {
        let dictation = &self.speech.dictation;
        dictation.recording_in(number) || dictation.transcribing == Some(number)
    }

    /// A message of this thread is open for a change, which is typed text too.
    fn changing(&self, thread: Option<i64>) -> bool {
        use crate::inplace::What;
        self.editing_unsaved()
            && self.inplace.as_ref().is_some_and(|edit| match edit.what {
                What::Queued(id, _) => Some(id) == thread,
                What::Message(..) => self.active.target.thread == thread,
            })
    }

    /// Something is being saved, or a message is out and has no turn yet. If
    /// it fails it has to find its way back into this pane.
    fn halfway(&self, thread: Option<i64>) -> bool {
        let Some(id) = thread else {
            return self.pending.write;
        };
        let starts = self
            .jobs
            .get(&id)
            .is_some_and(|job| job.live.turn.is_none() && !job.input.listens && !job.input.local());
        self.pending.write || starts || self.home(id).is_some_and(|p| p.queue.leaving())
    }

    /// A pane nobody has written in gets its thread now.
    fn begin_thread(&mut self, number: Option<u8>) -> Option<i64> {
        let store = self.store.clone()?;
        let pane = self.pane(number?)?;
        let (target, provider) = (pane.target, pane.provider.clone());
        match store.thread(target.project, &provider, target.parent) {
            Ok(id) => {
                let pane = self.pane_mut(number?)?;
                pane.target.thread = Some(id);
                pane.target.parent = None;
                self.persist();
                Some(id)
            }
            Err(error) => {
                self.note = Some(error.to_string());
                None
            }
        }
    }

    fn pop_thread(&mut self, id: i64) {
        let place = Place::Thread(id);
        let Some(store) = self.store.clone() else {
            return;
        };
        if !self.may_go(place) {
            return;
        }
        // What an earlier terminal left goes along.
        if store.left_unsent().is_ok_and(|all| all.contains(&id))
            && let Err(error) = self.adopt(&store, id)
        {
            self.note = Some(format!("Not moved. {error}"));
            return;
        }
        // On disk here first, whatever becomes of the terminal.
        if let Err(error) = self.save_workspace() {
            self.note = Some(format!("Not moved. {error}"));
            return;
        }
        let unsent = self.home(id).map_or_default(unsent);
        if let Err(error) = store.hand_over(id, &unsent) {
            self.note = Some(format!("Not moved. {error}"));
            return;
        }
        if let Some(pane) = self.home_mut(id) {
            // Two apps must not send the same line.
            pane.queue.set_running(false);
        }
        self.depart(Going { place, unsent });
    }

    fn pop_page(&mut self, place: Place) {
        if self.may_go(place) {
            self.depart(Going {
                place,
                unsent: Unsent::default(),
            });
        }
    }

    fn depart(&mut self, going: Going) {
        let place = going.place;
        let beside = self.active.target.thread;
        #[cfg(test)]
        let stand_in = self.popout.stand_in.clone();
        #[cfg(not(test))]
        let stand_in: Option<Vec<String>> = None;
        self.popout.going = Some(going);
        let task = self.worker.as_ref().map(|worker| {
            worker.task(move |store| {
                let there = start::open(store, (place, beside), stand_in.as_deref());
                Event::Then(true, Box::new(move |s, tx| s.arrived(there, tx)))
            })
        });
        match task {
            Some(Ok(())) => self.note = None,
            Some(Err(error)) => self.stayed(&error.to_string()),
            None => self.stayed("Reopen the window first."),
        }
    }

    /// No terminal came up. Everything is as it was.
    fn stayed(&mut self, why: &str) {
        if let Some(Going { place, unsent }) = self.popout.going.take()
            && let Place::Thread(id) = place
        {
            if let Some(store) = &self.store {
                let _kept = store.take_back(id);
            }
            if let Some(pane) = self.home_mut(id) {
                pane.queue.set_running(unsent.running);
            }
        }
        self.note = Some(format!("Not moved. {why}"));
    }

    fn arrived(&mut self, there: Result<(), String>, tx: &mut Tx) {
        if let Err(why) = there {
            self.stayed(&why);
            return;
        }
        let Some(Going { place, unsent }) = self.popout.going.take() else {
            return;
        };
        self.popout.held.insert(place);
        self.popout.fresh = false;
        match place {
            Place::Thread(id) => self.went(id, &unsent, tx),
            Place::Usage => {
                self.accounts.limits.open = false;
                if self.panel == Some(Panel::Settings)
                    && self.section == crate::settings::Page::Usage
                {
                    self.dismiss(tx);
                }
            }
            Place::Changes => {
                if self.panel == Some(Panel::Changes) {
                    self.dismiss(tx);
                }
                if self.side_tab() == Some(Tab::Changes) {
                    self.toggle_side();
                }
            }
        }
    }

    /// The terminal has the thread, so its pane goes from here.
    fn went(&mut self, id: i64, given: &Unsent, tx: &mut Tx) {
        let mut later = false;
        if let Some(pane) = self.home_mut(id) {
            pane.give(given);
            later = pane.has_draft();
        }
        self.drafts
            .retain(|p| p.target.thread != Some(id) || p.has_draft());
        let shown = self.panes().find(|p| p.target.thread == Some(id));
        if let Some(number) = shown.map(|p| p.number) {
            self.vacate(number);
        }
        self.note = later.then(|| "What you wrote since is kept here.".into());
        self.track_threads();
        self.persist();
        self.refresh();
        if self.panel.is_none() {
            self.focus_editor(tx);
        }
        if let Err(error) = self.save_workspace() {
            self.note = Some(format!("Could not save desktop session. {error}"));
        }
    }

    /// Takes a pane away. The last one leaves a new thread in its place.
    fn vacate(&mut self, number: u8) {
        let gone = if self.active.number == number {
            let next = self.others.pop_first().map_or_else(
                || {
                    let target = Target::blank(self.active.target.project);
                    Pane::new(number, target, self.data.default_provider())
                },
                |(_, next)| next,
            );
            Some(std::mem::replace(&mut self.active, next))
        } else {
            self.others.remove(&number)
        };
        self.expanded &= !self.others.is_empty();
        if let Some(mut pane) = gone.filter(Pane::has_draft) {
            pane.draft.focused = false;
            self.drafts.push(pane);
        }
    }

    /// Opens a thread here at once. Its draft follows when the terminal lets go.
    fn call_back(&mut self, target: Target, tx: &mut Tx) {
        self.select(target, tx);
        let shown = self.active.target.thread;
        let (Some(id), Some(store)) = (target.thread.filter(|id| shown == Some(*id)), &self.store)
        else {
            return;
        };
        match store.want(id) {
            Ok(()) => {
                if let Some(until) = Instant::now().checked_add(ANSWER) {
                    self.popout.asked.insert(id, until);
                }
                self.popout.fresh = false;
            }
            Err(error) => self.note = Some(error.to_string()),
        }
    }

    pub fn poll_popout(&mut self, tx: &mut Tx) -> bool {
        if self.popout.soon.is_some() {
            self.pop_soon(tx);
        }
        let since = self.popout.looked.map(|at| at.elapsed());
        let waits = !self.popout.held.is_empty() || !self.popout.asked.is_empty();
        let due = match since {
            None => true,
            Some(since) if self.popout.fresh => waits && since >= PULSE,
            Some(since) => since >= REST,
        };
        if due {
            self.popout.fresh = true;
            self.popout.looked = Some(Instant::now());
        } else if !self.popout.fresh {
            tx.wake_after(REST);
        }
        if waits {
            tx.wake_after(PULSE);
        }
        due && self.look_around(tx)
    }

    fn look_around(&mut self, tx: &mut Tx) -> bool {
        let Some(store) = self.store.clone() else {
            return false;
        };
        let Ok(held) = store.seated() else {
            return false;
        };
        let mut changed = held != self.popout.held;
        self.popout.held = held;
        for id in store.left_unsent().unwrap_or_default() {
            changed |= self.take_in(&store, id);
        }
        for id in store.sent_here().unwrap_or_default() {
            if let Some(thread) = self.thread(id) {
                let target = Target {
                    project: thread.project,
                    thread: Some(id),
                    parent: None,
                };
                self.select(target, tx);
                changed = true;
            }
        }
        changed | self.hear_back(&store)
    }

    /// What became of the threads that were asked back.
    fn hear_back(&mut self, store: &omarchycode::Store) -> bool {
        let before = self.popout.asked.len();
        let mut asked = std::mem::take(&mut self.popout.asked);
        asked.retain(|id, until| {
            if !self.popped(*id) {
                return false;
            }
            let why = if store.refused(*id).unwrap_or(false) {
                "An agent works in the terminal. What is written there comes back when it closes."
            } else if *until <= Instant::now() {
                "The terminal does not answer. What is written there comes back when it closes."
            } else {
                return true;
            };
            self.note = Some(why.into());
            false
        });
        self.popout.asked = asked;
        before != self.popout.asked.len()
    }

    /// Picks up what a closed terminal left. The first window takes every
    /// draft, others only those of threads they show.
    fn take_in(&mut self, store: &omarchycode::Store, id: i64) -> bool {
        let going = self.popout.going.as_ref().map(|g| g.place);
        let first = self.session.as_ref().is_some_and(|s| s.primary);
        if going == Some(Place::Thread(id)) || (self.home(id).is_none() && !first) {
            return false;
        }
        let taken = self.adopt(store, id);
        self.drafts
            .retain(|p| p.target.thread != Some(id) || p.has_draft());
        match taken {
            Ok(changed) => {
                self.popout.stuck.remove(&id);
                changed
            }
            Err(error) => {
                let new = self.popout.stuck.insert(id);
                if new {
                    self.note = Some(format!("A draft from the terminal waits. {error}"));
                }
                new
            }
        }
    }

    fn adopt(&mut self, store: &omarchycode::Store, id: i64) -> anyhow::Result<bool> {
        let left = store.unsent(id)?.unwrap_or_default();
        let thread = match store.thread_by_id(id) {
            Ok(thread) => thread,
            Err(_) if store.thread_deleted(id)? => return Ok(store.take_back(id)?),
            Err(error) => return Err(error.into()),
        };
        if self.home(id).is_none() {
            anyhow::ensure!(
                self.drafts.len() < DRAFT_LIMIT,
                "Finish another draft first."
            );
            let target = Target {
                project: thread.project,
                thread: Some(id),
                parent: None,
            };
            self.drafts.push(Pane::new(1, target, thread.provider));
        }
        let live = self.jobs.contains_key(&id);
        let workspace = self.data.workspace;
        let Some(pane) = self.home_mut(id) else {
            return Ok(false);
        };
        anyhow::ensure!(pane.has_room(&left), "Send or clear the one here first.");
        let Some((seat, left)) = store.pick_up(id)? else {
            return Ok(false);
        };
        let running = left.running && live;
        pane.rejoin(left, running, workspace);
        // Only once it is on disk here does it go from there.
        self.save_workspace()?;
        seat.save(&Unsent::default())?;
        self.style_drafts();
        Ok(true)
    }
}
