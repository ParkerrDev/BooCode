//! The code a phone scans. It is there whenever the devices list or the
//! access settings are open, and a new one follows as soon as one is used.
use super::{Input, Response};
use crate::{
    Action, Event, Panel, Studio,
    controls::{BODY, Icon, LABEL, TITLE, primary},
    settings::rows::outline,
};
use omarchycode_remote::{Code, Standing, standing};
use rune::{El, Tx, col, row, text};
use std::time::{Duration, Instant};

/// A code works for five minutes. A new one comes a little earlier.
const LIFE: Duration = Duration::from_secs(290);
const LOOK: Duration = Duration::from_secs(2);
/// The code with its white edge, about. It keeps the popup from jumping.
const SIDE: f32 = 300.;

#[derive(Default)]
pub struct Scan {
    pub code: Option<(Instant, Code)>,
    looked: Option<Instant>,
    /// Somebody pressed the button, so phone access may be turned on.
    asked: bool,
    /// A phone paired since this was opened.
    connected: bool,
    /// Another window shows a newer code, or making one failed.
    pub rested: bool,
}

impl Scan {
    pub fn take(&mut self, code: Code) {
        self.code = Some((Instant::now(), code));
        self.looked = None;
        self.asked = false;
    }

    pub fn failed(&mut self) {
        self.asked = false;
        self.rested = true;
    }
}

impl super::PanelState {
    /// The code shows by itself until the person turns phone access off.
    fn offers_code(&self) -> bool {
        self.door.on || (self.door.port == 0 && self.phones.is_some())
    }
}

impl Studio {
    /// Whether a phone's code, or one for a computer, has a place on screen.
    pub(super) fn code_has_place(&self, sync: bool) -> bool {
        let settings =
            self.panel == Some(Panel::Settings) && self.section == crate::settings::Page::Access;
        let welcome = self.panel == Some(Panel::Welcome) && self.welcome.shows_code();
        settings
            || (!sync && welcome)
            || (!sync && self.panel.is_none() && self.devices.computers.menu)
    }

    pub(super) fn fresh_code(&mut self) {
        let old = std::mem::take(&mut self.devices.scan);
        self.devices.scan.code = old.code;
    }

    pub fn connect_phone(&mut self) {
        self.devices.scan.asked = true;
        self.devices.scan.rested = false;
    }

    /// Make, renew and put away the code. Says whether the view changed.
    pub fn expire_code(&mut self, tx: &mut Tx) -> bool {
        let offered = self.devices.offers_code();
        let scan = &self.devices.scan;
        let Some((start, code)) = &scan.code else {
            let wanted = (offered || scan.asked) && !scan.rested;
            if !wanted || !self.code_has_place(false) || self.devices.pending.is_some() {
                return false;
            }
            self.pair_phone();
            return self.devices.pending.is_some();
        };
        let (age, sync) = (start.elapsed(), code.scope == "sync");
        if !self.code_has_place(sync) || (sync && age >= LIFE) {
            self.devices.scan.code = None;
            return true;
        }
        tx.wake_after(LOOK);
        if age >= LIFE {
            self.pair_phone();
        } else {
            self.look_at_code();
        }
        false
    }

    fn look_at_code(&mut self) {
        let scan = &mut self.devices.scan;
        if scan.looked.is_some_and(|at| at.elapsed() < LOOK) {
            return;
        }
        let Some((worker, (_, code))) = self.worker.as_ref().zip(scan.code.as_ref()) else {
            return;
        };
        let code = Code {
            pixels: Vec::new(),
            text: code.text.clone(),
            ..*code
        };
        let started = worker.task(move |store| {
            let now = standing(store, &code).unwrap_or(Standing::Waiting);
            Event::Devices(Box::new(Response::Standing(code.text, now)))
        });
        scan.looked = started.is_ok().then(Instant::now);
    }

    pub(super) fn code_stands(&mut self, code: &str, now: Standing) {
        let scan = &mut self.devices.scan;
        if scan.code.as_ref().is_none_or(|(_, c)| c.text != code) || now == Standing::Waiting {
            return;
        }
        let phone = scan.code.take().is_some_and(|(_, c)| c.scope != "sync");
        match now {
            Standing::Used => {
                scan.connected = phone;
                self.device_task("Checking access…", super::listed);
            }
            Standing::Waiting | Standing::Replaced => scan.rested = true,
        }
    }

    /// The code itself, or the way to get one.
    pub(super) fn phone_code(&self) -> El {
        let c = self.data.colors;
        let scan = &self.devices.scan;
        if let Some((_, code)) = scan.code.as_ref().filter(|(_, code)| code.scope != "sync") {
            return super::qr_image(code);
        }
        let ask = Action::Device(Input::Phone);
        if !self.devices.offers_code() && !scan.asked {
            return primary("pair-phone", "Show code", c, ask);
        }
        // A code for a computer takes the place of the phone's.
        if scan.rested || scan.code.is_some() {
            return outline("pair-phone", "Show code", c, ask);
        }
        col()
            .w(SIDE)
            .h(SIDE)
            .radius(super::ROUND)
            .fill(self.data.colors.tint)
            .center()
            .center_y()
            .child(
                text("Making a code…")
                    .font(LABEL)
                    .color(self.data.colors.muted),
            )
    }

    pub(super) fn phone_words(&self) -> El {
        let c = self.data.colors;
        let (title, detail) = if self.devices.scan.connected {
            ("Phone connected", "Scan again to add another phone.")
        } else {
            (
                "Connect a phone",
                "Scan with BooCode on your phone, once per computer.",
            )
        };
        let mark = if self.devices.scan.connected {
            Icon::Check
        } else {
            Icon::Scan
        };
        col()
            .key("phone-words")
            .gap(4.)
            .child(
                row()
                    .gap(8.)
                    .center_y()
                    .child(mark.draw(15., c.text))
                    .child(text(title).font(TITLE).color(c.text)),
            )
            .child(text(detail).font(BODY).color(c.muted).wrap())
    }

    /// The top of the devices list.
    pub(crate) fn phone_card(&self) -> El {
        col()
            .key("phone-card")
            .w_full()
            .gap(12.)
            .child(row().w_full().center().child(self.phone_code()))
            .child(self.phone_words())
            .children(self.wall_line())
    }

    fn wall_line(&self) -> Option<El> {
        let c = self.data.colors;
        let door = self.devices.door;
        (door.on && door.walled).then(|| {
            row()
                .gap(8.)
                .center_y()
                .child(
                    text("The firewall blocks phones.")
                        .font(LABEL)
                        .color(c.muted)
                        .grow(1.)
                        .shrink()
                        .min_w(0.)
                        .wrap(),
                )
                .child(
                    outline(
                        "phone-wall-menu",
                        "Open port",
                        c,
                        Action::Device(Input::Wall),
                    )
                    .disabled(self.devices.pending.is_some()),
                )
        })
    }
}

#[cfg(test)]
mod tests;
