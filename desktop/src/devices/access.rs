//! Settings, Access: phone sharing, pairing codes and everything allowed in.
use super::{
    Client, Input,
    computers::{ago, now},
    qr_image,
};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, primary, small},
    settings::rows::{Line, card, entry, heading, outline, section, toggle},
    theme::Colors,
};
use rune::{El, TextEdit, Tx, col, row, text};

fn device(input: Input) -> Action {
    Action::Device(input)
}

fn title(client: &Client) -> String {
    client.name.clone().unwrap_or_else(|| {
        let kind = if client.scope == "sync" {
            "Computer"
        } else {
            "Phone"
        };
        format!("{kind} #{}", client.id)
    })
}

fn issued(code: &omarchycode_remote::Code, c: Colors) -> El {
    let detail = "Paste this into Add environment on the other computer. It works once, and lets that computer sync and use the threads here.";
    let tool = |key: &str, label: &str, input| outline(key, label, c, device(input));
    col()
        .key("pairing-code")
        .w_full()
        .px(16.)
        .py(14.)
        .gap(12.)
        .child(text(detail).font(LABEL).color(c.text).wrap())
        .child(row().child(qr_image(code)))
        .child(
            row()
                .gap(8.)
                .child(tool("copy-code", "Copy code", Input::CopyCode))
                .child(tool("hide-qr", "Hide code", Input::Pair(None))),
        )
}

fn permission(client: &Client) -> &'static str {
    match client.scope.as_str() {
        "view" => "View threads",
        "control" => "Control threads",
        "sync" if client.uses => "Syncs and uses threads",
        "sync" => "Syncs only",
        _ => "Unknown access",
    }
}

impl Studio {
    pub fn access_settings(&self, list: El, narrow: bool) -> El {
        let c = self.data.colors;
        let list = list
            .child(section(c, "Phone", self.phone_rows()))
            .child(section(c, "Computer", [self.computer_row()]))
            .child(self.authorized(narrow))
            .child(section(
                c,
                "Address in pairing codes",
                [self.address_row(narrow)],
            ));
        self.devices.feedback(list, c)
    }

    fn phone_row(&self) -> El {
        let c = self.data.colors;
        let scan = &self.devices.scan;
        let copy = scan.code.as_ref().filter(|(_, code)| code.scope != "sync");
        let words = self
            .phone_words()
            .grow(1.)
            .shrink()
            .min_w(180.)
            .children(copy.map(|_| {
                let tool = outline("copy-code", "Copy code", c, device(Input::CopyCode));
                row().pt(6.).child(tool)
            }));
        row()
            .w_full()
            .flex_wrap()
            .gap(16.)
            .px(16.)
            .py(14.)
            .child(words)
            .child(self.phone_code())
    }

    fn phone_rows(&self) -> Vec<El> {
        let c = self.data.colors;
        let busy = self.devices.pending.is_some();
        let door = self.devices.door;
        let mut rows = vec![self.phone_row()];
        if door.port > 0 {
            let title = "Phone access";
            let on = toggle("phone-on", title, door.on, c, device(Input::Door(!door.on)));
            rows.push(
                Line::new("phones", title, "Off keeps every phone out.").show(c, on.disabled(busy)),
            );
        }
        if door.on && door.walled {
            let detail = format!(
                "Home Wi-Fi needs port {} open. Tailscale works either way.",
                door.port
            );
            rows.push(
                Line::new("phone-port", "This computer has a firewall", &detail).show(
                    c,
                    outline("phone-wall", "Open port", c, device(Input::Wall)).disabled(busy),
                ),
            );
        }
        rows
    }

    fn computer_row(&self) -> El {
        let c = self.data.colors;
        let shown = self.devices.scan.code.as_ref();
        let shown = shown.filter(|(_, code)| code.scope == "sync");
        if let Some((_, code)) = shown {
            return issued(code, c);
        }
        Line::new(
            "sync",
            "Sync a computer",
            "A phone that scans both computers does this by itself.",
        )
        .show(
            c,
            outline(
                "pair-sync",
                "Create code",
                c,
                device(Input::Pair(Some("sync"))),
            )
            .disabled(self.devices.pending.is_some()),
        )
    }

    fn address_row(&self, narrow: bool) -> El {
        let c = self.data.colors;
        let fields = if narrow { col() } else { row() }
            .w_full()
            .gap(8.)
            .child(entry(
                ("access-address", "Local address"),
                &self.devices.address,
                c,
                |s: &mut Self| &mut s.devices.address,
                device(Input::Address),
            ))
            .child(entry(
                ("access-fallback", "Fallback address (optional)"),
                &self.devices.fallback,
                c,
                |s: &mut Self| &mut s.devices.fallback,
                device(Input::Address),
            ));
        col()
            .w_full()
            .px(16.)
            .py(14.)
            .gap(10.)
            .child(
                text(format!(
                    "New codes point here. Leave the local address empty to use {}.local. The fallback is tried when the local network cannot be reached.",
                    super::status::here()
                ))
                .font(CAPTION.lh(17.))
                .color(c.muted)
                .wrap(),
            )
            .child(fields)
            .child(row().child(outline(
                "access-save",
                "Save addresses",
                c,
                device(Input::Address),
            )))
    }

    fn authorized(&self, narrow: bool) -> El {
        let c = self.data.colors;
        let top = row()
            .key("device-access")
            .px(16.)
            .center_y()
            .gap(8.)
            .child(heading(c, "Authorized clients").grow(1.))
            .child(small(
                "device-refresh",
                "Refresh access",
                Icon::Refresh,
                c,
                device(Input::List),
            ));
        let rows = match &self.devices.grants {
            None => vec![blank("Access has not been checked yet.", c)],
            Some(all) if all.is_empty() => {
                vec![blank("No devices have paired access.", c).key("device-empty")]
            }
            Some(all) => all
                .iter()
                .take(64)
                .map(|client| self.client(client, narrow))
                .collect(),
        };
        col()
            .w_full()
            .gap(10.)
            .pb(20.)
            .child(top)
            .child(card(c, rows))
    }

    fn client(&self, client: &Client, narrow: bool) -> El {
        let c = self.data.colors;
        let id = client.id;
        let name = if self.devices.renaming == Some(id) {
            self.client_name(id)
        } else {
            row()
                .gap(4.)
                .center_y()
                .child(
                    text(title(client))
                        .font(TITLE)
                        .color(c.text)
                        .shrink()
                        .min_w(0.)
                        .truncate(),
                )
                .child(
                    small(
                        format!("access-rename-{id}"),
                        "Rename device",
                        Icon::Edit,
                        c,
                        device(Input::Rename(Some(id))),
                    )
                    .w(22.)
                    .h(22.),
                )
        };
        let last = client.seen.map_or_else(
            || "Not connected yet".into(),
            |at| format!("Last connected {}", ago(at, now())),
        );
        let paired = ago(client.created, now());
        let level = self.level(client);
        let level = level.filter(|_| self.devices.confirm != Some(id));
        // The choice beside it already says what it may do.
        let facts = match level {
            Some(_) => format!("{last} · Paired {paired}"),
            None => format!("{} · {last} · Paired {paired}", permission(client)),
        };
        let line = |words: String| text(words).font(CAPTION.lh(17.)).color(c.muted).wrap();
        let info = col()
            .grow(1.)
            .min_w(0.)
            .shrink()
            .gap(3.)
            .child(name)
            .child(line(facts))
            .children(
                self.warning(client)
                    .map(|words| line(words.into()).key(format!("access-note-{id}"))),
            );
        let tools = row().center_y().gap(6.).children(level);
        let line = if narrow { col() } else { row().center_y() };
        line.key(format!("device-grant-{id}"))
            .w_full()
            .gap(12.)
            .px(16.)
            .py(12.)
            .child(info)
            .child(tools.child(self.devices.grant_controls(c, id)))
    }

    /// What a computer's access means, or what revoking it does.
    fn warning(&self, client: &Client) -> Option<&'static str> {
        if client.scope != "sync" {
            return None;
        }
        if self.devices.confirm == Some(client.id) {
            return Some(if client.computer.is_some() {
                "It can no longer sync with this computer or use the threads here. This computer forgets it too, so you cannot use its threads until you pair again."
            } else {
                "It can no longer sync with this computer or use the threads here."
            });
        }
        client.uses.then_some(
            "With threads, it has full control of the agents here: what you may ask of them, it may too.",
        )
    }

    /// View or control for a phone. One paired for view must pair again. A
    /// computer syncs, and may use the threads here too.
    fn level(&self, client: &Client) -> Option<El> {
        let (id, scope) = (client.id, client.scope.as_str());
        let choices = if scope == "sync" {
            [
                ("Sync only", "sync", !client.uses, Input::Uses(id, false)),
                (
                    "Sync and threads",
                    "uses",
                    client.uses,
                    Input::Uses(id, true),
                ),
            ]
        } else if client.granted == "control" {
            [
                ("View", "view", scope == "view", Input::Allow(id, "view")),
                (
                    "Control",
                    "control",
                    scope == "control",
                    Input::Allow(id, "control"),
                ),
            ]
        } else {
            return None;
        };
        let c = self.data.colors;
        let mut choice = row()
            .gap(2.)
            .padding(2.)
            .radius(c.round(8.))
            .fill(c.text.alpha(0.06));
        for (label, key, on, input) in choices {
            let mut item = button(
                format!("access-{key}-{id}"),
                format!("{label}{}", if on { ", selected" } else { "" }),
                c,
                device(input),
            )
            .h(26.)
            .disabled(on)
            .child(
                text(label)
                    .font(LABEL)
                    .color(if on { c.text } else { c.muted }),
            );
            if on {
                item = item.fill(c.text.alpha(0.1));
            }
            choice = choice.child(item);
        }
        Some(choice)
    }

    fn client_name(&self, id: i64) -> El {
        let c = self.data.colors;
        row()
            .gap(6.)
            .center_y()
            .child(entry(
                ("access-name", "Device name"),
                &self.devices.name,
                c,
                |s: &mut Self| &mut s.devices.name,
                device(Input::SaveName(id)),
            ))
            .child(primary(
                "access-name-save",
                "Save",
                c,
                device(Input::SaveName(id)),
            ))
            .child(small(
                "access-name-cancel",
                "Cancel",
                Icon::X,
                c,
                device(Input::Rename(None)),
            ))
    }

    pub(super) fn rename_device(&mut self, id: Option<i64>, tx: &mut Tx) {
        let known = self
            .devices
            .grants
            .iter()
            .flatten()
            .find(|g| Some(g.id) == id);
        self.devices.name = TextEdit::new(known.and_then(|g| g.name.clone()).unwrap_or_default());
        self.devices.renaming = id;
        if id.is_some() {
            tx.focus("access-name", true);
        }
    }

    pub(super) fn save_address(&mut self, tx: &mut Tx) {
        let filled = |edit: &TextEdit| {
            let value = edit.text.trim().trim_end_matches('/');
            (!value.is_empty()).then(|| value.to_owned())
        };
        let local = filled(&self.devices.address);
        let fallback = filled(&self.devices.fallback);
        let named = local
            .clone()
            .map_or_else(omarchycode_remote::local_name, Ok)
            .and_then(|local| omarchycode_remote::check_addresses(&local, fallback.as_deref()));
        self.devices.status = Some(match named {
            Ok(()) => {
                let mut next = self.options.now.clone();
                next.address = local;
                next.fallback = fallback;
                self.option_input(crate::settings::OptionInput::Set(Box::new(next)), tx);
                Ok("Addresses saved. New codes use them.".into())
            }
            Err(error) => Err(error.to_string()),
        });
    }

    /// Fill the address fields from what is saved, then read who has access.
    pub fn open_access(&mut self) {
        let now = &self.options.now;
        self.devices.address = TextEdit::new(now.address.clone().unwrap_or_default());
        self.devices.fallback = TextEdit::new(now.fallback.clone().unwrap_or_default());
        self.devices.renaming = None;
        self.fresh_code();
        self.read_devices();
    }
}

fn blank(message: &str, c: Colors) -> El {
    row()
        .px(16.)
        .py(14.)
        .child(text(message.to_owned()).font(LABEL).color(c.muted).wrap())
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
    fn a_phone_is_named_lowered_to_view_and_given_control_back() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        omarchycode_remote::devices(&store)?;
        let db = rusqlite::Connection::open(dir.path().join("pairing.db"))?;
        for (scope, digest) in [("sync", "1"), ("view", "2"), ("control", "3")] {
            db.execute(
                "INSERT INTO devices(issuer,digest,scope,workspace) VALUES('a',?,?,'test')",
                [digest, scope],
            )?;
        }
        let mut rt = workspace(&dir, 1)?;
        rt.update(|s, _| s.setup(std::sync::Arc::new(|| {})));
        click(&mut rt, "settings")?;
        click(&mut rt, "category-access")?;
        pump_until(&mut rt, |s| s.devices.ready())?;
        // Only a phone that paired for control has a choice to make.
        assert!(rt.find("access-view-2").is_none() && rt.find("access-view-1").is_none());
        // A computer's access to threads is explained where it is given.
        assert!(rt.find("access-note-1").is_none());
        click(&mut rt, "access-uses-1")?;
        pump_until(&mut rt, |s| s.devices.ready())?;
        assert!(rt.find("access-note-1").is_some() && rt.find("access-note-3").is_none());
        click(&mut rt, "access-view-3")?;
        pump_until(&mut rt, |s| s.devices.ready())?;
        let scope = |id: i64| -> Result<String> {
            let all = omarchycode_remote::clients(&store)?;
            Ok(all
                .iter()
                .find(|c| c.id == id)
                .context("no phone")?
                .scope
                .clone())
        };
        assert_eq!(scope(3)?, "view");
        click(&mut rt, "access-control-3")?;
        pump_until(&mut rt, |s| s.devices.ready())?;
        assert_eq!(scope(3)?, "control");
        click(&mut rt, "access-rename-3")?;
        rt.frame(0.);
        click(&mut rt, "access-name")?;
        rt.paste("Pocket");
        click(&mut rt, "access-name-save")?;
        pump_until(&mut rt, |s| s.devices.ready())?;
        let all = omarchycode_remote::clients(&store)?;
        assert!(
            all.iter()
                .any(|c| c.id == 3 && c.name.as_deref() == Some("Pocket"))
        );
        Ok(())
    }
}
