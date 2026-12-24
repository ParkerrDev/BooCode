use crate::{
    Action, Panel, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, brand, button, named, primary, scroll, small},
    limits::groups::{add_label, title},
    settings::Page,
    threads::Tone,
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
    pub next_usage: Option<std::time::Instant>,
    pub usage_pending: bool,
    creating: Option<&'static str>,
    pub known: BTreeMap<String, Result<Status, String>>,
    /// The ChatGPT website was asked whether someone is signed in.
    asked_web: Option<std::time::Instant>,
    pub selected: Option<String>,
    pending: Option<(Profile, Request, Arc<AtomicBool>)>,
    confirm: bool,
    removing: bool,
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
    /// Ask before an added account goes, then take it off this computer.
    AskRemove,
    Remove,
    Copy,
    Back,
    Continue,
}
pub struct Response(pub Profile, pub Result<Status, String>);

fn account_title(command: &str) -> &str {
    title(command).unwrap_or(command)
}

impl Accounts {
    pub fn stop(&mut self) {
        if let Some((_, _, flag)) = self.pending.take() {
            flag.store(true, Ordering::Release);
        }
        self.confirm = false;
        self.removing = false;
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

    /// Start over after the list of accounts changed.
    pub fn forget(&mut self) {
        self.reset();
        self.known.clear();
        self.asked_web = None;
    }

    /// Keep what a quiet check found, unless something newer is known.
    pub fn learned(&mut self, name: String, status: Option<Status>) {
        if let Some(status) = status {
            self.known.entry(name).or_insert(Ok(status));
        }
    }

    pub fn label(&self, profile: &Profile) -> String {
        let name = profile.name.as_str();
        if let Some(op) = self.pending(name) {
            return match op {
                Request::SignIn if profile.terminal_login().is_some() => {
                    "Finish signing in in the terminal that opened. This page updates when it closes."
                }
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
            Some(Ok(Status::Connected(identity))) if profile.command == "opencode" => {
                identity.clone()
            }
            Some(Ok(Status::Connected(identity))) => format!("Signed in · {identity}"),
            Some(Err(message)) => message.clone(),
            None => "Check account".into(),
        }
    }
}

impl Studio {
    /// Ask once, quietly, whether the ChatGPT website is signed in. Without
    /// this a new conversation could start on it and only then find out.
    pub fn check_web_chat(&mut self) {
        let profile = self.data.profiles.iter().find(|p| p.web_chat()).cloned();
        let (Some(profile), Some(worker)) = (profile, &self.worker) else {
            return;
        };
        if self.accounts.asked_web.is_some() || self.accounts.known.contains_key(&profile.name) {
            return;
        }
        let asked = worker
            .task(move |_| {
                let asked = profile.account(Request::Status, &AtomicBool::new(false), |_| {});
                crate::Event::Access(profile.name, asked.ok())
            })
            .is_ok();
        self.accounts.asked_web = asked.then(std::time::Instant::now);
    }

    /// A button under an error that says nobody is signed in.
    pub fn sign_in_again(&self, account: &str, message: &omarchycode::Message) -> Option<El> {
        let connected = matches!(
            self.accounts.known.get(account),
            Some(Ok(Status::Connected(_)))
        );
        if message.role != "error"
            || connected
            || !omarchycode::fallback::signed_out(&message.body)
            || !self.data.profiles.iter().any(|p| p.name == account)
        {
            return None;
        }
        let go = Action::Limits(crate::limits::Input::SignIn(account.to_owned()));
        let key = format!("sign-in-{}", message.id);
        Some(row().child(primary(key, "Sign in", self.data.colors, go)))
    }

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
                self.suggested_name(account_title(provider))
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
            Input::AskRemove => self.accounts.removing = true,
            Input::Remove => {
                if let Some(name) = self.accounts.selected.clone() {
                    self.accounts.reset();
                    self.write(crate::Change::RemoveAccount(name));
                }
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
            Input::Cancel if self.accounts.removing => self.accounts.removing = false,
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
                text("Welcome to BooCode")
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
        if self.panel == Some(Panel::Welcome) {
            let ready = |p: &&Profile| {
                omarchycode::MULTI_ACCOUNT.contains(&p.command.as_str())
                    && self
                        .data
                        .overview
                        .providers
                        .iter()
                        .any(|v| v.name == p.name)
            };
            for p in self.data.profiles.iter().filter(ready).take(64) {
                list = list.child(self.agent_row(p));
            }
            return list;
        }
        for family in self.families(|p| omarchycode::MULTI_ACCOUNT.contains(&p.command.as_str())) {
            let link = (family.pool == "codex").then(|| {
                small(
                    "link-codex",
                    "Link T3 Codex accounts",
                    Icon::People,
                    c,
                    Action::Account(Input::Import),
                )
            });
            list = list.child(self.family_card(&family, link, |p| self.account_line(p)));
        }
        list
    }

    /// Whether an account can be used: signed in, signed out, or not known yet.
    fn account_dot(&self, p: &Profile) -> El {
        let c = self.data.colors;
        let ink = match self.accounts.known.get(&p.name) {
            Some(Ok(Status::Connected(_))) => Tone::Success.ink(c),
            Some(Ok(Status::SignedOut) | Err(_)) => Tone::Warning.ink(c),
            None => c.muted.alpha(0.5),
        };
        el().w(6.).h(6.).radius(3.).shrink_by(0.).fill(ink)
    }

    /// One account: its name, and one word where something is needed.
    fn account_line(&self, p: &Profile) -> El {
        let c = self.data.colors;
        let word = match self.accounts.known.get(&p.name) {
            _ if self.accounts.pending(&p.name).is_some() => "Checking",
            Some(Ok(Status::SignedOut)) => "Signed out",
            Some(Err(_)) => "Needs a look",
            _ => "",
        };
        button(
            format!("account-{}", p.name),
            format!("Manage {}", p.name),
            c,
            Action::Account(Input::Open(p.name.clone())),
        )
        .h(40.)
        .px(14.)
        .gap(10.)
        .radius(0.)
        .help(self.accounts.label(p))
        .child(
            row()
                .w(18.)
                .center()
                .shrink_by(0.)
                .child(self.account_dot(p)),
        )
        .child(
            text(p.name.clone())
                .font(LABEL)
                .color(c.text)
                .grow(1.)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
        .child(text(word).font(CAPTION).color(c.muted))
        .child(Icon::Chevron.draw(14., c.muted))
    }

    pub fn add_accounts(&self) -> El {
        let c = self.data.colors;
        let mut controls = row().wrap().center_y().gap(10.);
        // Only what runs on this computer: an account needs its command line.
        let found = |command: &str| self.data.profiles.iter().any(|p| p.command == command);
        for command in omarchycode::MULTI_ACCOUNT
            .into_iter()
            .filter(|command| matches!(*command, "codex" | "claude") || found(command))
        {
            controls = controls.child(
                named(
                    format!("new-{command}"),
                    add_label(command),
                    Icon::Add,
                    c,
                    Action::Account(Input::New(command)),
                )
                .fill(c.rail),
            );
        }
        controls
    }

    fn account_form(&self, list: El, provider: &str) -> El {
        let c = self.data.colors;
        let provider = account_title(provider);
        list.child(row().center_y().gap(10.)
            .child(self.provider_mark(provider, 23.))
            .child(text(format!("New {provider} account")).font(TITLE).color(c.text)))
            .child(text("Choose a name for the model picker. BooCode will create a separate account folder on this device.")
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
        .radius(c.soft(12.))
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
                    text(self.accounts.label(p))
                        .font(CAPTION)
                        .color(c.muted)
                        .truncate(),
                ),
        )
        .child(Icon::Chevron.draw(16., c.muted))
    }
    /// What happens next, under the account's state.
    fn account_hint(&self, p: &Profile) -> Option<El> {
        let connected = matches!(
            self.accounts.known.get(&p.name),
            Some(Ok(Status::Connected(_)))
        );
        let words = if self.accounts.removing {
            "Its sign-in on this device goes with it. Threads that ran on it stay."
        } else if self.accounts.pending(&p.name).is_some() || self.accounts.confirm || connected {
            return None;
        } else if p.terminal_login().is_some() {
            "A terminal will open with the provider’s own sign-in. Return here when it is done."
        } else {
            "Your browser will open the provider’s sign-in page. Return here after authorization."
        };
        let c = self.data.colors;
        Some(text(words).font(LABEL).color(c.muted).wrap())
    }

    fn account_view(&self, list: El, p: &Profile) -> El {
        let c = self.data.colors;
        let label = if self.accounts.removing {
            format!("Remove {} from this device?", p.name)
        } else if self.accounts.confirm {
            format!(
                "Sign out of {} on this device? Other apps using this CLI account will also be signed out.",
                p.name
            )
        } else {
            self.accounts.label(p)
        };
        let scope = p.home.as_ref().map_or_else(
            || "Default CLI account".into(),
            |d| format!("Account folder   {}", d.display()),
        );
        let mut detail = col()
            .gap(15.)
            .padding(19.)
            .radius(c.soft(14.))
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
        detail = detail.children(self.account_hint(p));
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
        if self.accounts.removing {
            let go = Action::Account(Input::Remove);
            return actions
                .child(primary("confirm-remove", "Remove account", c, go))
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
        let first = if signed_in && p.command == "opencode" {
            // It holds a list of connections, each added the same way.
            named(
                "add-connection",
                "Add a connection",
                Icon::Add,
                c,
                command(Request::SignIn),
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
        actions = actions.child(named(
            "account-recheck",
            "Check again",
            Icon::Refresh,
            c,
            command(Request::Status),
        ));
        if self.removable(p) {
            actions = actions.child(named(
                "remove-account",
                "Remove account",
                Icon::Trash,
                c,
                Action::Account(Input::AskRemove),
            ));
        }
        actions
    }

    /// Whether this app made the account's login folder, so it may delete it.
    fn removable(&self, p: &Profile) -> bool {
        let root = self
            .store
            .as_ref()
            .and_then(|s| s.directory().canonicalize().ok());
        p.home.as_ref().is_some_and(|h| {
            h.parent() == root.as_deref()
                && h.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("account-"))
        })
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
        if self.worker.is_none()
            || !self.library_ui.interactive
            || self.accounts.usage_pending
            || self.pending.quit
        {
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
        // The lists on this computer, for models that are new since.
        self.read_catalog();
        let linked: Vec<_> = self
            .data
            .profiles
            .iter()
            .filter(|p| {
                let read = |item: &omarchycode::UsageAccount| {
                    item.name == p.name && item.added && item.signed_in
                };
                p.usage_file.is_some()
                    && self.data.usage.iter().chain(&self.data.accounts).any(read)
            })
            .take(64)
            .map(|p| (p.name.clone(), p.command == "codex"))
            .collect();
        if linked.is_empty() {
            return;
        }
        let Some(worker) = self.worker.as_ref() else {
            return;
        };
        self.accounts.usage_pending = worker
            .task(move |store| {
                for (name, codex) in linked {
                    if codex {
                        let _result = store.refresh_codex_usage(&name);
                    } else {
                        let _result = store.refresh_account_usage(&name);
                    }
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
