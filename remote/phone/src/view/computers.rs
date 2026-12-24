//! The computers on the phone: the list, one of them, and adding another.
use super::{Icon, Style, sheets::Line};
use crate::{Invite, State, aside::Sheet, fleet::Place, net::Gateway};
use rune::{Align, Color, El, col, el, row};

const SCAN: (&str, Icon, &str) = ("add-computer", Icon::Scan, "Add a computer");

pub fn computer_name(s: &State, slot: u16) -> &str {
    s.ws.machine(slot)
        .map(|m| m.name.as_str())
        .or_else(|| Some(s.fleet()?.member(slot)?.home.name.as_str()))
        .unwrap_or("Computer")
}

/// What the filter over the threads says.
pub fn shown_name(s: &State) -> String {
    match (s.aside.computer, s.ws.machines.as_slice()) {
        (Some(slot), _) => computer_name(s, slot).to_owned(),
        (None, [one]) => one.name.clone(),
        (None, []) => "Computer".into(),
        (None, all) => format!("{} computers", all.len()),
    }
}

/// Every place, also before a computer ever answered.
fn places(s: &State) -> Vec<(u16, Place)> {
    if s.ws.machines.is_empty() {
        let all = s.fleet().into_iter().flat_map(|f| &f.members);
        return all.map(|m| (m.slot, Place::Away)).collect();
    }
    let place = |place| {
        if s.aside.offline && place == Place::Here {
            Place::Away
        } else {
            place
        }
    };
    let all = s.ws.machines.iter();
    all.map(|m| (m.slot, place(m.place))).collect()
}

impl Style {
    fn state(&self, place: Place) -> (Color, &'static str) {
        match place {
            Place::Here => (self.good, "Connected"),
            Place::Away => (self.warn, "Not answering"),
            Place::Gone => (self.danger, "Scan again"),
        }
    }

    /// Green while every computer that is shown answers.
    pub fn light(&self, s: &State) -> Color {
        let all = places(s);
        let shown = |slot| s.aside.computer.is_none_or(|c| c == slot);
        let well = all
            .iter()
            .all(|(slot, place)| *place == Place::Here || !shown(*slot));
        if well && !s.aside.offline {
            self.good
        } else {
            self.warn
        }
    }

    fn standing(&self, place: Place) -> El {
        let (light, words) = self.state(place);
        row()
            .gap(7.)
            .center_y()
            .child(el().w(8.).h(8.).radius(4.).fill(light))
            .child(self.value(words))
    }

    fn scan_line(&self) -> El {
        self.act(SCAN, self.blue, State::open_camera)
    }

    /// Settings: each computer with how it stands, and the way to add one.
    pub(super) fn computers(&self, s: &State) -> El {
        let mut rows: Vec<El> = places(s)
            .into_iter()
            .map(|(slot, place)| {
                let line = Line {
                    key: format!("computer-{slot}"),
                    icon: Icon::Devices.draw(20., self.text),
                    name: computer_name(s, slot),
                    color: self.text,
                    end: Some(self.standing(place)),
                };
                self.line(line, move |s, tx| s.show_sheet(Sheet::Computer(slot), tx))
            })
            .collect();
        if rows.is_empty() {
            // A session with an address and key, which is not remembered.
            rows.push(
                self.act(("leave", Icon::X, "Disconnect"), self.danger, |s, _| {
                    s.remove_computer(0);
                }),
            );
        }
        rows.push(self.scan_line());
        self.group(rows)
    }

    /// The sheet of the first filter: whose threads to list.
    pub(super) fn pick_computer(&self, s: &State) -> El {
        let all = places(s);
        let mut rows = Vec::new();
        if all.len() > 1 {
            let line = Line {
                key: "pick-computer-all".into(),
                icon: Icon::Devices.draw(19., self.text),
                name: "All computers",
                color: self.text,
                end: self.ticked(s.aside.computer.is_none()),
            };
            rows.push(self.line(line, |s, _| {
                s.aside.computer = None;
                s.aside.sheet = None;
            }));
        }
        let several = all.len() > 1;
        for (slot, place) in all {
            let (light, _) = self.state(place);
            let line = Line {
                key: format!("pick-computer-{slot}"),
                icon: el().w(9.).h(9.).radius(4.5).fill(light),
                name: computer_name(s, slot),
                color: self.text,
                end: self.ticked(!several || s.aside.computer == Some(slot)),
            };
            rows.push(self.line(line, move |s, _| {
                s.aside.computer = several.then_some(slot);
                s.aside.project = None;
                s.aside.sheet = None;
            }));
        }
        rows.push(self.scan_line());
        self.group(rows)
    }

    pub(super) fn one_computer(&self, s: &State, slot: u16) -> El {
        let place = places(s).into_iter().find(|(at, _)| *at == slot);
        let mut rows = Vec::new();
        if let Some((_, place)) = place {
            rows.push(self.setting(Icon::Devices, "Status", self.standing(place)));
        }
        if let Some(home) = s.fleet().and_then(|f| f.member(slot)).map(|m| &m.home) {
            let at = home.addresses.first().map_or("", String::as_str);
            rows.push(self.setting(Icon::Link, "Address", self.value(at)));
        }
        let full = s.ws.machine(slot).is_none_or(|m| m.control);
        let access = if full { "Full" } else { "View only" };
        rows.push(self.setting(Icon::Shield, "Access", self.value(access)));
        let remove = self.act(
            ("leave", Icon::Trash, "Forget this computer"),
            self.danger,
            move |s, _| s.remove_computer(slot),
        );
        col()
            .w_full()
            .gap(12.)
            .child(self.group(rows))
            .child(self.group([remove]))
    }

    /// A code that came from outside the app.
    pub(super) fn invite(&self, s: &State) -> El {
        let name = match &s.invitation {
            Some(Invite::Home(home)) => home.name.as_str(),
            _ => "",
        };
        col()
            .w_full()
            .gap(14.)
            .child(
                self.note(format!("This phone will open threads on {name}."))
                    .align(Align::Center),
            )
            .child(self.wide("pair", "Connect", true, |s, _| s.connect()))
            .child(self.wide("cancel-pair", "Cancel", false, |s, _| {
                s.invitation = None;
                s.aside.sheet = None;
            }))
    }

    /// A computer is being added, or stands in the list now.
    pub(super) fn joined(&self, s: &State) -> (&'static str, El) {
        let whole = col().w_full().gap(14.);
        if let Some(name) = &s.aside.joining {
            let line = col()
                .w_full()
                .h(108.)
                .center()
                .gap(14.)
                .child(self.pulse(10., self.blue))
                .child(self.small(name));
            return ("Connecting", whole.child(line));
        }
        let members = s.gateway.as_ref().and_then(Gateway::fleet);
        let rows = members.into_iter().flat_map(|f| &f.members).map(|m| {
            let tick = Icon::Check.draw(18., self.good);
            self.setting(Icon::Devices, &m.home.name, tick)
        });
        let whole = whole
            .child(self.group(rows))
            .child(self.wide("done", "Done", true, |s, _| s.aside.sheet = None))
            .child(self.wide(
                "scan-another",
                "Scan another computer",
                false,
                State::open_camera,
            ));
        ("Connected", whole)
    }
}
