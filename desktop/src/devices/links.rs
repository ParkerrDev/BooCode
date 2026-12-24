use super::{
    Action, Colors, El, Icon, Input, LABEL, Response, Store, Studio, TITLE, button, col, named,
    primary, row, text,
};
use omarchycode::github::sharing::Share;
use omarchycode_remote::{Channel, offer_links};

#[derive(Clone, Copy)]
pub enum Operation {
    Offer(i64),
    Join(usize),
    Stop(usize),
}

#[derive(Clone, Copy)]
pub enum Control {
    Open,
    Close,
    Find,
    Sync,
    Review(Option<Operation>),
    Apply,
}

pub struct Menu {
    pub thread: i64,
    shares: Vec<Share>,
    offers: Option<Vec<Channel>>,
    confirm: Option<Operation>,
}

fn act(control: Control) -> Action {
    Action::Device(Input::Links(control))
}

impl Menu {
    pub(super) fn set_offers(&mut self, mut offers: Vec<Channel>) {
        offers.retain(|c| c.round == 0 && !self.shares.iter().any(|s| s.channel == c.code));
        self.offers = Some(offers);
    }

    fn load(store: &Store, thread: i64) -> anyhow::Result<Response> {
        let shares = store
            .link_shares(None)?
            .into_iter()
            .filter(|s| s.thread == thread)
            .collect();
        Ok(Response::Links(Self {
            thread,
            shares,
            offers: None,
            confirm: None,
        }))
    }

    fn question(&self, op: Operation) -> Option<(String, &'static str)> {
        let id = self.thread;
        let question = match op {
            Operation::Offer(device) => (
                format!(
                    "Offer all GitHub links from thread #{id} to device #{device}? The other computer must join before links sync."
                ),
                "Offer links",
            ),
            Operation::Join(i) => {
                let code = &self.offers.as_ref()?.get(i)?.code;
                (
                    format!("Join {code} to thread #{id}? The next sync combines both lists."),
                    "Join lists",
                )
            }
            Operation::Stop(i) => {
                let code = &self.shares.get(i)?.channel;
                (
                    format!("Stop sharing {code}? Links already synced stay on both computers."),
                    "Stop sharing",
                )
            }
        };
        Some(question)
    }

    fn confirmation(&self, c: Colors, op: Operation) -> El {
        let mut view = col().gap(12.);
        if let Some((question, label)) = self.question(op) {
            view = view.child(text(question).font(TITLE).color(c.text).wrap());
            if !matches!(op, Operation::Stop(_)) {
                view=view.child(text("Future additions and removals sync both ways. Removing a PR also clears its watch. Watches and conversations stay local.")
                    .font(LABEL).color(c.muted).wrap());
            }
            view = view.child(
                row()
                    .gap(8.)
                    .child(primary("links-confirm", label, c, act(Control::Apply)))
                    .child(named(
                        "links-cancel",
                        "Cancel",
                        Icon::X,
                        c,
                        act(Control::Review(None)),
                    )),
            );
        }
        view
    }

    fn existing(&self, c: Colors) -> El {
        let mut list = col().gap(8.);
        for (i, share) in self.shares.iter().enumerate().take(4096) {
            let location = share
                .device
                .map_or_else(|| "Joined".to_owned(), |d| format!("Device #{d}"));
            let status = if share.pending {
                "Retry pending".to_owned()
            } else if share.synced_at.is_some() {
                format!("Synced {}", crate::actions::when(share.synced_at))
            } else {
                "Waiting for sync".to_owned()
            };
            list = list.child(
                row()
                    .gap(10.)
                    .center_y()
                    .child(
                        col()
                            .grow(1.)
                            .min_w(0.)
                            .gap(4.)
                            .child(
                                text(format!("{location} · {status}"))
                                    .font(LABEL)
                                    .color(c.text)
                                    .wrap(),
                            )
                            .child(
                                text(share.channel.clone())
                                    .font(LABEL)
                                    .color(c.muted)
                                    .wrap(),
                            ),
                    )
                    .child(
                        button(
                            format!("links-stop-{i}"),
                            "Stop sharing",
                            c,
                            act(Control::Review(Some(Operation::Stop(i)))),
                        )
                        .child(text("Stop").font(LABEL).color(c.text)),
                    ),
            );
        }
        list
    }

    fn available(&self, c: Colors) -> El {
        let mut list = col().gap(6.);
        if self.shares.iter().any(|s| s.device.is_none()) {
            list =
                list.child(row().child(primary("links-sync", "Sync links", c, act(Control::Sync))));
        }
        list = list.child(row().child(named(
            "links-find",
            "Find offers",
            Icon::Refresh,
            c,
            act(Control::Find),
        )));
        if let Some(offers) = &self.offers {
            if offers.is_empty() {
                list = list.child(
                    text("No new offers from this computer.")
                        .font(LABEL)
                        .color(c.muted),
                );
            }
            for (i, offer) in offers.iter().enumerate().take(64) {
                list = list.child(
                    row()
                        .gap(8.)
                        .center_y()
                        .child(
                            text(offer.code.clone())
                                .font(LABEL)
                                .color(c.text)
                                .grow(1.)
                                .wrap(),
                        )
                        .child(named(
                            format!("links-join-{i}"),
                            "Join",
                            Icon::Add,
                            c,
                            act(Control::Review(Some(Operation::Join(i)))),
                        )),
                );
            }
        }
        list
    }
}

impl Studio {
    pub(super) fn link_input(&mut self, control: Control) {
        let Some(thread) = self.active.target.thread else {
            return;
        };
        match control {
            Control::Close => self.read_devices(),
            Control::Open => {
                self.devices.profile = self.devices.computers.profile();
                self.device_task("Reading link lists…", move |store| {
                    Menu::load(store, thread)
                });
            }
            Control::Review(choice) => {
                if let Some(menu) = self.devices.links.as_mut().filter(|m| m.thread == thread) {
                    menu.confirm = choice;
                }
            }
            Control::Sync => {
                if let Some(profile) = self.devices.profile.clone() {
                    self.device_task("Syncing GitHub links…", move |store| {
                        profile.sync_thread_links(store, thread)?;
                        Menu::load(store, thread)
                    });
                }
            }
            Control::Find => {
                if let Some(profile) = self.devices.profile.clone() {
                    self.device_task("Checking offers…", move |_| {
                        Ok(Response::Offers(profile.link_offers()?))
                    });
                }
            }
            Control::Apply => self.apply_link_choice(thread),
        }
    }

    fn apply_link_choice(&mut self, thread: i64) {
        let Some(menu) = self.devices.links.as_mut().filter(|m| m.thread == thread) else {
            return;
        };
        match menu.confirm.take() {
            Some(Operation::Offer(id)) => self.device_task("Creating offer…", move |store| {
                offer_links(store, id, thread)?;
                Menu::load(store, thread)
            }),
            Some(Operation::Join(i)) => {
                let Some(channel) = menu.offers.as_ref().and_then(|rows| rows.get(i)) else {
                    return;
                };
                let code = channel.code.clone();
                let Some(profile) = self.devices.profile.clone() else {
                    return;
                };
                self.device_task("Joining lists…", move |store| {
                    profile.join_links(store, thread, &code)?;
                    Menu::load(store, thread)
                });
            }
            Some(Operation::Stop(i)) => {
                let Some(share) = menu.shares.get(i) else {
                    return;
                };
                let code = share.channel.clone();
                self.device_task("Stopping sharing…", move |store| {
                    store.stop_links(&code)?;
                    Menu::load(store, thread)
                });
            }
            None => (),
        }
    }

    pub(super) fn link_settings(&self, menu: &Menu, c: Colors) -> El {
        let mut content = col()
            .w_full()
            .gap(14.)
            .child(row().child(named(
                "links-back",
                "Environments",
                Icon::Back,
                c,
                act(Control::Close),
            )))
            .child(
                text(format!("GitHub links · Thread #{}", menu.thread))
                    .font(TITLE)
                    .color(c.text),
            );
        if let Some(op) = menu.confirm {
            return content.child(menu.confirmation(c, op));
        }
        content=content.child(text("Share issue and pull request URLs for this thread. You can pair threads with different names on each computer.")
            .font(LABEL).color(c.muted).wrap()).child(menu.existing(c));
        if let Some(profile) = &self.devices.profile {
            content = content
                .child(text(profile.routes().0).font(LABEL).color(c.muted).wrap())
                .child(menu.available(c));
        } else {
            content = content.child(
                text("Add a computer in Environments to join an offer.")
                    .font(LABEL)
                    .color(c.muted)
                    .wrap(),
            );
        }
        if let Some(grants) = &self.devices.grants {
            for (id, scope) in grants.iter().take(64).map(|g| (&g.id, &g.scope)) {
                if scope == "sync" && !menu.shares.iter().any(|row| row.device == Some(*id)) {
                    let op = Operation::Offer(*id);
                    content = content.child(
                        row()
                            .center_y()
                            .gap(10.)
                            .child(
                                text(format!("Device #{id}"))
                                    .font(LABEL)
                                    .color(c.text)
                                    .grow(1.),
                            )
                            .child(named(
                                format!("links-offer-{id}"),
                                "Offer links",
                                Icon::Add,
                                c,
                                act(Control::Review(Some(op))),
                            )),
                    );
                }
            }
        }
        content
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Store,
        check::click,
        tests::{pump_until, workspace},
    };
    use anyhow::{Context, Result};

    #[test]
    fn device_links_require_consent_for_this_thread_and_a_sync_grant() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut rt = workspace(&dir, 1)?;
        let store = Store::at(dir.path())?;
        std::fs::write(dir.path().join("sync-id"), [2; 16])?;
        omarchycode_remote::devices(&store)?;
        let db = rusqlite::Connection::open(dir.path().join("pairing.db"))?;
        for (scope, digest) in [("sync", "a"), ("view", "b")] {
            db.execute(
                "INSERT INTO devices(issuer,digest,scope,workspace) VALUES('issuer',?,?,?)",
                rusqlite::params![digest.repeat(64), scope, "02".repeat(16)],
            )?;
        }
        rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
        click(&mut rt, "pane-1/prompt")?;
        rt.paste("Unsent task");
        click(&mut rt, "settings")?;
        click(&mut rt, "category-devices")?;
        pump_until(&mut rt, |s| s.devices.ready())?;
        click(&mut rt, "devices-links")?;
        pump_until(&mut rt, |s| s.devices.ready())?;
        assert!(rt.find("links-offer-2").is_none());
        click(&mut rt, "links-offer-1")?;
        click(&mut rt, "links-cancel")?;
        assert_eq!(store.link_shares(None)?.len(), 0);
        click(&mut rt, "links-offer-1")?;
        click(&mut rt, "links-confirm")?;
        pump_until(&mut rt, |s| s.devices.ready())?;
        let pairs = store.link_shares(None)?;
        let pair = pairs.first().context("Missing share")?;
        assert_eq!(Some(pair.thread), rt.state.active.target.thread);
        assert_eq!(pair.device, Some(1));
        click(&mut rt, "links-stop-0")?;
        click(&mut rt, "links-confirm")?;
        pump_until(&mut rt, |s| s.devices.ready())?;
        assert_eq!(store.link_shares(None)?.len(), 0);
        click(&mut rt, "links-back")?;
        pump_until(&mut rt, |s| s.devices.ready())?;
        assert!(rt.find("computer-add").is_some());
        assert_eq!(rt.state.active.draft.text, "Unsent task");
        Ok(())
    }
}
