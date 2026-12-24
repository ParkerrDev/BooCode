//! The computers on the phone: the list, one of them, and adding another.
use super::{
    Icon, Style,
    apple::{Group, Item},
};
use crate::{Invite, State, aside::Sheet, fleet::Place, net::Gateway};
use rune::{Align, Color, El, col, el, row};

pub fn computer_name(s: &State, slot: u16) -> &str {
    known_name(s, slot).unwrap_or("Computer")
}

/// What a computer calls itself, once it said so.
pub fn known_name(s: &State, slot: u16) -> Option<&str> {
    s.ws.machine(slot)
        .map(|m| m.name.as_str())
        .or_else(|| Some(s.fleet()?.member(slot)?.home.name.as_str()))
        .filter(|name| !name.is_empty())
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

impl Style<'_> {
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

    /// Settings: each computer with how it stands, and the way to add one.
    pub(super) fn computers(&self, s: &State) -> Group {
        let mut rows: Vec<Item> = places(s)
            .into_iter()
            .map(|(slot, place)| {
                let row = Item::new(
                    format!("computer-{slot}"),
                    computer_name(s, slot),
                    move |s, tx| s.show_sheet(Sheet::Computer(slot), tx),
                );
                self.stands(row, place).when("more", true)
            })
            .collect();
        if rows.is_empty() {
            // A session with an address and key, which is not remembered.
            let leave = Item::new("leave", "Disconnect", |s, _| s.remove_computer(0));
            rows.push(leave.icon(Icon::X).when("danger", true));
        }
        rows.push(scan());
        Group::of(rows)
    }

    /// Says whether the computer answers.
    fn stands(&self, row: Item, place: Place) -> Item {
        let (light, words) = self.state(place);
        let row = row.icon(Icon::Devices).with("detail", words);
        if self.native.is_none() {
            row.tail(self.standing(place))
        } else if place == Place::Here {
            row
        } else {
            row.color("ink", light)
        }
    }

    /// The first filter: whose threads to list.
    pub(super) fn pick_computer(&self, s: &State) -> Vec<Group> {
        let all = places(s);
        let several = all.len() > 1;
        let mut rows = Vec::new();
        if several {
            let every = Item::new("pick-computer-all", "All computers", |s, _| {
                s.aside.computer = None;
                s.aside.sheet = None;
            });
            rows.push(
                every
                    .icon(Icon::Devices)
                    .when("ticked", s.aside.computer.is_none()),
            );
        }
        for (slot, place) in all {
            let (light, words) = self.state(place);
            let key = format!("pick-computer-{slot}");
            let mut row = Item::new(key, computer_name(s, slot), move |s, _| {
                s.aside.computer = several.then_some(slot);
                s.aside.project = None;
                s.aside.sheet = None;
            })
            .when("ticked", !several || s.aside.computer == Some(slot));
            row = if self.native.is_none() {
                row.lead(el().w(9.).h(9.).radius(4.5).fill(light))
            } else if place == Place::Here {
                row
            } else {
                row.with("detail", words)
            };
            rows.push(row);
        }
        if self.native.is_some() {
            return vec![Group::of(rows), Group::of([scan()])];
        }
        rows.push(scan());
        vec![Group::of(rows)]
    }

    pub(super) fn one_computer(&self, s: &State, slot: u16) -> Vec<Group> {
        let place = places(s).into_iter().find(|(at, _)| *at == slot);
        let mut rows = Vec::new();
        if let Some((_, place)) = place {
            rows.push(self.stands(Item::still("status", "Status"), place));
        }
        if let Some(home) = s.fleet().and_then(|f| f.member(slot)).map(|m| &m.home) {
            let at = home.addresses.first().map_or("", String::as_str);
            let row = Item::still("address", "Address").icon(Icon::Link);
            rows.push(row.with("detail", at));
        }
        let full = s.ws.machine(slot).is_none_or(|m| m.control);
        let access = if full { "Full" } else { "View only" };
        rows.push(
            Item::still("access", "Access")
                .icon(Icon::Shield)
                .with("detail", access),
        );
        let remove = Item::new("leave", "Forget this computer", move |s, _| {
            s.remove_computer(slot);
        });
        vec![
            Group::of(rows.into_iter().map(|row| row.when("still", true))),
            Group::of([remove.icon(Icon::Trash).when("danger", true)]),
        ]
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

fn scan() -> Item {
    Item::new("add-computer", "Add a computer", State::open_camera)
        .icon(Icon::Scan)
        .when("link", true)
}
