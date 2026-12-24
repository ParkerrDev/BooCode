//! Keeps in step with T3 Code while both are in use: once either side
//! changed, what is new there is brought over in the background, and with a
//! link what is new here goes there as soon as its thread is quiet.
use crate::{
    Action, Event, Studio,
    controls::spinning,
    settings::rows::{Line, entry, outline},
};
use omarchycode::Source;
use omarchycode_remote::{Round, T3Link, both_ways, last_round, link_t3, t3_link, unlink_t3};
use rune::{El, TextEdit, Tx, row};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

/// The least time between two looks, as one reads a big database.
const PAUSE: Duration = Duration::from_secs(20);
/// How long a closing window waits for what is still to go to T3 Code.
const PARTING: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct State {
    asked: Option<Instant>,
    busy: bool,
    /// When its files had last changed at the last look.
    seen: Option<SystemTime>,
    /// When the next thread is quiet enough to go. A computer that slept
    /// meanwhile is past it.
    due: Option<SystemTime>,
    link: T3Link,
    /// What was pasted to link with.
    code: TextEdit,
    press: Press,
    /// Why something did not go to T3 Code.
    problem: Option<String>,
}

/// What a button of the link is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Press {
    #[default]
    None,
    /// The link is being made or given up.
    Linking,
    /// The next poll sends all that waits.
    Asked,
    Sending,
}

#[derive(Clone, Copy)]
pub enum Input {
    Link,
    Unlink,
    Now,
}

/// New rows wait in the journal beside the database for a while.
fn changed(database: &Path) -> Option<SystemTime> {
    let mut journal = database.as_os_str().to_owned();
    journal.push("-wal");
    let at = |path: &Path| path.metadata().ok()?.modified().ok();
    at(database).max(at(&PathBuf::from(journal)))
}

impl State {
    fn until_due(&self) -> Option<Duration> {
        let left = |at: SystemTime| at.duration_since(SystemTime::now()).unwrap_or_default();
        self.due.map(left)
    }

    /// Something goes to T3 Code now, whether or not anything changed.
    fn ready(&self) -> bool {
        self.press == Press::Asked || self.until_due().is_some_and(|left| left.is_zero())
    }

    /// How long until the next look. One wake serves the pause and the thread
    /// that is quiet next, whichever comes first.
    fn rest(&self) -> Duration {
        if self.ready() {
            return Duration::ZERO;
        }
        let pause = self
            .asked
            .map_or(Duration::ZERO, |at| PAUSE.saturating_sub(at.elapsed()));
        self.until_due().map_or(pause, |left| pause.min(left))
    }
}

impl Studio {
    pub fn poll_in_step(&mut self, tx: &mut Tx) -> bool {
        let idle = !self.data.follow.active || self.welcome.busy() || self.instep.busy;
        if idle || !self.library_ui.interactive {
            return false;
        }
        let rest = self.instep.rest();
        if !rest.is_zero() {
            tx.wake_after(rest);
            return false;
        }
        let ready = self.instep.ready();
        if ready {
            self.instep.due = None;
        }
        self.instep.asked = Some(Instant::now());
        tx.wake_after(PAUSE.min(self.instep.until_due().unwrap_or(PAUSE)));
        let home = self.welcome.home();
        let mut now = changed(&Source::T3.location(&home));
        if let Some(store) = self
            .store
            .as_ref()
            .filter(|_| self.instep.link == T3Link::Linked)
        {
            now = now.max(changed(&store.directory().join("state.db")));
        }
        if !ready && (now.is_none() || now == self.instep.seen) {
            return false;
        }
        let Some(worker) = &self.worker else {
            return false;
        };
        let at_once = self.instep.press == Press::Asked;
        let started = worker.task(move |store| {
            let result = both_ways(store, &home, at_once);
            Event::Then(
                true,
                Box::new(move |s: &mut Studio, tx| {
                    s.instep.busy = false;
                    if at_once {
                        s.instep.press = Press::None;
                    }
                    match result {
                        Ok(new) => s.round_done(new, now, at_once, tx),
                        Err(error) => {
                            // One that could not be read is asked again next time.
                            s.instep.seen = None;
                            if at_once {
                                s.instep.problem = Some(error.to_string());
                            }
                        }
                    }
                }),
            )
        });
        self.instep.busy = started.is_ok();
        if at_once && self.instep.busy {
            self.instep.press = Press::Sending;
        }
        false
    }

    fn round_done(&mut self, new: Round, at: Option<SystemTime>, at_once: bool, tx: &mut Tx) {
        let ui = &mut self.instep;
        ui.seen = at.filter(|_| !new.more);
        ui.due = new
            .later
            .and_then(|left| SystemTime::now().checked_add(left));
        if let Some(left) = new.later {
            tx.wake_after(left);
        }
        ui.link = new.link;
        ui.problem = new.problem;
        if new.brought > 0 {
            self.refresh();
        }
        // There were many, or an earlier look was still at it.
        if at_once && new.more && self.instep.problem.is_none() {
            self.instep.press = Press::Asked;
            tx.wake_after(Duration::from_secs(1));
        }
    }

    /// The window is closing. What did not go yet goes now, if it can at once.
    pub fn part_in_step(&self) {
        let linked = self.data.follow.active && self.instep.link == T3Link::Linked;
        if let Some(store) = self.store.as_ref().filter(|_| linked) {
            let _sent = last_round(store, self.welcome.home(), PARTING);
        }
    }

    /// Follow T3 Code from now on, or stop.
    pub fn keep_in_step(&mut self, on: bool) {
        self.data.follow.active = on;
        self.instep = State {
            link: self.instep.link,
            ..State::default()
        };
        let without = self.data.follow.without.clone();
        let Some(worker) = &self.worker else { return };
        let sent = worker.task(move |store| {
            let error = store.follow(on, &without).err().map(|e| e.to_string());
            Event::Then(
                true,
                Box::new(move |s: &mut Studio, _| {
                    if error.is_some() {
                        s.note = error;
                    }
                    s.refresh();
                }),
            )
        });
        if let Err(error) = sent {
            self.note = Some(error.to_string());
        }
    }

    /// The page that shows the link opened.
    pub fn read_t3_link(&mut self) {
        let Some(worker) = &self.worker else { return };
        let _asked = worker.task(|store| {
            let link = t3_link(store);
            Event::Then(
                true,
                Box::new(move |s: &mut Studio, _| s.instep.link = link),
            )
        });
    }

    pub fn t3_link_input(&mut self, input: Input) {
        if self.instep.press != Press::None {
            return;
        }
        if matches!(input, Input::Now) {
            // The next poll does it, and this press leads right to one.
            self.instep.press = Press::Asked;
            return;
        }
        let code = self.instep.code.text.trim().to_owned();
        if matches!(input, Input::Link) && code.is_empty() {
            return;
        }
        let Some(worker) = &self.worker else { return };
        let home = self.welcome.home();
        let started = worker.task(move |store| {
            let done = match input {
                Input::Link => link_t3(store, &home, &code),
                Input::Unlink => unlink_t3(store, &home),
                Input::Now => Ok(()),
            };
            let (link, problem) = (t3_link(store), done.err().map(|e| e.to_string()));
            Event::Then(
                true,
                Box::new(move |s: &mut Studio, tx| {
                    s.instep.press = Press::None;
                    s.instep.link = link;
                    if problem.is_none() {
                        s.instep.code.clear();
                        // What was said here before goes at once.
                        s.instep.asked = None;
                        s.instep.seen = None;
                        tx.wake_after(Duration::ZERO);
                    }
                    s.instep.problem = problem;
                }),
            )
        });
        if started.is_ok() {
            self.instep.press = Press::Linking;
        }
        self.instep.problem = started.err().map(|e| e.to_string());
    }

    /// The rows as they are with a link and without one, for renders.
    pub fn sample_t3(&mut self, linked: bool) {
        self.data.follow.active = true;
        self.instep = State::default();
        if linked {
            self.instep.link = T3Link::Linked;
            self.instep.problem =
                Some("T3 Code is closed. Open it to send new turns there.".into());
        }
    }

    /// The rows under the switch that follows T3 Code.
    pub fn t3_link_rows(&self) -> Vec<El> {
        if !self.data.follow.active {
            return Vec::new();
        }
        let c = self.data.colors;
        let ui = &self.instep;
        let about = match ui.link {
            T3Link::None => {
                "In T3 Code open Settings, Sharing & access, Create link. Paste it here."
            }
            T3Link::Linked => "Linked. Threads go there after 3 quiet minutes.",
            T3Link::Ended => "The link to T3 Code ended. Make a new one there and paste it here.",
        };
        let control = if ui.press != Press::None {
            row().w(84.).h(30.).center().child(spinning(15., c.muted))
        } else if ui.link == T3Link::Linked {
            let press = |key, label, input| outline(key, label, c, Action::InStep(input));
            row()
                .gap(8.)
                .center_y()
                .child(press("t3-now", "Sync now", Input::Now))
                .child(press("t3-unlink", "Unlink", Input::Unlink))
        } else {
            let link = Action::InStep(Input::Link);
            row()
                .w(300.)
                .gap(8.)
                .center_y()
                .child(entry(
                    ("t3-code", "Link or code"),
                    &ui.code,
                    c,
                    |s: &mut Self| &mut s.instep.code,
                    link.clone(),
                ))
                .child(outline("t3-link", "Link", c, link))
        };
        let mut rows =
            vec![Line::new("t3-link-line", "Send new turns to T3 Code", about).show(c, control)];
        if let Some(problem) = &ui.problem {
            rows.push(Line::new("t3-problem", "Needs a look", problem).show(c, row()));
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::open;
    use anyhow::Result;

    #[test]
    fn the_link_is_one_row_under_the_switch() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = open(&dir, (1420., 900.))?;
        rt.state.welcome.place = Some(dir.path().join("home"));
        rt.update(|s, tx| {
            s.set_section(crate::settings::Page::About);
            s.show(crate::Panel::Settings, tx);
        });
        rt.frame(0.);
        assert!(rt.find("t3-link").is_none(), "nothing is followed");
        rt.state.data.follow.active = true;
        rt.update(|_, _| ());
        rt.frame(0.);
        assert!(rt.find("t3-link").is_some() && rt.find("t3-code").is_some());
        // Nothing was pasted, so nothing is asked.
        rt.state.t3_link_input(Input::Link);
        assert_eq!(rt.state.instep.press, Press::None);
        rt.state.instep.link = T3Link::Linked;
        rt.state.instep.problem = Some("T3 Code is closed.".into());
        rt.update(|_, _| ());
        rt.frame(0.);
        assert!(rt.find("t3-unlink").is_some() && rt.find("t3-link").is_none());
        assert_eq!(rt.state.t3_link_rows().len(), 2);
        // Asked for, it shows that it is at it.
        rt.state.t3_link_input(Input::Now);
        rt.update(|_, _| ());
        rt.frame(0.);
        assert!(rt.find("t3-now").is_none() && rt.find("t3-unlink").is_none());
        rt.state.keep_in_step(true);
        assert_eq!(rt.state.instep.link, T3Link::Linked);
        Ok(())
    }

    #[test]
    fn a_look_comes_when_the_next_thread_is_quiet() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = open(&dir, (1420., 900.))?;
        rt.state.welcome.place = Some(dir.path().join("home"));
        rt.state.data.follow.active = true;
        rt.state.worker = rt
            .state
            .store
            .clone()
            .map(|store| crate::worker::Worker::new(store, std::sync::Arc::new(|| ())));
        rt.state.library_ui.interactive = true;
        rt.state.instep.asked = Some(Instant::now());
        assert!(rt.state.instep.rest() > Duration::from_secs(18));
        let soon = SystemTime::now().checked_add(Duration::from_secs(5));
        rt.state.instep.due = soon;
        let rest = rt.state.instep.rest();
        assert!(rest > Duration::from_secs(3) && rest <= Duration::from_secs(5));
        let poll = |s: &mut Studio, tx: &mut Tx| {
            s.poll_in_step(tx);
        };
        rt.update(poll);
        assert!(!rt.state.instep.busy && rt.state.instep.due == soon);

        // Nothing changed on disk, but its time has come.
        rt.state.instep.due = Some(SystemTime::now());
        rt.update(poll);
        assert!(rt.state.instep.busy && rt.state.instep.due.is_none());
        crate::tests::pump_until(&mut rt, |s| !s.instep.busy)?;
        assert!(!rt.state.instep.rest().is_zero(), "once");

        // Nor does it wait when the person asks.
        rt.state.t3_link_input(Input::Now);
        rt.update(poll);
        assert!(rt.state.instep.busy && rt.state.instep.press == Press::Sending);
        crate::tests::pump_until(&mut rt, |s| !s.instep.busy)?;
        assert_eq!(rt.state.instep.press, Press::None);

        let round = Round {
            later: Some(Duration::from_secs(9)),
            ..Round::default()
        };
        rt.update(move |s, tx| s.round_done(round, None, false, tx));
        assert!(rt.state.instep.rest() <= Duration::from_secs(9));
        Ok(())
    }
}
