//! The switch itself. Everything that can fail is checked before the thread
//! moves, and the thread says what happened and why.
use super::HOPS;
use crate::{
    Event, Studio,
    worker::{Done, Submission, start},
};
use omarchycode::{
    AccountRequest, AccountStatus, Store, Target,
    fallback::{Entry, limit, signed_out},
    notices::Kind,
};
use rune::Tx;
use std::sync::atomic::AtomicBool;

/// Added to a message whose first account stopped partway.
const RESUME: &str = "\n\nAnother account started on this and ran out of usage partway. Check what is already done before you continue.";

/// An account to try, best first.
#[derive(Clone, Debug)]
pub struct Route {
    account: String,
    model: Option<String>,
    effort: Option<String>,
    label: String,
    /// Why it was next: "same model, index 62.0, 72% of Weekly left".
    standing: String,
    /// Its sign-in can be checked before the switch.
    checkable: bool,
}

impl Route {
    pub fn new(entry: &Entry, now: i64) -> Self {
        let c = &entry.candidate;
        Self {
            account: c.account.clone(),
            model: c.model.clone(),
            effort: c.effort.clone(),
            label: c.label.clone(),
            standing: c.standing(now),
            checkable: c.access != omarchycode::fallback::Access::Unchecked,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub target: Target,
    pub from: String,
    pub until: Option<i64>,
    /// Nobody is signed in to it. Otherwise it is out of usage.
    pub signed_out: bool,
    /// Read the account's usage again before believing it is out.
    pub confirm: bool,
    pub routes: Vec<Route>,
    pub input: Submission,
}

/// What came of moving a message after its turn ran out.
pub struct Reply {
    origin: i64,
    input: Submission,
    result: Result<Moved, String>,
}

struct Moved {
    thread: i64,
    account: String,
    input: Submission,
}

/// What a switch asks the accounts. Tests answer for them.
pub trait Probe {
    /// Whether a profile is signed in, or why that is not known.
    fn signed_in(&self, store: &Store, account: &str) -> Result<bool, String>;
    /// Whether the account is still out of usage.
    fn still_out(&self, store: &Store, account: &str) -> bool;
}

pub struct Live;

impl Probe for Live {
    fn signed_in(&self, store: &Store, account: &str) -> Result<bool, String> {
        let profiles = store.configured().map_err(|e| e.to_string())?;
        let profile = profiles
            .iter()
            .find(|p| p.name == account)
            .ok_or("Account removed")?;
        profile
            .account(AccountRequest::Status, &AtomicBool::new(false), |_| {})
            .map(|status| matches!(status, AccountStatus::Connected(_)))
            .map_err(|e| e.to_string())
    }

    fn still_out(&self, store: &Store, account: &str) -> bool {
        if store.refresh_codex_usage(account).is_err() {
            return true;
        }
        let read = store.codex_usage().unwrap_or_default();
        let Some(now) = read.iter().find(|u| u.name == account) else {
            return true;
        };
        let back = !now.windows.is_empty() && now.windows.iter().all(|w| w.used < 100.);
        if back {
            let _open = store.clear_account_limit(account);
        }
        !back
    }
}

impl Plan {
    /// Move the thread to the first account that is signed in. `Err` keeps
    /// the thread where it is and says why.
    fn moved(&self, store: &Store, probe: &impl Probe) -> Result<(i64, String), String> {
        let mut skipped = Vec::new();
        for route in self.routes.iter().take(super::TRIES) {
            let ready = if route.checkable {
                probe.signed_in(store, &route.account)
            } else {
                Ok(true)
            };
            match ready {
                Ok(true) => (),
                Ok(false) => {
                    skipped.push(format!("{} is signed out.", route.account));
                    continue;
                }
                Err(e) => {
                    skipped.push(format!("{} could not be checked: {e}.", route.account));
                    continue;
                }
            }
            let to = (
                route.account.as_str(),
                route.model.as_deref(),
                route.effort.as_deref(),
            );
            match store.fall_back(self.target, &self.from, to, &self.why(route, &skipped)) {
                Ok(id) => return Ok((id, route.account.clone())),
                Err(e) => skipped.push(format!("{}: {e}.", route.account)),
            }
        }
        Err(format!(
            "{} {} and no other account can take over. {}",
            self.from,
            self.cause(),
            skipped.join(" ")
        ))
    }

    fn cause(&self) -> &'static str {
        if self.signed_out {
            "is signed out"
        } else {
            "is out of usage"
        }
    }

    fn why(&self, route: &Route, skipped: &[String]) -> String {
        let until = self
            .until
            .map(crate::clock::moment)
            .map_or_else(String::new, |at| format!(" until {at}"));
        let model = if route.label.is_empty() {
            String::new()
        } else {
            format!(", {}", route.label)
        };
        let mut text = format!(
            "Switched to {}{model}. {} {}{until}. {} was next: {}.",
            route.account,
            self.from,
            self.cause(),
            route.account,
            route.standing
        );
        for reason in skipped.iter().take(3) {
            text.push(' ');
            text.push_str(reason);
        }
        text
    }

    /// A send whose account was already known to be out.
    pub fn apply(self, store: &Store) -> omarchycode::Result<Done> {
        self.apply_with(store, &Live)
    }

    pub(super) fn apply_with(self, store: &Store, probe: &impl Probe) -> omarchycode::Result<Done> {
        if self.confirm && !probe.still_out(store, &self.from) {
            return start(store, self.target, &self.from, self.input);
        }
        match self.moved(store, probe) {
            Ok((id, account)) => {
                let target = Target {
                    thread: Some(id),
                    ..self.target
                };
                match start(store, target, &account, self.input)? {
                    Done::Start(id, input) => Ok(Done::Switched(id, account, input)),
                    other => Ok(other),
                }
            }
            // Its own provider has the last word on whether it can run.
            Err(_) => start(store, self.target, &self.from, self.input),
        }
    }

    pub(super) fn retry_with(self, store: &Store, origin: i64, probe: &impl Probe) -> Reply {
        let input = self.input.clone();
        let result = self.moved(store, probe).and_then(|(id, account)| {
            let target = Target {
                thread: Some(id),
                ..self.target
            };
            match start(store, target, &account, self.input.clone()) {
                Ok(Done::Start(thread, input)) => Ok(Moved {
                    thread,
                    account,
                    input,
                }),
                Ok(_) => Err("The message could not be sent again.".into()),
                Err(e) => Err(e.to_string()),
            }
        });
        Reply {
            origin,
            input,
            result,
        }
    }
}

impl Studio {
    /// A turn just ended. When its account ran out, the same message goes to
    /// the next account. True when this took over from the usual recovery.
    pub fn continue_elsewhere(&mut self, id: i64, job: &crate::Job, error: &str) -> bool {
        let refused = limit(error, crate::limits::now());
        if refused.is_none() && !signed_out(error) {
            return false;
        }
        let hops = self.fallback.hops.remove(&id).unwrap_or_default();
        let Some(thread) = self.thread(id).cloned() else {
            return false;
        };
        if let Some(refused) = &refused {
            self.post_limit(&thread.provider, refused);
        } else {
            let known = &mut self.accounts.known;
            known.insert(thread.provider.clone(), Ok(AccountStatus::SignedOut));
        }
        let queued = self
            .panes()
            .any(|p| p.target.thread == Some(id) && !p.queue.is_empty());
        if hops >= HOPS || queued || job.live.turn.is_none() || self.pending.quit {
            return false;
        }
        let mut input = job.input.clone();
        input.delivery = None;
        let began = !job.live.tools.is_empty() || !job.live.reply.is_empty();
        if began && !input.prompt.ends_with(RESUME) {
            input.prompt.push_str(RESUME);
        }
        let target = Target {
            project: thread.project,
            thread: Some(id),
            parent: None,
        };
        let Some(plan) = self.plan((target, &thread.provider), &input, refused.as_ref()) else {
            return false;
        };
        let Some(worker) = &self.worker else {
            return false;
        };
        let original = job.input.clone();
        let task = worker.task(move |store| {
            let mut reply = plan.retry_with(store, id, &Live);
            reply.input = original;
            Event::Fallback(Box::new(reply))
        });
        if task.is_err() {
            return false;
        }
        self.fallback.hops.insert(id, hops);
        let cause = if refused.is_some() {
            "is out of usage"
        } else {
            "is signed out"
        };
        self.note = Some(format!(
            "{} {cause}. Looking for another account…",
            thread.provider
        ));
        true
    }

    fn post_limit(&mut self, account: &str, refused: &omarchycode::fallback::Limit) {
        let key = format!("refused:{account}:{}", refused.until.unwrap_or(refused.at));
        let title = format!("{account} is out of usage");
        let body = refused
            .until
            .map(crate::clock::moment)
            .map_or_else(String::new, |at| format!("Back at {at}."));
        self.keep(move |store| {
            store
                .notify_once(
                    &key,
                    Kind::Limit,
                    (&title, &body),
                    &omarchycode::notices::Place::Usage,
                )
                .map(|_| ())
        });
    }

    pub fn fallback_reply(&mut self, reply: Reply, tx: &mut Tx) {
        let origin = reply.origin;
        let hops = self.fallback.hops.remove(&origin).unwrap_or_default();
        let slot = self
            .panes()
            .find(|p| p.target.thread == Some(origin))
            .map(|p| p.number);
        let (thread, account, input) = match reply.result {
            Ok(moved) => (moved.thread, moved.account, moved.input),
            Err(reason) => return self.stay(origin, slot, reply.input, reason),
        };
        let job = match &self.worker {
            Some(worker) if !self.pending.quit && self.jobs.len() < 16 => {
                worker.run(thread, input).map_err(|e| e.to_string())
            }
            _ => Err("Too many agents are running.".into()),
        };
        let mut unsent = None;
        match job {
            Ok(job) => {
                self.jobs.insert(thread, job);
                self.fallback.hops.insert(thread, hops.saturating_add(1));
                tx.wake_after(crate::unsend::GRACE);
                self.note = Some(format!("Continuing with {account}."));
            }
            Err(e) => {
                unsent = Some(reply.input);
                self.note = Some(format!("Moved to {account}, but not sent. {e}"));
            }
        }
        let started = unsent.is_none();
        self.pane_follows(slot, (thread, &account), unsent, tx);
        if started {
            self.save_hold(thread);
        }
        let title = self.thread(origin).map_or_else(
            || format!("Thread {thread}"),
            |t| self.display_title(t).to_owned(),
        );
        let body = format!("Continued with {account}.");
        self.post_thread(Kind::Switch, thread, title, body);
        self.refresh();
    }

    /// Nothing could take over: the draft goes back and the thread says why.
    fn stay(&mut self, origin: i64, slot: Option<u8>, input: Submission, reason: String) {
        let workspace = self.data.workspace;
        if let Some(pane) = slot.and_then(|n| self.pane_mut(n))
            && !pane.composing()
        {
            pane.recover_input(input, workspace);
        }
        let told = reason.clone();
        self.keep(move |store| store.note_fallback(origin, &told));
        self.note = Some(reason);
        self.refresh();
    }

    /// The pane goes along, unless the user has started something else there.
    fn pane_follows(
        &mut self,
        slot: Option<u8>,
        (thread, account): (i64, &str),
        unsent: Option<Submission>,
        tx: &mut Tx,
    ) {
        let workspace = self.data.workspace;
        let Some(pane) = slot
            .and_then(|n| self.pane_mut(n))
            .filter(|p| p.queue.is_empty() && !p.composing())
        else {
            return;
        };
        pane.target.thread = Some(thread);
        pane.target.parent = None;
        account.clone_into(&mut pane.provider);
        if let Some(input) = unsent {
            pane.recover_input(input, workspace);
        }
        if self.active.target.thread == Some(thread) {
            self.follow(thread, tx);
        }
        self.persist();
    }
}
