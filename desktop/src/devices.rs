mod links;
use crate::{
    Action, Event, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, named, primary, small},
    theme::Colors,
};
use omarchycode::Store;
use omarchycode_remote::{Conflict, Report, Resolve, SyncProfile, devices, revoke};
use rune::{El, Tx, col, el, row, text};
use std::{path::PathBuf, sync::Arc};

type Grant = (i64, String, i64);

#[derive(Default)]
pub struct PanelState {
    direct: Option<omarchycode_remote::Direct>,
    profile: Option<Arc<SyncProfile>>,
    grants: Option<Vec<Grant>>,
    links: Option<links::Menu>,
    pub confirm: Option<i64>,
    pub code: Option<(std::time::Instant, omarchycode_remote::Code)>,
    pending: Option<&'static str>,
    conflict: Option<Box<Conflict>>,
    status: Option<Result<String, String>>,
}

#[derive(Clone, Copy)]
pub enum Input {
    Direct(Option<&'static str>),
    Pair(Option<&'static str>),
    Links(links::Control),
    Choose,
    Clear,
    Sync(Resolve),
    List,
    Confirm(Option<i64>),
    Revoke(i64),
}

pub enum Response {
    Direct(omarchycode_remote::Direct, omarchycode_remote::Code),
    Code(omarchycode_remote::Code),
    Links(links::Menu),
    Offers(Vec<omarchycode_remote::Channel>),
    Review(Arc<SyncProfile>),
    List(Vec<Grant>),
    Synced(Report),
    Conflict(Box<Conflict>),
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
                Err(error) => match error.downcast_ref::<Conflict>() {
                    Some(conflict) => Response::Conflict(Box::new(conflict.clone())),
                    None => Response::Error(error.to_string()),
                },
            };
            Event::Devices(Box::new(response))
        });
        self.devices.confirm = None;
        self.devices.conflict = None;
        self.devices.status = None;
        match result {
            Ok(()) => self.devices.pending = Some(label),
            Err(e) => self.devices.status = Some(Err(e.to_string())),
        }
    }

    pub fn read_devices(&mut self) {
        self.devices.links = None;
        self.device_task("Checking access…", |store| {
            Ok(Response::List(devices(store)?))
        });
    }

    pub(super) fn review_device(&mut self, path: PathBuf) {
        self.devices.profile = None;
        self.device_task("Checking profile…", move |_| {
            let profile = SyncProfile::inspect(&path).map_err(|_| {
                anyhow::anyhow!("Choose a private sync profile created by boocode remote pair.")
            })?;
            Ok(Response::Review(Arc::new(profile)))
        });
    }

    pub fn device_input(&mut self, input: Input, tx: &mut Tx) {
        if self.devices.pending.is_some() {
            return;
        }
        match input {
            Input::Direct(kind) => self.direct_pairing(kind),
            Input::Pair(kind) => {
                self.devices.code = None;
                if let Some(kind) = kind {
                    self.device_task("Checking the LAN gateway…", move |store| {
                        Ok(Response::Code(omarchycode_remote::invitation(store, kind)?))
                    });
                }
            }
            Input::Links(control) => self.link_input(control),
            Input::Choose => tx.open_file(
                rune::FileDialogOptions::default(),
                |s: &mut Self, result, _| {
                    if s.panel != Some(Panel::Settings) || s.devices.pending.is_some() {
                        return;
                    }
                    match result {
                        Ok(Some(path)) => s.review_device(path),
                        Ok(None) => (),
                        Err(e) => s.devices.status = Some(Err(e.to_string())),
                    }
                },
            ),
            Input::Clear => {
                self.devices.profile = None;
                self.devices.status = None;
                self.devices.conflict = None;
            }
            Input::List => self.read_devices(),
            Input::Confirm(id) => self.devices.confirm = id,
            Input::Revoke(id) => {
                if id > 0 && self.devices.confirm == Some(id) {
                    self.device_task("Removing access…", move |store| {
                        revoke(store, id)?;
                        Ok(Response::List(devices(store)?))
                    });
                }
            }
            Input::Sync(policy) => {
                if !matches!(policy, Resolve::Stop) && self.devices.conflict.is_none() {
                    return;
                }
                let Some(profile) = self.devices.profile.clone() else {
                    return;
                };
                self.device_task("Syncing…", move |store| {
                    Ok(Response::Synced(profile.exchange(store, policy)?))
                });
            }
        }
    }

    fn direct_pairing(&mut self, kind: Option<&'static str>) {
        self.devices.code = None;
        let Some(scope) = kind else {
            self.devices.direct = None;
            self.devices.status = Some(Ok("Direct phone access stopped.".into()));
            return;
        };
        if !self.devices.sharing() {
            self.device_task("Starting phone access…", move |store| {
                let (access, code) = omarchycode_remote::direct_phone(store, scope)?;
                Ok(Response::Direct(access, code))
            });
        }
    }

    pub fn device_result(&mut self, result: Response) {
        self.devices.pending = None;
        match result {
            Response::Direct(access, code) => {
                if self.panel == Some(Panel::Settings)
                    && self.section == crate::settings::Page::Devices
                {
                    self.devices.direct = Some(access);
                    self.devices.code = Some((std::time::Instant::now(), code));
                }
            }
            Response::Code(code) => {
                if self.panel == Some(Panel::Settings)
                    && self.section == crate::settings::Page::Devices
                {
                    self.devices.code = Some((std::time::Instant::now(), code));
                }
            }
            Response::Links(menu) => self.devices.links = Some(menu),
            Response::Offers(offers) => {
                if let Some(menu) = &mut self.devices.links {
                    menu.set_offers(offers);
                }
            }
            Response::List(grants) => self.devices.grants = Some(grants),
            Response::Review(profile) => self.devices.profile = Some(profile),
            Response::Synced(report) => {
                self.devices.status = Some(Ok(summary(&report)));
                self.refresh();
            }
            Response::Conflict(field) => self.devices.conflict = Some(field),
            Response::Error(message) => self.devices.status = Some(Err(message)),
        }
    }
}

impl PanelState {
    #[cfg(test)]
    pub fn ready(&self) -> bool {
        self.pending.is_none()
    }

    pub fn sample(&mut self) {
        self.grants = Some(vec![
            (4, "view".into(), 1_797_055_440),
            (3, "sync".into(), 1_796_777_700),
        ]);
    }

    fn sharing(&self) -> bool {
        self.direct
            .as_ref()
            .is_some_and(omarchycode_remote::Direct::active)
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

    fn destinations(&self, c: Colors, narrow: bool) -> El {
        let mut content = col()
            .w_full()
            .padding(17.)
            .gap(12.)
            .fill(c.rail)
            .radius(12.);
        let Some(profile) = &self.profile else {
            let description =
                "Choose your pairing profile to review the addresses before you sync.";
            return content
                .child(text("Sync with another computer").font(TITLE).color(c.text))
                .child(text(description).font(LABEL).color(c.muted).wrap())
                .child(row().child(primary(
                    "device-choose",
                    "Choose profile",
                    c,
                    Action::Device(Input::Choose),
                )));
        };
        let (local, fallback) = profile.routes();
        content = content
            .child(text("Local address").font(TITLE).color(c.text))
            .child(text(local).font(LABEL).color(c.text).wrap());
        if let Some(url) = fallback {
            content = content
                .child(
                    text("If the local network is unavailable")
                        .font(LABEL)
                        .color(c.muted),
                )
                .child(text(url).font(LABEL).color(c.text).wrap());
        }
        content = content.child(
            text(format!("Workspace {}", profile.workspace()))
                .font(CAPTION)
                .color(c.muted)
                .wrap(),
        );
        self.sync_controls(content, c, narrow)
    }

    fn sync_controls(&self, content: El, c: Colors, narrow: bool) -> El {
        let line = if narrow {
            col().gap(8.)
        } else {
            row().gap(10.).center_y()
        };
        if let Some(conflict) = &self.conflict {
            let (here, there) = conflict.values();
            let mut choices = line;
            for (key, title, value, local) in [
                ("device-local", "Use this computer", here, true),
                ("device-peer", "Use other computer", there, false),
            ] {
                let choice = Action::Device(Input::Sync(conflict.choose(local)));
                let button = named(key, title, Icon::Devices, c, choice);
                choices = choices.child(
                    col()
                        .gap(8.)
                        .grow(1.)
                        .shrink()
                        .padding(12.)
                        .radius(10.)
                        .fill(c.tint)
                        .child(
                            text(value.to_owned())
                                .font(LABEL)
                                .color(c.text)
                                .wrap_anywhere(),
                        )
                        .child(row().child(button)),
                );
            }
            return content
                .child(text(format!("Both computers changed the {}.", conflict.0)).font(LABEL).color(c.text).wrap())
                .child(choices)
                .child(text("Choose for this setting. Nothing is saved until all conflicts are resolved.")
                    .font(CAPTION).color(c.muted).wrap())
                .child(row().child(named("device-clear", "Cancel", Icon::X, c, Action::Device(Input::Clear))));
        }
        content.child(
            line.child(primary(
                "device-sync",
                "Sync now",
                c,
                Action::Device(Input::Sync(Resolve::Stop)),
            ))
            .child(named(
                "device-clear",
                "Close profile",
                Icon::X,
                c,
                Action::Device(Input::Clear),
            )),
        )
    }

    fn grant(&self, c: Colors, grant: &Grant, narrow: bool) -> El {
        let (id, scope, created) = grant;
        let title = match scope.as_str() {
            "view" => "View sessions",
            "control" => "Control sessions",
            "sync" => "Sync settings and prompts",
            _ => "Unknown grant",
        };
        let info = col()
            .grow(1.)
            .min_w(0.)
            .shrink()
            .gap(5.)
            .child(
                text(format!("{title}  ·  #{id}"))
                    .font(TITLE)
                    .color(c.text)
                    .wrap(),
            )
            .child(
                text(crate::actions::when(Some(*created)))
                    .font(CAPTION)
                    .color(c.muted)
                    .wrap(),
            );
        let mut line = if narrow { col() } else { row().center_y() };
        line = line
            .key(format!("device-grant-{id}"))
            .w_full()
            .fill(c.rail)
            .radius(12.)
            .gap(12.)
            .padding(15.)
            .child(info);
        line.child(self.grant_controls(c, *id))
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

impl Studio {
    pub fn device_settings(&self, mut list: El, narrow: bool) -> El {
        let c = self.data.colors;
        let state = &self.devices;
        if let Some(menu) = state
            .links
            .as_ref()
            .filter(|m| self.active.target.thread == Some(m.thread))
        {
            return state.feedback(list.child(self.link_settings(menu, c)), c);
        }
        let detail = "Sync shares saved drafts for projects with matching names, sent prompts, preferences and alert receipts. Unfinished typing, attachments and sign-ins stay here.";
        list = list
            .child(self.direct_card())
            .child(self.pairing_card())
            .child(state.destinations(c, narrow))
            .child(text(detail).font(LABEL).color(c.muted).wrap());
        if self.active.target.thread.is_some() {
            list = list.child(row().child(named(
                "devices-links",
                "GitHub links",
                Icon::Git,
                c,
                Action::Device(Input::Links(links::Control::Open)),
            )));
        }
        self.device_grants(state.feedback(list, c), narrow)
    }

    fn device_grants(&self, mut list: El, narrow: bool) -> El {
        let c = self.data.colors;
        let state = &self.devices;
        list = list.child(
            row()
                .key("device-access")
                .center_y()
                .gap(8.)
                .pt(14.)
                .child(
                    text("Access to this computer")
                        .font(TITLE)
                        .color(c.text)
                        .grow(1.),
                )
                .child(small(
                    "device-refresh",
                    "Refresh access",
                    Icon::Refresh,
                    c,
                    Action::Device(Input::List),
                )),
        );
        let Some(grants) = &state.grants else {
            return list.child(row().key("device-check").child(named(
                "device-load",
                "Check access",
                Icon::Devices,
                c,
                Action::Device(Input::List),
            )));
        };
        if grants.is_empty() {
            return list.child(
                text("No devices have paired access.")
                    .key("device-empty")
                    .font(LABEL)
                    .color(c.muted),
            );
        }
        for grant in grants.iter().take(64) {
            list = list.child(state.grant(c, grant, narrow));
        }
        list
    }
}

impl Studio {
    pub fn expire_code(&mut self, tx: &mut Tx) -> bool {
        let Some((start, _)) = &self.devices.code else {
            return false;
        };
        let wait = std::time::Duration::from_secs(300).saturating_sub(start.elapsed());
        if wait.is_zero() {
            self.devices.code = None;
            return true;
        }
        tx.wake_after(wait);
        false
    }

    fn direct_card(&self) -> El {
        let c = self.data.colors;
        let block = col()
            .gap(8.)
            .child(text("iPhone on this network").font(TITLE).color(c.text));
        if self.devices.sharing() {
            return block
                .child(
                    text("Direct access is on. Stopping it cancels phone runs.")
                        .font(LABEL)
                        .color(c.muted)
                        .wrap(),
                )
                .child(row().child(named(
                    "stop-direct",
                    "Stop sharing",
                    Icon::Stop,
                    c,
                    Action::Device(Input::Direct(None)),
                )));
        }
        let mut choices = row().gap(6.).flex_wrap();
        for (title, scope) in [("View only", "view"), ("Control from phone", "control")] {
            choices = choices.child(
                button(
                    format!("direct-{scope}"),
                    title,
                    c,
                    Action::Device(Input::Direct(Some(scope))),
                )
                .disabled(self.devices.pending.is_some())
                .fill(c.tint)
                .child(text(title).font(LABEL).color(c.text)),
            );
        }
        block.child(text("Start temporary LAN sharing and scan the code with Camera. Control can edit messages, run agents and approve tools for those runs.")
            .font(LABEL).color(c.muted).wrap()).child(choices)
    }

    fn pairing_card(&self) -> El {
        let c = self.data.colors;
        let block = col().gap(8.).child(
            text(if self.devices.code.is_some() {
                "Pair with QR"
            } else {
                "Configured gateway"
            })
            .font(TITLE)
            .color(c.text),
        );
        if let Some((_, code)) = &self.devices.code {
            return block
                .child(
                    text(format!(
                        "Scan with Camera for {} access. Single use, valid for five minutes.",
                        code.scope
                    ))
                    .font(LABEL)
                    .color(c.muted)
                    .wrap(),
                )
                .child(row().child(qr_image(code)))
                .child(named(
                    "hide-qr",
                    "Hide code",
                    Icon::X,
                    c,
                    Action::Device(Input::Pair(None)),
                ));
        }
        let mut choices = row().gap(6.).flex_wrap();
        for (name, scope) in [
            ("View on phone", "view"),
            ("Control from phone", "control"),
            ("Sync computer", "sync"),
        ] {
            choices = choices.child(
                button(
                    format!("pair-{scope}"),
                    name,
                    c,
                    Action::Device(Input::Pair(Some(scope))),
                )
                .disabled(self.devices.pending.is_some())
                .fill(c.tint)
                .child(text(name).font(LABEL).color(c.text)),
            );
        }
        block.child(text("Use the private gateway on this computer. Control can run agents and, if enabled, approve their tools. A new code replaces the previous invitation.").font(LABEL).color(c.muted).wrap()).child(choices)
    }
}

fn qr_image(code: &omarchycode_remote::Code) -> El {
    let step = if code.side > 80 { 2. } else { 3. };
    let mut qr = col().padding(step * 4.).fill(rune::Color::WHITE);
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
