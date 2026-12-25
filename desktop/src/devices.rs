mod access;
pub mod computers;
mod environments;
mod links;
mod scan;
mod status;
use crate::{
    Action, Event, Studio,
    controls::{Icon, LABEL, TITLE, button, named, primary},
    theme::Colors,
};
use omarchycode::Store;
use omarchycode_remote::{Client, Report, SyncProfile, clients, revoke};
use rune::{El, TextEdit, Tx, col, el, row, text};
pub use status::{asleep, here};
use std::sync::Arc;

#[derive(Default)]
pub struct PanelState {
    /// Serves paired phones while this window is open.
    phones: Option<omarchycode_remote::Phones>,
    door: omarchycode_remote::Door,
    profile: Option<Arc<SyncProfile>>,
    grants: Option<Vec<Client>>,
    links: Option<links::Menu>,
    pub confirm: Option<i64>,
    pub scan: scan::Scan,
    pending: Option<&'static str>,
    pub computers: computers::Computers,
    /// The paired device being renamed, and its new name.
    renaming: Option<i64>,
    name: TextEdit,
    address: TextEdit,
    fallback: TextEdit,
    status: Option<Result<String, String>>,
}

#[derive(Clone, Copy)]
pub enum Input {
    /// Show a code that pairs a phone.
    Phone,
    Door(bool),
    /// Let phones through the firewall.
    Wall,
    Pair(Option<&'static str>),
    Links(links::Control),
    CopyCode,
    Address,
    Rename(Option<i64>),
    SaveName(i64),
    Allow(i64, &'static str),
    /// Whether a computer may use the threads here, or only syncs.
    Uses(i64, bool),
    List,
    Confirm(Option<i64>),
    Revoke(i64),
}

pub enum Response {
    Code(omarchycode_remote::Code),
    /// What became of the code with this text.
    Standing(String, omarchycode_remote::Standing),
    Links(links::Menu),
    Offers(Vec<omarchycode_remote::Channel>),
    List(Vec<Client>, omarchycode_remote::Door),
    Computer(String, computers::Contact),
    Error(String),
}

fn summary(report: &Report) -> String {
    let mut line = format!(
        "Synced settings. Received {} prompts and sent {}.",
        report.imported, report.exported
    );
    if report.link_lists > 0 {
        line.push_str(" GitHub links synced.");
    }
    if report.missing_links > 0 {
        line.push_str(" A GitHub share is no longer available. Check the paired device.");
    }
    if report.provider_skipped {
        line.push_str(" An unavailable provider stayed local.");
    }
    if report.legacy {
        line.push_str(" Update the other computer to sync models and display settings.");
    }
    if report.incomplete {
        line.push_str(" Sync again for the remaining prompts.");
    }
    line
}

fn listed(store: &Store) -> anyhow::Result<Response> {
    Ok(Response::List(
        clients(store)?,
        omarchycode_remote::door(store)?,
    ))
}

impl Studio {
    fn device_task(
        &mut self,
        label: &'static str,
        task: impl FnOnce(&Store) -> anyhow::Result<Response> + Send + 'static,
    ) {
        if self.devices.pending.is_some() {
            return;
        }
        let Some(worker) = &self.worker else { return };
        let result = worker.task(move |store| {
            let response = match task(store) {
                Ok(reply) => reply,
                Err(error) => Response::Error(error.to_string()),
            };
            Event::Devices(Box::new(response))
        });
        self.devices.confirm = None;
        self.devices.status = None;
        match result {
            Ok(()) => self.devices.pending = Some(label),
            Err(e) => self.devices.status = Some(Err(e.to_string())),
        }
    }

    pub fn read_devices(&mut self) {
        self.devices.links = None;
        self.device_task("Checking access…", listed);
    }

    pub fn device_input(&mut self, input: Input, tx: &mut Tx) {
        if self.devices.pending.is_some() {
            return;
        }
        match input {
            Input::Phone => {
                self.connect_phone();
                self.pair_phone();
            }
            Input::Door(on) => self.phone_door(on),
            Input::Wall => self.device_task("Opening the port…", |store| {
                omarchycode_remote::open_wall(store)?;
                listed(store)
            }),
            Input::Pair(kind) => {
                self.devices.scan.code = None;
                if let Some(kind) = kind {
                    self.pair_computer(kind);
                }
            }
            Input::Links(control) => self.link_input(control),
            Input::CopyCode => {
                if let Some((_, code)) = &self.devices.scan.code {
                    tx.copy(code.text.clone());
                    self.devices.status = Some(Ok("Pairing code copied.".into()));
                }
            }
            Input::Address => self.save_address(tx),
            Input::Rename(id) => self.rename_device(id, tx),
            Input::SaveName(id) => {
                let name = self.devices.name.text.clone();
                self.devices.renaming = None;
                self.device_task("Renaming…", move |store| {
                    omarchycode_remote::rename(store, id, &name)?;
                    listed(store)
                });
            }
            Input::Allow(id, scope) => self.device_task("Changing access…", move |store| {
                omarchycode_remote::set_scope(store, id, scope)?;
                listed(store)
            }),
            Input::Uses(id, on) => self.device_task("Changing access…", move |store| {
                omarchycode_remote::set_uses(store, id, on)?;
                listed(store)
            }),
            Input::List => self.read_devices(),
            Input::Confirm(id) => self.devices.confirm = id,
            Input::Revoke(id) => {
                if id > 0 && self.devices.confirm == Some(id) {
                    self.device_task("Removing access…", move |store| {
                        revoke(store, id)?;
                        listed(store)
                    });
                }
            }
        }
    }

    /// Let paired phones in for as long as this window is open.
    pub fn serve_phones(&mut self) {
        let Some(store) = &self.store else { return };
        self.devices.door = omarchycode_remote::door(store).unwrap_or_default();
        match omarchycode_remote::Phones::start(store) {
            Ok(phones) => self.devices.phones = Some(phones),
            Err(error) => self.note = Some(error.to_string()),
        }
    }

    fn nudge(&self) -> Option<Arc<omarchycode_remote::Nudge>> {
        let phones = self.devices.phones.as_ref();
        phones.map(omarchycode_remote::Phones::handle)
    }

    fn pair_phone(&mut self) {
        let nudge = self.nudge();
        self.device_task("Making a code…", move |store| {
            let code = omarchycode_remote::invite_phone(store, "control", nudge.as_deref())?;
            Ok(Response::Code(code))
        });
    }

    /// The other computer comes in where phones do, unless this one was given
    /// an address of its own.
    fn pair_computer(&mut self, kind: &'static str) {
        let address = self.options.now.address.clone();
        let fallback = self.options.now.fallback.clone();
        let nudge = self.nudge();
        self.device_task("Making a code…", move |store| {
            let code = if address.is_some() || fallback.is_some() {
                omarchycode_remote::invitation(store, kind, address, fallback)?
            } else {
                omarchycode_remote::invite_phone(store, kind, nudge.as_deref())?
            };
            Ok(Response::Code(code))
        });
    }

    fn phone_door(&mut self, on: bool) {
        self.devices.scan.code = None;
        let nudge = self.nudge();
        self.device_task("Changing phone access…", move |store| {
            omarchycode_remote::set_door(store, on)?;
            if let Some(nudge) = nudge {
                nudge.notify_one();
            }
            listed(store)
        });
    }

    pub fn device_result(&mut self, result: Response) {
        let result = match result {
            Response::Computer(id, contact) => return self.contacted(id, contact),
            Response::Standing(code, now) => return self.code_stands(&code, now),
            other => other,
        };
        self.devices.pending = None;
        match result {
            Response::Code(code) => {
                if self.code_has_place(code.scope == "sync") {
                    // It also turned phone access on.
                    self.devices.door.on = true;
                    self.devices.scan.take(code);
                }
            }
            Response::Links(menu) => self.devices.links = Some(menu),
            Response::Offers(offers) => {
                if let Some(menu) = &mut self.devices.links {
                    menu.set_offers(offers);
                }
            }
            Response::List(grants, door) => {
                self.devices.grants = Some(grants);
                self.devices.door = door;
            }
            Response::Computer(..) | Response::Standing(..) => (),
            Response::Error(message) => {
                self.devices.scan.failed();
                self.devices.status = Some(Err(message));
            }
        }
    }
}

impl PanelState {
    #[cfg(test)]
    pub fn address_text(&mut self, value: &str) {
        self.address = TextEdit::new(value.to_owned());
    }

    #[cfg(test)]
    pub fn ready(&self) -> bool {
        self.pending.is_none()
    }

    pub fn sample(&mut self) {
        self.pending = None;
        self.status = None;
        self.computers.sample();
        self.door = omarchycode_remote::Door {
            on: true,
            port: 47_128,
            open: true,
            walled: true,
        };
        let client = |id, scope: &str, name: Option<&str>, created, seen| Client {
            id,
            scope: scope.into(),
            granted: scope.into(),
            uses: scope == "sync",
            computer: None,
            name: name.map(Into::into),
            created,
            seen,
        };
        let made_up = format!(
            "boocode://pair#3~control~{}~{}~47128~{}~computer~computer.local",
            "0".repeat(32),
            "0123456789abcdef".repeat(4),
            "sample".repeat(80)
        );
        if let Ok(code) = omarchycode_remote::Code::draw(&made_up) {
            self.scan.take(code);
        }
        self.grants = Some(vec![
            client(
                5,
                "control",
                Some("Phone"),
                1_797_055_440,
                Some(1_797_060_000),
            ),
            client(4, "view", None, 1_797_055_000, None),
            client(
                3,
                "sync",
                Some("Laptop"),
                1_796_777_700,
                Some(1_797_059_000),
            ),
        ]);
    }

    fn sharing(&self) -> bool {
        self.door.on
    }

    fn feedback(&self, list: El, c: Colors) -> El {
        let (message, tone) = match (self.pending, &self.status) {
            (Some(label), _) => (label, c.signal),
            (None, Some(Ok(ok))) => (ok.as_str(), c.signal),
            (None, Some(Err(err))) => (err.as_str(), c.error),
            _ => return list,
        };
        list.child(
            text(message)
                .key("device-feedback")
                .font(LABEL)
                .color(tone)
                .wrap(),
        )
    }

    fn grant_controls(&self, c: Colors, id: i64) -> El {
        if self.confirm == Some(id) {
            row()
                .gap(6.)
                .center_y()
                .child(
                    button(
                        format!("disconnect-{id}"),
                        "Revoke access",
                        c,
                        Action::Device(Input::Revoke(id)),
                    )
                    .child(text("Revoke access").font(TITLE).color(c.error)),
                )
                .child(named(
                    format!("keep-{id}"),
                    "Cancel",
                    Icon::X,
                    c,
                    Action::Device(Input::Confirm(None)),
                ))
        } else {
            row().child(
                button(
                    format!("revoke-{id}"),
                    "Revoke",
                    c,
                    Action::Device(Input::Confirm(Some(id))),
                )
                .child(text("Revoke").font(LABEL).color(c.text)),
            )
        }
    }
}

/// The white edge is wider than this, so no square touches the corner.
const ROUND: f32 = 8.;

fn qr_image(code: &omarchycode_remote::Code) -> El {
    let step = if code.side > 110 { 2. } else { 3. };
    let mut qr = col()
        .key("qr-code")
        .padding(step * 4.)
        .radius(ROUND)
        .fill(rune::Color::WHITE);
    for line in code.pixels.chunks(code.side.max(1)).take(178) {
        let mut strip = row().h(step);
        for run in line.chunk_by(|a, b| a == b) {
            let color = if run.first() == Some(&true) {
                rune::Color::BLACK
            } else {
                rune::Color::WHITE
            };
            strip = strip.child(
                el().w(f32::from(u16::try_from(run.len()).unwrap_or_default()) * step)
                    .h(step)
                    .fill(color),
            );
        }
        qr = qr.child(strip);
    }
    qr
}
