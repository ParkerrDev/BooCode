//! The toolbar's device button: whether paired computers answer, when they
//! last synced, and whether a phone can connect.
use super::{
    computers::{Act, Computer, Computers, Reach, act},
    environments::{problem, synced},
};
use crate::{
    Action, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, small},
    settings::rows::outline,
    theme::Colors,
};
use rune::{Align, Color, El, Side, col, el, row, text};
use std::sync::OnceLock;

const ONLINE: u32 = 0x0034_d399;

/// This computer's name on the network, or what stands for it.
pub fn here() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        omarchycode_remote::local_name()
            .ok()
            .and_then(|url| {
                let host = url.strip_prefix("https://")?;
                Some(host.strip_suffix(".local").unwrap_or(host).to_owned())
            })
            .unwrap_or_else(|| "This computer".into())
    })
}

pub(super) fn dot(color: Color) -> El {
    el().w(8.).h(8.).radius(4.).fill(color)
}

pub(super) fn sharing_line(on: bool) -> &'static str {
    if on {
        "A phone on this network can connect."
    } else {
        "Phone access is off."
    }
}

pub(super) fn tone(state: &Computers, item: &Computer, c: Colors) -> Color {
    match state.reach.get(&item.id) {
        Some(Reach::Away(_)) => c.error,
        _ if item.error.is_some() => c.error,
        Some(Reach::Here(_)) => Color::srgb(ONLINE),
        None => c.muted,
    }
}

pub(super) fn state_line(state: &Computers, item: &Computer) -> String {
    if let Some(label) = state.busy.get(&item.id) {
        return (*label).to_owned();
    }
    let status = match state.reach.get(&item.id) {
        Some(Reach::Here(true)) => "Online",
        Some(Reach::Here(false)) => "Online through its fallback address",
        Some(Reach::Away(why)) if why.starts_with(super::computers::OFFLINE) => "Offline",
        Some(Reach::Away(_)) => "Needs attention",
        None => "Not checked yet",
    };
    format!("{status} · {}", synced(item))
}

impl Studio {
    /// Shown once there is a device to report on.
    pub fn computers_status(&self) -> Option<El> {
        let state = &self.devices.computers;
        let sharing = self.devices.sharing();
        if state.list.is_empty() && !sharing {
            return None;
        }
        let c = self.data.colors;
        let label = if state.busy.values().any(|v| *v == super::computers::SYNCING) {
            "Syncing devices"
        } else if state.healthy() == Some(false) {
            "A device needs attention"
        } else {
            "Devices and sync"
        };
        let color = match state.healthy() {
            Some(false) => Some(c.error),
            Some(true) => Some(Color::srgb(ONLINE)),
            None if sharing => Some(Color::srgb(ONLINE)),
            None => None,
        };
        let mut item = small(
            "devices-status",
            label,
            Icon::Devices,
            c,
            act(Act::Menu(!state.menu)),
        );
        if let Some(color) = color {
            item = item.child(el().absolute(19., 3.).w(6.).h(6.).radius(3.).fill(color));
        }
        Some(item)
    }

    pub fn computers_menu(&self) -> Option<El> {
        let state = &self.devices.computers;
        if !state.menu || self.panel.is_some() {
            return None;
        }
        let c = self.data.colors;
        let mut menu = c
            .popover(col().key("devices-menu").w(320.).padding(12.).gap(12.))
            .modal_tx(true, |s: &mut Self, _| s.devices.computers.menu = false)
            .child(device_line(
                here(),
                &format!("This device · {}", sharing_line(self.devices.sharing())),
                Color::srgb(ONLINE),
                c,
            ));
        for item in &state.list {
            let mut line = device_line(
                &item.name,
                &state_line(state, item),
                tone(state, item, c),
                c,
            );
            if let Some(why) = problem(item, state.reach.get(&item.id)) {
                line = line.child(
                    text(why.to_owned())
                        .font(CAPTION.lh(17.))
                        .color(c.error)
                        .pl(16.)
                        .wrap(),
                );
            }
            menu = menu.child(line);
        }
        let mut foot = row().gap(8.);
        if !state.list.is_empty() {
            foot = foot.child(
                outline("devices-sync", "Sync now", c, act(Act::SyncAll))
                    .disabled(!state.busy.is_empty()),
            );
        }
        let foot = foot.child(outline(
            "devices-manage",
            "Manage environments",
            c,
            act(Act::Manage),
        ));
        Some(self.attach(
            menu.child(foot),
            "devices-status",
            (Side::Bottom, Align::End, 6.),
        ))
    }

    pub(super) fn manage_computers(&mut self, tx: &mut rune::Tx) {
        self.devices.computers.menu = false;
        self.act(Action::Show(Panel::Settings), tx);
        self.set_section(crate::settings::Page::Devices);
    }
}

fn device_line(name: &str, detail: &str, color: Color, c: Colors) -> El {
    col()
        .w_full()
        .gap(3.)
        .child(
            row().gap(8.).center_y().child(dot(color)).child(
                text(name.to_owned())
                    .font(TITLE)
                    .color(c.text)
                    .shrink()
                    .min_w(0.)
                    .truncate(),
            ),
        )
        .child(
            text(detail.to_owned())
                .font(LABEL.lh(18.))
                .color(c.muted)
                .pl(16.)
                .wrap(),
        )
}
