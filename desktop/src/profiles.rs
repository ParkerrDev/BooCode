use crate::{
    Action, Change, Panel, Studio,
    controls::{BODY, Icon, LABEL, TITLE, button, named, primary, scroll, small},
};
use omarchycode::Profile;
use rune::{El, TextEdit, Tx, row, text, text_input};
use std::path::PathBuf;

#[derive(Default)]
pub struct Form {
    previous: Option<Profile>,
    home: TextEdit,
    usage: TextEdit,
    account: TextEdit,
}

#[derive(Clone, Debug)]
pub struct Update {
    pub previous: Option<Profile>,
    pub next: Profile,
}

fn optional(edit: &TextEdit) -> Option<PathBuf> {
    let path = edit.text.trim();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

impl Studio {
    pub fn edit_profile(&mut self, name: &str, tx: &mut Tx) {
        let Some(profile) = self.data.profiles.iter().find(|p| p.name == name).cloned() else {
            return;
        };
        if profile
            .args
            .iter()
            .any(|a| a.is_empty() || a.contains(['\n', '\r']))
        {
            self.note = Some("Use providers.json to preserve empty or multiline arguments.".into());
            return;
        }
        self.show(Panel::AddProfile, tx);
        self.name = TextEdit::new(profile.name.clone());
        self.field = TextEdit::new(profile.command.clone());
        self.editing = TextEdit::new(profile.args.join("\n"));
        let path = |v: &Option<PathBuf>| {
            TextEdit::new(
                v.as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
            )
        };
        self.profile_form = Form {
            home: path(&profile.home),
            usage: path(&profile.usage_file),
            account: TextEdit::new(profile.usage_account.clone().unwrap_or_default()),
            previous: Some(profile),
        };
        tx.focus("field", false);
    }

    pub fn profile_from_form(&self) -> Profile {
        let id = self.profile_form.account.text.trim();
        Profile {
            name: self.name.text.trim().into(),
            command: self.field.text.trim().into(),
            args: self
                .editing
                .text
                .lines()
                .take(65)
                .map(str::to_owned)
                .collect(),
            home: optional(&self.profile_form.home),
            usage_file: optional(&self.profile_form.usage),
            usage_account: (!id.is_empty()).then(|| id.to_owned()),
        }
    }

    pub fn save_profile(&mut self) {
        let previous = self.profile_form.previous.clone();
        let next = self.profile_from_form();
        self.write(Change::Profile(Box::new(Update { previous, next })));
    }

    pub fn profile_title(&self) -> &'static str {
        if self.profile_form.previous.is_some() {
            "Edit provider"
        } else {
            "Add provider"
        }
    }

    pub fn manage_profiles(&self, mut list: El) -> El {
        let c = self.data.colors;
        list = list.child(
            row()
                .center_y()
                .child(text("Provider accounts").font(TITLE).color(c.text).grow(1.))
                .child(named(
                    "add",
                    "Add provider",
                    Icon::Add,
                    c,
                    Action::Show(Panel::AddProfile),
                )),
        );
        for p in self.data.profiles.iter().take(64) {
            let name = &p.name;
            let active = self.data.overview.providers.iter().any(|v| v.name == *name);
            let label = if active { "Disable" } else { "Enable" };
            list = list.child(
                row()
                    .center_y()
                    .gap(6.)
                    .px(9.)
                    .child(
                        text(name.clone())
                            .font(LABEL)
                            .color(if active { c.text } else { c.muted })
                            .grow(1.)
                            .shrink()
                            .truncate(),
                    )
                    .child(small(
                        format!("edit-{name}"),
                        "Edit provider",
                        Icon::Edit,
                        c,
                        Action::EditProfile(name.clone()),
                    ))
                    .child(
                        button(
                            format!("toggle-{name}"),
                            format!("{label} {name}"),
                            c,
                            Action::Enabled(name.clone(), !active),
                        )
                        .child(text(label).font(LABEL).color(if active {
                            c.muted
                        } else {
                            c.signal
                        })),
                    ),
            );
        }
        list
    }

    fn profile_field(
        &self,
        key: &'static str,
        label: &'static str,
        edit: fn(&mut Form) -> &mut TextEdit,
        field: &TextEdit,
    ) -> El {
        let c = self.data.colors;
        text_input(field, BODY)
            .key(key)
            .label(label)
            .single_line()
            .color(c.text)
            .placeholder(label, c.muted)
            .px(14.)
            .h(44.)
            .w_full()
            .radius(8.)
            .fill(c.surface)
            .border(1., if field.focused { c.signal } else { c.line })
            .on_edit(move |s: &mut Self| edit(&mut s.profile_form))
    }

    pub fn provider_form(&self) -> El {
        let c = self.data.colors;
        let mut list = scroll("profile-form").gap(12.);
        let label = if let Some(p) = &self.profile_form.previous {
            list = list.child(text(p.name.clone()).font(TITLE).color(c.text));
            "Save changes"
        } else {
            list = list.child(row().child(self.field("Name", true)));
            "Add provider"
        };
        let hint = "The test asks for a short reply in a temporary folder. \
                    It runs with your permissions and may use provider credits. \
                    Keep credentials out of arguments.";
        let test = if self.pending.write {
            "Working…"
        } else {
            "Send test"
        };
        list.child(row().child(self.field("Executable name or absolute path", false)))
            .child(self.editor(Panel::AddProfile))
            .child(self.profile_field(
                "home",
                "Account folder for Codex, Claude or Grok (optional)",
                |f| &mut f.home,
                &self.profile_form.home,
            ))
            .child(self.profile_field(
                "usage",
                "Usage JSON file (optional)",
                |f| &mut f.usage,
                &self.profile_form.usage,
            ))
            .child(self.profile_field(
                "usage-account",
                "Omarchy usage account ID (optional)",
                |f| &mut f.account,
                &self.profile_form.account,
            ))
            .child(text(hint).wrap().font(LABEL).color(c.muted))
            .child(
                row()
                    .justify_end()
                    .gap(10.)
                    .child(named(
                        "test-profile",
                        test,
                        Icon::Send,
                        c,
                        Action::TestProfile,
                    ))
                    .child(primary("save", label, c, Action::Submit)),
            )
    }
}
