use crate::{
    Action, Panel, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, brand, button, named, primary, scroll},
    settings::Page,
};
use omarchycode::{AccountRequest as Request, AccountStatus as Status, Profile};
use rune::{El, TextStyle, Tx, col, el, row, text};
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Default)]
pub struct Accounts {
    next_usage: Option<std::time::Instant>,
    usage_pending: bool,
    creating: Option<&'static str>,
    pub known: BTreeMap<String, Result<Status, String>>,
    pub selected: Option<String>,
    pending: Option<(Profile, Request, Arc<AtomicBool>)>,
    confirm: bool,
    challenge: Option<omarchycode::Challenge>,
    pub limits: crate::limits::State,
    pub statistics: crate::statistics::State,
}

#[derive(Clone)]
pub enum Input {
    New(&'static str),
    Import,
    Create,
    Open(String),
    SignIn(String),
    Run(Request),
    Cancel,
    Confirm,
    Reopen,
    OpenCodeLogin,
    Copy,
    Back,
    Continue,
}
pub struct Response(pub Profile, pub Result<Status, String>);

impl Accounts {
    pub fn stop(&mut self) {
        if let Some((_, _, flag)) = self.pending.take() {
            flag.store(true, Ordering::Release);
        }
        self.confirm = false;
        self.challenge = None;
    }

    pub fn reset(&mut self) {
        self.stop();
        self.selected = None;
        self.creating = None;
    }

    fn pending(&self, name: &str) -> Option<Request> {
        self.pending
            .as_ref()
            .filter(|(p, _, _)| p.name == name)
            .map(|(_, op, _)| *op)
    }

    pub fn label(&self, name: &str) -> String {
        if let Some(op) = self.pending(name) {
            return match op {
                Request::Status => "Checking account…",
                Request::Device => "Enter the code on the provider’s device sign-in page.",
                Request::SignIn => {
                    "Complete sign-in in your browser. This window updates automatically."
                }
                Request::SignOut => "Signing out…",
            }
            .into();
        }
        match self.known.get(name) {
            Some(Ok(Status::SignedOut)) => "Signed out".into(),
            Some(Ok(Status::Connected(identity))) if name == "OpenCode" => identity.clone(),
            Some(Ok(Status::Connected(identity))) => format!("Signed in · {identity}"),
            Some(Err(message)) => message.clone(),
            None => "Check account".into(),
        }
    }
}

impl Studio {
    pub fn created_account(&mut self, profile: Profile) {
        self.panel = Some(Panel::Settings);
        self.set_section(Page::Accounts);
        self.accounts.selected = Some(profile.name.clone());
        if !self.data.profiles.contains(&profile) {
            self.data.profiles.push(profile);
        }
        self.auth_request(Request::SignIn);
    }

    pub fn create_account(&mut self) {
        let Some(provider) = self.accounts.creating else {
            return;
        };
        if !self.pending.write {
            let name = if self.name.text.trim().is_empty() {
                self.suggested_name(provider)
            } else {
                self.name.text.clone()
            };
            self.write(crate::Change::NewAccount(provider, name));
        }
    }

    pub fn account_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Import => {
                self.set_section(Page::Accounts);
                self.write(crate::Change::ImportCodex);
            }
            Input::New(provider) => {
                self.panel = Some(Panel::Settings);
                self.set_section(Page::Accounts);
                self.accounts.creating = Some(provider);
                self.name.clear();
                tx.focus("name", false);
            }
            Input::Create => self.create_account(),
            Input::Open(name) => {
                self.accounts.reset();
                if self.panel != Some(Panel::Welcome) {
                    self.show(Panel::Settings, tx);
                    self.set_section(Page::Accounts);
                }
                self.accounts.selected = Some(name);
                self.auth_request(Request::Status);
            }
            Input::SignIn(name) => {
                self.accounts.reset();
                self.show(Panel::Settings, tx);
                self.set_section(Page::Accounts);
                self.accounts.selected = Some(name);
                self.auth_request(Request::SignIn);
            }
            Input::Reopen => self.open_login_link(tx),
            Input::OpenCodeLogin => {
                tx.copy("opencode auth login".to_owned());
                self.note = Some("Copied. Run the command in a terminal, then check again.".into());
            }
            Input::Copy => {
                if let Some(v) = &self.accounts.challenge {
                    tx.copy(v.code.clone().unwrap_or_else(|| v.url.clone()));
                    self.note = Some(
                        if v.code.is_some() {
                            "Device code copied"
                        } else {
                            "Sign-in link copied"
                        }
                        .into(),
                    );
                }
            }
            Input::Back => self.accounts.reset(),
            Input::Cancel => {
                self.accounts.stop();
                self.auth_request(Request::Status);
            }
            Input::Confirm => self.accounts.confirm = true,
            Input::Run(op) => self.auth_request(op),
            Input::Continue => self.complete_setup(),
        }
    }

    fn complete_setup(&mut self) {
        if let Some(name) = self.accounts.selected.clone()
            && matches!(
                self.accounts.known.get(&name),
                Some(Ok(Status::Connected(_)))
            )
            && self.data.overview.providers.iter().any(|p| p.name == name)
        {
            self.accounts.reset();
            self.write(crate::Change::Welcome(omarchycode::Settings {
                provider: Some(name),
                ..self.data.settings.clone()
            }));
        }
    }

    fn auth_request(&mut self, op: Request) {
        let Some(worker) = &self.worker else { return };
        let Some(profile) = self
            .data
            .profiles
            .iter()
            .find(|p| Some(&p.name) == self.accounts.selected.as_ref())
            .cloned()
        else {
            return;
        };
        if self.accounts.pending.is_some() || op == Request::SignOut && !self.accounts.confirm {
            return;
        }
        self.accounts.confirm = false;
        let flag = Arc::new(AtomicBool::new(false));
        self.accounts.pending = Some((profile.clone(), op, flag.clone()));
        let job = worker.authenticate(profile, op, flag);
        if let Err(e) = job {
            self.accounts.stop();
            self.note = Some(e.to_string());
        }
    }

    pub fn account_result(&mut self, flag: &Arc<AtomicBool>, Response(profile, result): Response) {
        let Some((_, op, id)) = &self.accounts.pending else {
            return;
        };
        if !Arc::ptr_eq(flag, id) {
            return;
        }
        let changed = *op != Request::Status && result.is_ok();
        self.accounts.pending = None;
        self.accounts.challenge = None;
        if self.data.profiles.contains(&profile) {
            if changed {
                self.accounts.next_usage = None;
                self.selector.available.remove(&profile.name);
                self.read_catalog();
            }
            self.accounts.known.insert(profile.name, result);
            self.refresh_presets();
        }
    }

    pub fn welcome_header(&self, frame: crate::frame::Frame) -> El {
        let c = self.data.colors;
        frame
            .band(row())
            .key("welcome-header")
            .h(crate::frame::HEIGHT)
            .pl(14. + frame.leading)
            .pr(14. + frame.trailing)
            .center_y()
            .justify_end()
            .child(
                button("skip-setup", "Continue locally", c, Action::Dismiss)
                    .child(text("Continue locally").font(LABEL).color(c.muted)),
            )
    }

    pub fn onboarding(&self) -> El {
        let c = self.data.colors;
        let heading = col()
            .center_y()
            .gap(13.)
            .child(brand(48., None))
            .child(
                text("Welcome to P3 Code")
                    .font(TextStyle::new(26., 620.))
                    .color(c.text),
            )
            .child(
                text("Bring your projects over or connect an agent.")
                    .font(BODY)
                    .color(c.muted)
                    .wrap(),
            );
        let card = col()
            .max_w(520.)
            .w_full()
            .gap(24.)
            .padding(24.)
            .child(heading)
            .child(
                named(
                    "bring-history",
                    "Import projects and history",
                    Icon::Folder,
                    c,
                    Action::Show(Panel::Import),
                )
                .fill(c.tint)
                .h(44.),
            )
            .child(named(
                "pair-device",
                "Pair a device with QR",
                Icon::Devices,
                c,
                Action::Library(crate::library::Input::Devices),
            ))
            .child(self.accounts_view(col().gap(10.)));
        scroll("welcome")
            .center_y()
            .child(el().grow(1.))
            .child(card)
            .child(el().grow(1.))
    }

    pub fn accounts_view(&self, mut list: El) -> El {
        let c = self.data.colors;
        if let Some(provider) = self.accounts.creating {
            return self.account_form(list, provider);
        }
        if let Some(p) = self
            .data
            .profiles
            .iter()
            .find(|p| Some(&p.name) == self.accounts.selected.as_ref())
        {
            return self.account_view(list, p);
        }
        let welcome = self.panel == Some(Panel::Welcome);
        if !welcome {
            list = list.child(
                text("Accounts stay with the provider’s CLI on this device.")
                    .font(BODY)
                    .color(c.muted)
                    .wrap(),
            );
        }
        for p in self
            .data
            .profiles
            .iter()
            .filter(|p| matches!(p.command.as_str(), "codex" | "claude" | "opencode"))
            .take(64)
        {
            if welcome
                && !self
                    .data
                    .overview
                    .providers
                    .iter()
                    .any(|v| v.name == p.name)
            {
                continue;
            }
            list = list.child(self.agent_row(p));
        }
        if !welcome {
            list = list.child(self.add_accounts());
        }
        list
    }

    pub fn add_accounts(&self) -> El {
        let c = self.data.colors;
        let mut controls = row().wrap().center_y().gap(10.);
        for (provider, label) in [("Codex", "Add Codex"), ("Claude", "Add Claude")] {
            controls = controls.child(
                named(
                    format!("new-{provider}"),
                    label,
                    Icon::Add,
                    c,
                    Action::Account(Input::New(provider)),
                )
                .fill(c.rail),
            );
        }
        controls = controls.child(named(
            "link-codex",
            "Link T3 Codex accounts",
            Icon::People,
            c,
            Action::Account(Input::Import),
        ));
        if self.panel == Some(Panel::AddProfile) {
            return controls;
        }
        controls.child(named(
            "manage-providers",
            "Manage providers",
            Icon::Sliders,
            c,
            Action::Section(Page::Providers),
        ))
    }

    fn account_form(&self, list: El, provider: &str) -> El {
        let c = self.data.colors;
        list.child(row().center_y().gap(10.)
            .child(self.provider_mark(provider, 23.))
            .child(text(format!("New {provider} account")).font(TITLE).color(c.text)))
            .child(text("Choose a name for the model picker. P3 Code will create a separate account folder on this device.")
                .font(BODY).color(c.muted).wrap())
            .child(row().child(self.field(&self.suggested_name(provider), true)))
            .child(row().center_y().gap(10.)
                .child(primary("create-account", "Create and sign in", c, Action::Account(Input::Create))
                    .disabled(self.pending.write))
                .child(named("cancel-account", "Cancel", Icon::X, c, Action::Account(Input::Back))))
    }

    fn agent_row(&self, p: &Profile) -> El {
        let c = self.data.colors;
        button(
            format!("account-{}", p.name),
            format!("Manage {}", p.name),
            c,
            Action::Account(Input::Open(p.name.clone())),
        )
        .h(66.)
        .px(16.)
        .gap(14.)
        .radius(12.)
        .border(1., c.line)
        .fill(c.rail)
        .child(self.provider_mark(&p.name, 24.))
        .child(
            col()
                .gap(4.)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .child(text(p.name.clone()).font(TITLE).color(c.text).truncate())
                .child(
                    text(self.accounts.label(&p.name))
                        .font(CAPTION)
                        .color(c.muted)
                        .truncate(),
                ),
        )
        .child(Icon::Chevron.draw(16., c.muted))
    }
    fn account_view(&self, list: El, p: &Profile) -> El {
        let c = self.data.colors;
        let label = if self.accounts.confirm {
            format!(
                "Sign out of {} on this device? Other apps using this CLI account will also be signed out.",
                p.name
            )
        } else {
            self.accounts.label(&p.name)
        };
        let scope = p.home.as_ref().map_or_else(
            || "Default CLI account".into(),
            |d| format!("Account folder   {}", d.display()),
        );
        let mut detail = col()
            .gap(15.)
            .padding(19.)
            .radius(14.)
            .fill(c.rail)
            .border(1., c.line)
            .child(
                row()
                    .center_y()
                    .gap(12.)
                    .child(self.provider_mark(&p.name, 24.))
                    .child(
                        text(p.name.clone())
                            .font(TextStyle::new(18., 610.))
                            .color(c.text)
                            .truncate(),
                    ),
            )
            .child(text(scope).font(CAPTION).color(c.muted).wrap())
            .child(text(label).font(BODY).color(c.text).wrap());
        if p.command == "opencode" {
            detail=detail.child(text("Connections are stored by OpenCode. Run opencode auth login in a terminal to add one, then check again.").font(LABEL).color(c.muted).wrap());
        } else if self.accounts.pending(&p.name).is_none()
            && !self.accounts.confirm
            && !matches!(
                self.accounts.known.get(&p.name),
                Some(Ok(Status::Connected(_)))
            )
        {
            detail=detail.child(text("Your browser will open the provider’s sign-in page. Return here after authorization.").font(LABEL).color(c.muted).wrap());
        }
        list.child(named(
            "accounts-back",
            "All accounts",
            Icon::Back,
            c,
            Action::Account(Input::Back),
        ))
        .child(detail.child(self.account_controls(p)))
    }

    fn account_controls(&self, p: &Profile) -> El {
        let name = p.name.as_str();
        let c = self.data.colors;
        let actions = row().gap(8.).center_y().wrap();
        let command = |op| Action::Account(Input::Run(op));
        let cancel = named(
            "cancel-login",
            "Cancel",
            Icon::X,
            c,
            Action::Account(Input::Cancel),
        );
        if self.accounts.pending(name).is_some() {
            return self.login_progress(actions, cancel);
        }
        if self.accounts.confirm {
            return actions
                .child(primary(
                    "confirm-logout",
                    "Sign out",
                    c,
                    command(Request::SignOut),
                ))
                .child(cancel);
        }
        let signed_in = matches!(
            self.accounts.known.get(name),
            Some(Ok(Status::Connected(_)))
        );
        if signed_in && self.panel == Some(Panel::Welcome) {
            return actions.child(primary(
                "ready",
                "Use this agent",
                c,
                Action::Account(Input::Continue),
            ));
        }
        self.sign_in_controls(actions, p, signed_in)
    }
    fn sign_in_controls(&self, actions: El, p: &Profile, signed_in: bool) -> El {
        let c = self.data.colors;
        let command = |op| Action::Account(Input::Run(op));
        let first = if p.command == "opencode" {
            named(
                "copy-opencode-login",
                "Copy login command",
                Icon::Copy,
                c,
                Action::Account(Input::OpenCodeLogin),
            )
        } else if signed_in {
            named(
                "sign-out",
                "Sign out",
                Icon::Back,
                c,
                Action::Account(Input::Confirm),
            )
        } else {
            primary("sign-in", "Sign in", c, command(Request::SignIn))
        };
        let mut actions = actions.child(first);
        if !signed_in && p.command == "codex" {
            actions = actions.child(
                button(
                    "device-code",
                    "Use a device code",
                    c,
                    command(Request::Device),
                )
                .child(text("Device code").font(LABEL).color(c.text)),
            );
        }
        actions.child(named(
            "account-recheck",
            "Check again",
            Icon::Refresh,
            c,
            command(Request::Status),
        ))
    }
}

impl Studio {
    pub fn handle_challenge(
        &mut self,
        flag: &Arc<AtomicBool>,
        challenge: omarchycode::Challenge,
        tx: &mut Tx,
    ) {
        if self
            .accounts
            .pending
            .as_ref()
            .is_some_and(|(_, _, id)| Arc::ptr_eq(flag, id))
        {
            let auto = challenge.code.is_none();
            self.accounts.challenge = Some(challenge);
            if auto {
                self.open_login_link(tx);
            }
        }
    }

    fn open_login_link(&mut self, tx: &mut Tx) {
        if let Some(v) = &self.accounts.challenge
            && tx.open_url_redacted(&v.url).is_err()
        {
            self.note = Some("Could not open the browser. Copy the sign-in link instead.".into());
        }
    }

    fn login_progress(&self, bar: El, cancel: El) -> El {
        let c = self.data.colors;
        let Some(v) = &self.accounts.challenge else {
            return bar.child(cancel);
        };
        let label = if v.code.is_some() {
            "Copy code"
        } else {
            "Copy link"
        };
        let mut steps = col().gap(12.);
        if let Some(code) = &v.code {
            steps = steps.child(
                text(code.clone())
                    .font(TextStyle::new(22., 620.).mono())
                    .color(c.text)
                    .wrap(),
            );
        }
        steps.child(
            bar.wrap()
                .child(primary(
                    "reopen-login",
                    "Open browser",
                    c,
                    Action::Account(Input::Reopen),
                ))
                .child(named(
                    "copy-login",
                    label,
                    Icon::Copy,
                    c,
                    Action::Account(Input::Copy),
                ))
                .child(cancel),
        )
    }
}

impl Studio {
    pub fn refresh_limits(&mut self, tx: &mut Tx) {
        use std::time::{Duration, Instant};
        let Some(worker) = self.worker.as_ref() else {
            return;
        };
        if !self.library_ui.interactive || self.accounts.usage_pending || self.pending.quit {
            return;
        }
        if let Some(next) = self.accounts.next_usage
            && next > Instant::now()
        {
            tx.wake_after(next.saturating_duration_since(Instant::now()));
            return;
        }
        let interval = Duration::from_secs(300);
        self.accounts.next_usage = Instant::now().checked_add(interval);
        tx.wake_after(interval);
        let linked: Vec<_> = self
            .data
            .profiles
            .iter()
            .filter(|p| {
                p.command == "codex"
                    && p.home.is_some()
                    && p.usage_file.is_some()
                    && self
                        .data
                        .usage
                        .iter()
                        .any(|item| item.name == p.name && item.signed_in)
            })
            .take(64)
            .map(|p| p.name.clone())
            .collect();
        if linked.is_empty() {
            return;
        }
        self.accounts.usage_pending = worker
            .task(move |store| {
                for name in linked {
                    let _result = store.refresh_codex_usage(&name);
                }
                crate::Event::Usage
            })
            .is_ok();
    }

    pub fn received_usage(&mut self) {
        self.accounts.usage_pending = false;
        self.refresh();
    }
    pub fn linked_accounts(&mut self, names: &[String]) {
        self.panel = Some(Panel::Settings);
        self.set_section(Page::Accounts);
        self.note = Some(format!("Linked {}", names.join(" · ")));
        self.accounts.next_usage = None;
    }
}
