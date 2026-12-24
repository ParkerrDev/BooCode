//! Settings, Source control: the GitHub account of the `gh` command. Every
//! step runs `gh` itself, which keeps the token. The app never sees it.
use super::{
    marks::{PASS, Tone, draw},
    page::github_mark,
    parts::{STRONG, danger, filled, ghost, outline, quiet},
};
use crate::{
    Action, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, button, scroll, small},
    theme::Colors,
    worker::Event,
};
use omarchycode::github::forge::{
    Trouble,
    profile::{self, Account, Code, Profile},
};
use rune::{El, TextStyle, Tx, col, el, row, text};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub struct State {
    pub profile: Option<Result<Profile, Trouble>>,
    pub reading: bool,
    /// The code GitHub waits for, once `gh` has one.
    pub code: Option<Code>,
    /// Signing in. Raising the flag ends it.
    pub waiting: Option<Arc<AtomicBool>>,
    pub refused: Option<String>,
    /// The account whose sign-out asks once more.
    pub leaving: Option<String>,
    /// Switching or signing out.
    pub busy: bool,
}

impl State {
    pub fn avatar(&self) -> Option<&str> {
        self.profile.as_ref()?.as_ref().ok()?.avatar.as_deref()
    }

    pub fn stop(&mut self) {
        if let Some(flag) = self.waiting.take() {
            flag.store(true, Ordering::Release);
        }
        self.code = None;
    }
}

#[derive(Clone)]
pub enum Input {
    Read,
    SignIn,
    Cancel,
    CopyCode,
    /// Copy the code and open GitHub's page for it.
    OpenPage,
    Switch(String),
    SignOut(String),
    Keep,
}

pub enum Reply {
    Profile(Result<Profile, Trouble>),
    Code(Arc<AtomicBool>, Code),
    SignedIn(Arc<AtomicBool>, Result<(), Trouble>),
    Changed(Result<(), Trouble>),
}

fn act(input: Input) -> super::Input {
    super::Input::Account(input)
}

impl Studio {
    pub fn read_github_account(&mut self) {
        if self.forge.account.reading {
            return;
        }
        self.forge.account.reading =
            self.forge_task(|_| super::Reply::Account(Reply::Profile(profile::read())));
    }

    pub(super) fn github_account_input(&mut self, input: Input, tx: &mut Tx) {
        let state = &mut self.forge.account;
        if !matches!(input, Input::SignOut(_)) {
            state.leaving = None;
        }
        match input {
            Input::Read => self.read_github_account(),
            Input::SignIn => self.start_github_sign_in(),
            Input::Cancel => state.stop(),
            Input::Keep => (),
            Input::CopyCode => {
                if let Some(code) = &state.code {
                    tx.copy(code.code.clone());
                    self.note = Some("Code copied".into());
                }
            }
            Input::OpenPage => {
                if let Some(code) = &state.code {
                    tx.copy(code.code.clone());
                    if tx.open_url(code.url).is_err() {
                        state.refused = Some(format!("Open {} in a browser.", code.url));
                    }
                }
            }
            Input::Switch(login) => self.change_github_account(move || profile::switch(&login)),
            Input::SignOut(login) => {
                if state.leaving.as_ref() == Some(&login) {
                    state.leaving = None;
                    self.change_github_account(move || profile::sign_out(&login));
                } else {
                    state.leaving = Some(login);
                }
            }
        }
    }

    fn change_github_account(
        &mut self,
        change: impl FnOnce() -> Result<(), Trouble> + Send + 'static,
    ) {
        let state = &mut self.forge.account;
        if state.busy || state.waiting.is_some() {
            return;
        }
        state.refused = None;
        self.forge.account.busy =
            self.forge_task(move |_| super::Reply::Account(Reply::Changed(change())));
    }

    fn start_github_sign_in(&mut self) {
        let state = &mut self.forge.account;
        if state.waiting.is_some() || state.busy {
            return;
        }
        let Some(worker) = self.worker.as_ref().filter(|_| self.library_ui.interactive) else {
            return;
        };
        let flag = Arc::new(AtomicBool::new(false));
        let stop = flag.clone();
        let work = worker.talk(move |send| {
            let event = |reply| Event::Forge(Box::new(super::Reply::Account(reply)));
            let show = |code| send(event(Reply::Code(stop.clone(), code)));
            let done = profile::sign_in(&show, &stop);
            event(Reply::SignedIn(stop.clone(), done))
        });
        state.refused = None;
        match work {
            Ok(()) => state.waiting = Some(flag),
            Err(error) => state.refused = Some(error.to_string()),
        }
    }

    pub(super) fn github_account_reply(&mut self, reply: Reply) {
        let state = &mut self.forge.account;
        let current = |flag: &Arc<AtomicBool>, state: &State| {
            state
                .waiting
                .as_ref()
                .is_some_and(|held| Arc::ptr_eq(held, flag))
        };
        match reply {
            Reply::Profile(profile) => {
                state.reading = false;
                state.profile = Some(profile);
            }
            Reply::Code(flag, code) => {
                if current(&flag, state) {
                    state.code = Some(code);
                }
            }
            Reply::SignedIn(flag, result) => {
                if !current(&flag, state) {
                    return;
                }
                state.stop();
                match result {
                    Ok(()) => self.github_account_changed(),
                    Err(error) => state.refused = Some(error.to_string()),
                }
            }
            Reply::Changed(result) => {
                state.busy = false;
                state.refused = result.err().map(|e| e.to_string());
                self.github_account_changed();
            }
        }
    }

    /// Lists read for another account no longer apply.
    fn github_account_changed(&mut self) {
        self.forge.pulls.board = None;
        self.forge.issues.board = None;
        self.read_github_account();
    }

    pub fn source_settings(&self) -> El {
        let c = self.data.colors;
        let state = &self.forge.account;
        let mut page = scroll("source-control")
            .gap(18.)
            .child(self.github_row().key("github-status"))
            .child(self.sign_in_card().key("github-account"));
        if let Some(words) = &state.refused {
            page = page.child(
                row()
                    .key("github-refused")
                    .padding(12.)
                    .gap(10.)
                    .center_y()
                    .radius(c.round(10.))
                    .fill(c.error.alpha(0.08))
                    .child(
                        text(words.clone())
                            .font(BODY)
                            .color(c.error)
                            .grow(1.)
                            .shrink()
                            .wrap(),
                    )
                    .child(outline("github-again", "Try again", c, act(Input::SignIn))),
            );
        }
        if let Some(Ok(profile)) = &state.profile
            && profile.accounts.len() > 1
        {
            page = page.child(self.github_logins(profile).key("github-logins"));
        }
        page.child(
            quiet(
                "BooCode uses the GitHub CLI and its sign-in. Signing in, switching and signing out change gh for every program on this computer. The token stays with gh.",
                c,
            )
            .key("github-words")
            .wrap(),
        )
    }

    fn github_row(&self) -> El {
        let c = self.data.colors;
        let (tone, words) = match &self.forge.account.profile {
            None => (Tone::Quiet, "Checking…".to_owned()),
            Some(Err(error)) => (Tone::Bad, error.to_string()),
            Some(Ok(profile)) => match profile.active() {
                Some(account) => (Tone::Good, format!("Authenticated as {}", account.login)),
                None => (Tone::Wait, "Not authenticated".to_owned()),
            },
        };
        let mut name = row()
            .gap(8.)
            .center_y()
            .child(text("GitHub").font(TITLE).color(c.text));
        if let Some(Ok(Profile {
            version: Some(version),
            ..
        })) = &self.forge.account.profile
        {
            name = name.child(quiet(format!("gh {version}"), c));
        }
        row()
            .gap(12.)
            .center_y()
            .child(github_mark(20., c))
            .child(
                col().gap(3.).grow(1.).shrink().min_w(0.).child(name).child(
                    row()
                        .gap(6.)
                        .center_y()
                        .child(el().w(7.).h(7.).radius(3.5).fill(tone.color(c)))
                        .child(quiet(words, c).shrink().truncate()),
                ),
            )
            .child(
                small(
                    "github-check",
                    "Check again",
                    Icon::Refresh,
                    c,
                    Action::Forge(act(Input::Read)),
                )
                .disabled(self.forge.account.reading),
            )
    }

    fn sign_in_card(&self) -> El {
        let c = self.data.colors;
        let state = &self.forge.account;
        let account = state
            .profile
            .as_ref()
            .and_then(|p| p.as_ref().ok())
            .and_then(Profile::active);
        let (title, detail) = match account {
            Some(held) => {
                let name = state
                    .profile
                    .as_ref()
                    .and_then(|p| p.as_ref().ok()?.name.clone());
                (
                    name.unwrap_or_else(|| "GitHub".into()),
                    held.variable.as_ref().map_or_else(
                        || format!("Signed in as {}", held.login),
                        |v| format!("Signed in as {} through {v}", held.login),
                    ),
                )
            }
            None => (
                "GitHub".into(),
                "Sign in to see and answer pull requests and issues.".into(),
            ),
        };
        let mut head = row()
            .gap(12.)
            .center_y()
            .child(self.account_mark(account))
            .child(
                col()
                    .gap(2.)
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .child(text(title).font(TITLE).color(c.text).truncate())
                    .child(quiet(detail, c).truncate()),
            );
        head = head.children(self.card_actions(account));
        let mut card = col()
            .padding(16.)
            .gap(16.)
            .radius(c.round(12.))
            .border(1., c.edge)
            .child(head);
        if let Some(login) = &state.leaving {
            card = card.child(leave(login, c));
        }
        if state.waiting.is_some() {
            card = card.child(waiting(state.code.as_ref(), c));
        }
        card
    }

    /// The profile picture with a green tick, or GitHub's mark.
    fn account_mark(&self, account: Option<&Account>) -> El {
        let c = self.data.colors;
        let Some(account) = account else {
            return row()
                .w(40.)
                .h(40.)
                .center()
                .radius(c.round(10.))
                .fill(c.text.alpha(0.07))
                .child(github_mark(22., c));
        };
        el().w(40.)
            .h(40.)
            .child(self.portrait(&account.login, self.forge.account.avatar(), 40.))
            .child(
                row()
                    .pin(None, None, Some(-3.), Some(-3.))
                    .w(17.)
                    .h(17.)
                    .center()
                    .radius(8.5)
                    .fill(c.background)
                    .child(draw(&PASS, 14., Tone::Good.color(c))),
            )
    }

    fn card_actions(&self, account: Option<&Account>) -> Option<El> {
        let c = self.data.colors;
        let state = &self.forge.account;
        if state.waiting.is_some() {
            return Some(outline("github-cancel", "Cancel", c, act(Input::Cancel)));
        }
        let missing = matches!(state.profile, None | Some(Err(Trouble::Missing)));
        let Some(account) = account else {
            return (!missing).then(|| {
                filled(
                    "github-sign-in",
                    "Sign in with GitHub",
                    c,
                    act(Input::SignIn),
                )
                .h(28.)
            });
        };
        if account.variable.is_some() {
            return None;
        }
        Some(
            row()
                .gap(6.)
                .child(ghost("github-add", "Add account", c, act(Input::SignIn)))
                .child(
                    outline(
                        "github-sign-out",
                        "Sign out",
                        c,
                        act(Input::SignOut(account.login.clone())),
                    )
                    .disabled(state.busy || state.leaving.is_some()),
                ),
        )
    }

    fn github_logins(&self, profile: &Profile) -> El {
        let c = self.data.colors;
        let mut list = col()
            .gap(2.)
            .child(text("Account").font(TITLE).color(c.text))
            .child(quiet("Choose which login gh uses for github.com.", c).pb(6.));
        for account in profile.accounts.iter().take(20) {
            let used = account.active;
            let words = if used {
                "In use"
            } else if account.valid {
                ""
            } else {
                "Sign in again"
            };
            let mut line = button(
                format!("github-use-{}", account.login),
                format!("Use {}", account.login),
                c,
                Action::Forge(act(Input::Switch(account.login.clone()))),
            )
            .h(38.)
            .disabled(used || self.forge.account.busy || account.variable.is_some())
            .child(self.portrait(
                &account.login,
                self.forge.account.avatar().filter(|_| used),
                20.,
            ))
            .child(
                text(account.login.clone())
                    .font(LABEL)
                    .color(c.text)
                    .grow(1.),
            )
            .child(quiet(words, c));
            if used {
                line = line.child(Icon::Check.draw(14., c.text));
            }
            list = list.child(line);
        }
        list
    }
}

fn leave(login: &str, c: Colors) -> El {
    row()
        .gap(8.)
        .center_y()
        .child(
            text(format!(
                "Sign out of {login}? gh on this computer signs out too."
            ))
            .font(CAPTION)
            .color(c.text)
            .grow(1.)
            .shrink()
            .wrap(),
        )
        .child(outline("github-keep", "Cancel", c, act(Input::Keep)))
        .child(danger(
            "github-leave",
            "Sign out",
            c,
            act(Input::SignOut(login.to_owned())),
        ))
}

/// The one-time code, one cell for each character.
fn waiting(code: Option<&Code>, c: Colors) -> El {
    let Some(code) = code else {
        return quiet("Asking GitHub for a code…", c);
    };
    let mut cells = row().gap(4.).center_y();
    for letter in code.code.chars().take(16) {
        let shown = text(letter.to_string())
            .font(TextStyle::new(18., 500.).mono())
            .color(c.text);
        cells = cells.child(if letter == '-' {
            row().w(12.).h(40.).center().child(shown)
        } else {
            row()
                .w(32.)
                .h(40.)
                .center()
                .radius(c.round(8.))
                .fill(c.text.alpha(0.05))
                .border(1., c.edge)
                .child(shown)
        });
    }
    let copy = small(
        "github-copy-code",
        "Copy code",
        Icon::Copy,
        c,
        Action::Forge(act(Input::CopyCode)),
    );
    col()
        .gap(12.)
        .child(text("Enter this code on GitHub").font(STRONG).color(c.text))
        .child(cells.child(copy))
        .child(
            row()
                .gap(10.)
                .center_y()
                .child(
                    filled(
                        "github-open",
                        "Copy code & open GitHub",
                        c,
                        act(Input::OpenPage),
                    )
                    .h(28.),
                )
                .child(el().w(7.).h(7.).radius(3.5).fill(Tone::Wait.color(c)))
                .child(quiet(
                    "Waiting for approval. The code works for 15 minutes.",
                    c,
                )),
        )
}
