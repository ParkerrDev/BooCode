//! Adding computers to the phone, looking at one of them and removing it.
use crate::{
    Invite, Page, State,
    aside::Sheet,
    fleet::{Fleet, Machine, Place, ids},
    net::{Gateway, Query, Workspace},
    vault,
};
use rune::Tx;
use std::collections::BTreeSet;

/// Opens the camera. `scanner.m` answers it before the system sees it.
pub const CAMERA: &str = "https://camera.boocode.internal/";
/// The camera was closed without a code.
pub const CLOSED: &str = "boocode://closed";

impl State {
    pub fn fleet(&self) -> Option<&Fleet> {
        self.gateway.as_ref().and_then(Gateway::fleet)
    }

    fn fleet_mut(&mut self) -> Option<&mut Fleet> {
        match &mut self.gateway {
            Some(Gateway::Fleet(fleet)) => Some(fleet),
            _ => None,
        }
    }

    /// More than one computer is on the pages.
    pub fn several(&self) -> bool {
        self.ws.machines.len() > 1
    }

    pub fn machine_of(&self, id: i64) -> Option<&Machine> {
        self.ws.machine(ids::slot(id))
    }

    /// The one place on its computer where a new thread has no project.
    pub fn scratch(&self, project: i64) -> bool {
        let machine = self.machine_of(project);
        self.ws.desk.loose == Some(project) || machine.is_some_and(|m| m.loose == Some(project))
    }

    /// Every place that stands for no project, that one too.
    pub fn loose(&self, project: i64) -> bool {
        let machine = self.machine_of(project);
        self.scratch(project)
            || self.ws.desk.chats.contains(&project)
            || machine.is_some_and(|m| m.chats.contains(&project))
    }

    /// The computer a page is about, or none for the pages about all.
    pub fn here(&self) -> Option<u16> {
        match self.page {
            Page::Connect | Page::Projects | Page::Disconnect => None,
            Page::Start => self.aside.project.map(ids::slot),
            _ => Some(ids::slot(self.thread)),
        }
    }

    pub fn face(&mut self) {
        self.ws.face(self.here());
    }

    /// Point the camera at a computer's code.
    pub fn open_camera(&mut self, tx: &mut Tx) {
        self.error.clear();
        self.aside.sheet = None;
        self.aside.scanning = tx.open_url(CAMERA).is_ok();
    }

    /// A code from the camera connects at once: pointing it there was the
    /// choice. One from anywhere else waits for a tap.
    pub fn invited(&mut self, home: crate::home::Home) {
        self.error.clear();
        self.invitation = Some(Invite::Home(home));
        if std::mem::take(&mut self.aside.scanning) {
            self.connect();
        } else if self.page != Page::Connect {
            self.aside.sheet = Some(Sheet::Invite);
        }
    }

    /// A computer was added just now. One from last time comes in quietly.
    pub fn arrived(&mut self, gateway: &Gateway) {
        self.aside.joining = None;
        if gateway.fleet().is_some_and(|f| !f.eager) {
            self.aside.sheet = Some(Sheet::Joined);
        }
    }

    /// Take a new list, with the last known rows of whoever is silent.
    pub fn take_list(&mut self, mut ws: Workspace) {
        let before: BTreeSet<u16> = self.ws.machines.iter().map(|m| m.slot).collect();
        ws.recall(&mut self.ws);
        let mut again = false;
        if let Some(fleet) = self.fleet_mut() {
            again = std::mem::take(&mut fleet.eager);
            for at in ws.machines.iter().filter(|m| m.place == Place::Here) {
                fleet.follow(at.slot, &at.addresses);
            }
        }
        let here = |slot| ws.machine(slot).is_some_and(|m| m.place == Place::Here);
        let away = ws.machines.iter().any(|m| m.place != Place::Here);
        let strangers = self.fleet().map(|f| f.strangers.clone());
        let meet: Vec<(u16, u16)> = strangers
            .into_iter()
            .flatten()
            .filter(|(a, b)| here(*a) && here(*b))
            .collect();
        self.ws = ws;
        let new = |id: i64| !before.contains(&ids::slot(id));
        if !before.is_empty() {
            self.restore_rows(new);
        }
        for (a, b) in meet {
            if self.aside.introduced.insert((a, b)) {
                self.ask(Query::Introduce(a, b));
            }
        }
        if again && away {
            self.ask(Query::Projects);
        }
    }

    /// Two computers sync now, so nobody asks them to again.
    pub fn introduced(&mut self, pair: (u16, u16)) {
        if let Some(fleet) = self.fleet_mut() {
            fleet.met(|p| p == pair);
            Self::keep(fleet.clone());
        }
    }

    fn keep(fleet: Fleet) {
        std::thread::spawn(move || {
            let _again_next_time = vault::change(|all| *all = fleet);
        });
    }

    /// Forget one computer and everything written for it here.
    pub fn remove_computer(&mut self, slot: u16) {
        self.aside.sheet = None;
        if self.fleet().is_none_or(|f| f.members.len() < 2) {
            self.page = Page::Projects;
            self.back();
            return;
        }
        let Some(member) = self.fleet_mut().and_then(|f| f.drop_member(slot)) else {
            return;
        };
        if let Some(fleet) = self.fleet() {
            Self::keep(fleet.clone());
        }
        std::thread::spawn(move || {
            // One that is off keeps this phone in its list until it is gone.
            let _told = Gateway::Home(member.home).execute(Query::Disconnect);
        });
        let own = |id: i64| ids::slot(id) == slot;
        self.saved.retain(|id, _| !own(*id));
        self.queues.retain(|id, _| !own(*id));
        self.files.drafts.retain(|id, _| !own(*id));
        self.recovery.entries.retain(|id, _| !own(*id));
        self.checkpoint();
        self.collect_files();
        self.ws.leave_out(slot);
        self.aside.project = self.aside.project.filter(|id| !own(*id));
        self.aside.computer = self.aside.computer.filter(|at| *at != slot);
        self.aside.usage = None;
        self.aside.pulls = None;
        self.face();
    }
}

#[cfg(test)]
mod tests;
