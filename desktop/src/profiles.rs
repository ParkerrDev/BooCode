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
    pub from_settings: bool,
    /// The optional account and usage fields are open.
    pub more: bool,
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
            more: profile.home.is_some()
                || profile.usage_file.is_some()
                || profile.usage_account.is_some(),
            home: path(&profile.home),
            usage: path(&profile.usage_file),
            account: TextEdit::new(profile.usage_account.clone().unwrap_or_default()),
            previous: Some(profile),
            from_settings: self.profile_form.from_settings,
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

    pub fn tested_profile(&mut self, profile: &Profile) {
        self.panel = Some(Panel::AddProfile);
        self.note = Some(if &self.profile_from_form() == profile {
            format!("{} returned a reply. No settings were saved.", profile.name)
        } else {
            "The form changed during the test. Run it again.".into()
        });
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
        let current = self.data.default_provider();
        let top = row()
            .gap(12.)
            .center_y()
            .child(
                text("Select the default for new threads.")
                    .font(LABEL)
                    .color(c.muted)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .wrap(),
            )
            .child(
                named(
                    "add",
                    "Add provider",
                    Icon::Add,
                    c,
                    Action::Show(Panel::AddProfile),
                )
                .fill(c.tint),
            );
        list = list.child(top);
        for p in self.data.profiles.iter().take(64) {
            let active = self
                .data
                .overview
                .providers
                .iter()
                .any(|v| v.name == p.name);
            list = list.child(self.account_row(p, active, p.name == current));
        }
        list
    }

    fn account_row(&self, p: &Profile, active: bool, selected: bool) -> El {
        let c = self.data.colors;
        let name = &p.name;
        let setting = omarchycode::Settings {
            provider: Some(name.clone()),
            ..self.data.settings.clone()
        };
        let label = if active { "Disable" } else { "Enable" };
        let caption = self.account_caption(p, active, selected);
        let main = button(
            format!("default-{name}"),
            format!("Make {name} the default"),
            c,
            Action::Preferences(setting),
        )
        .disabled(!active)
        .h(59.)
        .grow(1.)
        .shrink()
        .min_w(0.)
        .gap(13.)
        .child(self.provider_mark(name, 24.))
        .child(caption);
        let mut line = row()
            .center_y()
            .gap(5.)
            .padding(6.)
            .radius(12.)
            .fill(c.rail)
            .child(main);
        if matches!(p.command.as_str(), "claude" | "codex" | "opencode") {
            line = line.child(self.login_link(p));
        }
        line.child(small(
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
            .help(if active {
                "Disable provider"
            } else {
                "Enable provider"
            })
            .child(crate::settings::switch(c, active)),
        )
    }

    fn login_link(&self, p: &Profile) -> El {
        let c = self.data.colors;
        let label = match self.accounts.known.get(&p.name) {
            Some(Ok(omarchycode::AccountStatus::Connected(_))) if p.command == "opencode" => {
                "Connections"
            }
            Some(Ok(omarchycode::AccountStatus::Connected(_))) => "Signed in",
            Some(Ok(omarchycode::AccountStatus::SignedOut)) => "Sign in",
            _ => "Account",
        };
        button(
            format!("login-{}", p.name),
            label,
            c,
            Action::Account(crate::accounts::Input::Open(p.name.clone())),
        )
        .fill(c.text.alpha(0.055))
        .child(text(label).font(LABEL).color(c.text))
    }

    fn account_caption(&self, p: &Profile, active: bool, selected: bool) -> El {
        let c = self.data.colors;
        let name = &p.name;
        let mut caption = row().center_y().gap(7.).child(
            text(name.clone())
                .font(TITLE)
                .color(if active { c.text } else { c.muted })
                .shrink()
                .min_w(0.)
                .truncate(),
        );
        if selected {
            caption = caption.child(Icon::Check.draw(15., c.signal)).child(
                text("Default")
                    .font(crate::controls::CAPTION)
                    .color(c.signal),
            );
        }
        let command = if active {
            p.command.clone()
        } else {
            "Disabled".to_string()
        };
        rune::col()
            .gap(4.)
            .min_w(0.)
            .grow(1.)
            .shrink()
            .child(caption)
            .child(
                text(command)
                    .font(crate::controls::CAPTION)
                    .color(c.muted)
                    .truncate(),
            )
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
            list = list.child(
                row()
                    .gap(9.)
                    .center_y()
                    .child(self.provider_mark(&p.name, 24.))
                    .child(text(p.name.clone()).font(TITLE).color(c.text)),
            );
            "Save changes"
        } else {
            list = list
                .child(self.add_accounts())
                .child(self.template_buttons())
                .child(self.form_label("Custom provider"))
                .child(row().child(self.field("Name", true)));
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
        crate::panels::with_footer(
            self.profile_fields(list)
                .child(text(hint).wrap().font(LABEL).color(c.muted)),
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

    fn form_label(&self, name: &str) -> El {
        text(name).font(LABEL).color(self.data.colors.text)
    }

    fn profile_fields(&self, list: El) -> El {
        let c = self.data.colors;
        let open = self.profile_form.more;
        let list = list
            .child(self.form_label("Command"))
            .child(row().child(self.field("Executable name or absolute path", false)))
            .child(self.form_label("Arguments"))
            .child(self.editor(Panel::AddProfile))
            .child(
                button(
                    "profile-more",
                    "Account folder and usage",
                    c,
                    Action::ProfileOptions,
                )
                .help(if open {
                    "Hide the optional fields"
                } else {
                    "Show the optional fields"
                })
                .gap(6.)
                .child(if open { Icon::Down } else { Icon::Chevron }.draw(14., c.muted))
                .child(
                    text("Account folder and usage (optional)")
                        .font(LABEL)
                        .color(c.text),
                ),
            );
        if !open {
            return list;
        }
        list.child(self.form_label("Account folder"))
            .child(self.profile_field(
                "home",
                "Account folder for Codex, Claude or Grok (optional)",
                |f| &mut f.home,
                &self.profile_form.home,
            ))
            .child(self.form_label("Usage and resets"))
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
    }
}

const PROVIDERS: [(&str, &str, &str); 5] = [
    ("OpenCode", "opencode", "run"),
    ("Grok", "grok", "--prompt-file\n/dev/stdin"),
    ("Antigravity", "agy", "--disable-slash-commands"),
    ("Pi", "pi", "--print\n--no-session"),
    ("Hermes", "hermes", "--oneshot\n--query-file\n-"),
];

impl Studio {
    pub fn suggested_name(&self, provider: &str) -> String {
        (1..=65)
            .map(|n| {
                if n == 1 {
                    provider.to_owned()
                } else {
                    format!("{provider} {n}")
                }
            })
            .find(|name| {
                !self
                    .data
                    .profiles
                    .iter()
                    .any(|p| p.name.eq_ignore_ascii_case(name))
            })
            .unwrap_or_else(|| provider.to_owned())
    }

    pub fn provider_template(&mut self, index: usize, tx: &mut Tx) {
        if self.panel != Some(Panel::AddProfile) || self.profile_form.previous.is_some() {
            return;
        }
        let Some(&(label, cmd, args)) = PROVIDERS.get(index) else {
            return;
        };
        self.name = TextEdit::new(self.suggested_name(label));
        self.field = TextEdit::new(cmd);
        self.editing = TextEdit::new(args);
        tx.focus("name", false);
    }

    fn template_buttons(&self) -> El {
        let c = self.data.colors;
        let mut list = row().center_y().gap(5.).flex_wrap();
        for (i, (label, cmd, _)) in PROVIDERS.iter().enumerate() {
            let tab = button(format!("template-{cmd}"), *label, c, Action::Template(i))
                .help(format!("Fill in the {label} command for an installed CLI"))
                .child(self.provider_mark(label, 16.))
                .child(text(*label).font(LABEL).color(c.text));
            list = list.child(if self.field.text == *cmd {
                tab.fill(c.tint)
            } else {
                tab.fill(c.rail)
            });
        }
        list
    }
}
