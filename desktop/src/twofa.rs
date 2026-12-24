//! The person's two-factor vault, kept by twofa: a page in Settings, and a
//! card when an agent needs a code while the vault is locked. A code, a secret
//! and the master password go from their field to twofa and nowhere else.
mod card;
mod import;
mod page;
mod sample;
#[cfg(test)]
mod tests;

use crate::{Event, Panel, Studio, settings::Page};
use omarchycode::{
    keep::Zeroizing,
    twofa::{Account, Entry, Lock, Switch, Twofa, Use, Vault},
};
use rune::{SecretInput, TextEdit, Tx};
use std::time::{Duration, Instant};

/// How often the open page looks again: a phone pairs and a vault locks
/// without telling anyone.
const LOOK: Duration = Duration::from_secs(5);

/// What the form on the page is for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Editing {
    #[default]
    Nothing,
    New,
    Saved(String),
}

#[derive(Default)]
struct Form {
    editing: Editing,
    issuer: TextEdit,
    label: TextEdit,
    sites: TextEdit,
    /// The setup key, or the whole link.
    secret: SecretInput,
    agent: bool,
    /// twofa has it, and has not answered yet.
    saving: bool,
}

/// Having the login keyring open the vault from now on.
#[derive(Default)]
struct Keyring {
    /// With the next unlock.
    chosen: bool,
    /// Its switch waits for the master password.
    asking: bool,
}

/// What twofa is on this computer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Present {
    #[default]
    Unknown,
    Absent,
    /// Too old to answer, or broken. Says which.
    Unusable(String),
    Here(Vault),
}

#[derive(Default)]
pub struct State {
    present: Present,
    uses: Vec<Use>,
    form: Form,
    password: SecretInput,
    /// The same once more, for a new vault.
    again: SecretInput,
    keyring: Keyring,
    import: import::State,
    filter: TextEdit,
    /// The account whose removal waits for a second press.
    leaving: Option<String>,
    problem: Option<String>,
    busy: bool,
    reading: bool,
    looked: Option<Instant>,
    /// An agent reached for a code. Its card shows while the vault is locked.
    wanted: bool,
}

pub struct Read {
    present: Present,
    uses: Vec<Use>,
}

pub enum Reply {
    Read(Box<Read>),
    /// Something was done. Says so, or why not.
    Done(Result<Option<String>, String>),
    Looked(import::Looked),
}

#[derive(Clone)]
pub enum Input {
    /// Start twofa's service.
    Start,
    Show,
    ShowAgain,
    Remember(bool),
    /// Open the vault, or make it.
    Unlock,
    Lock,
    /// The person does not want to unlock it now.
    Later,
    Turn(Switch, bool),
    /// Do not keep the password after all.
    KeepNothing,
    New,
    Edit(String),
    CloseForm,
    Agent(bool),
    ShowSecret,
    Save,
    Grant(String, bool),
    Copy(String),
    Remove(String),
    Import(import::Input),
}

fn read() -> Read {
    let mut uses = Vec::new();
    let present = match Twofa::find() {
        Ok(None) => Present::Absent,
        Err(e) => Present::Unusable(e.to_string()),
        Ok(Some(twofa)) => match twofa.vault() {
            Ok(vault) => {
                if vault.state == Lock::Unlocked {
                    uses = twofa.uses().unwrap_or_default();
                }
                Present::Here(vault)
            }
            Err(e) => Present::Unusable(e.to_string()),
        },
    };
    Read { present, uses }
}

fn copied(field: &SecretInput) -> Zeroizing<String> {
    field.expose_secret(|typed| Zeroizing::new(typed.to_owned()))
}

impl State {
    fn vault(&self) -> Option<&Vault> {
        match &self.present {
            Present::Here(vault) => Some(vault),
            _ => None,
        }
    }

    fn locked(&self) -> bool {
        self.vault().is_some_and(|v| v.state == Lock::Locked)
    }

    fn account(&self, id: &str) -> Option<&Account> {
        self.vault()?.accounts.iter().find(|a| a.id == id)
    }
}

impl Studio {
    fn twofa_open(&self) -> bool {
        self.panel == Some(Panel::Settings) && self.section == Page::TwoFactor
    }

    /// Looks again while someone looks at it.
    pub fn poll_twofa(&mut self, tx: &mut Tx) -> bool {
        let card = self.twofa.wanted && self.twofa.locked();
        if !self.library_ui.interactive || !(self.twofa_open() || card) {
            return false;
        }
        let since = self.twofa.looked.map(|at| at.elapsed());
        if let Some(left) = since.and_then(|age| LOOK.checked_sub(age)) {
            tx.wake_after(left);
            return false;
        }
        tx.wake_after(LOOK);
        self.read_twofa();
        false
    }

    pub fn read_twofa(&mut self) {
        let Some(worker) = self.worker.as_ref().filter(|_| !self.twofa.reading) else {
            return;
        };
        self.twofa.looked = Some(Instant::now());
        let task = worker.task(|_| Event::Twofa(Reply::Read(Box::new(read()))));
        self.twofa.reading = task.is_ok();
    }

    /// An agent used twofa. When the vault is locked it could not get a code,
    /// so the person is asked to open it.
    pub fn wants_twofa(&mut self) {
        let recent = self
            .twofa
            .looked
            .is_some_and(|at| at.elapsed() < Duration::from_secs(2));
        self.twofa.wanted = true;
        if !recent {
            self.read_twofa();
        }
    }

    /// One request to twofa, off the window's thread. The window itself has
    /// to start it: twofa answers nobody else.
    fn with_twofa(
        &mut self,
        work: impl FnOnce(&Twofa) -> omarchycode::Result<Option<String>> + Send + 'static,
    ) {
        let Some(worker) = self.worker.as_ref().filter(|_| !self.twofa.busy) else {
            return;
        };
        let task = worker.task(move |_| {
            let done = match Twofa::find() {
                Ok(Some(twofa)) => work(&twofa),
                Ok(None) => Ok(Some("twofa is not installed any more.".into())),
                Err(e) => Err(e),
            };
            Event::Twofa(Reply::Done(done.map_err(|e| e.to_string())))
        });
        self.twofa.busy = task.is_ok();
        self.twofa.problem = None;
        if let Err(e) = task {
            self.note = Some(e.to_string());
        }
    }

    pub fn twofa_reply(&mut self, reply: Reply, tx: &mut Tx) {
        match reply {
            Reply::Read(read) => {
                self.twofa.reading = false;
                self.twofa.present = read.present;
                self.twofa.uses = read.uses;
                if self.twofa.vault().is_none_or(|v| v.state != Lock::Locked) {
                    self.twofa.wanted = false;
                }
            }
            Reply::Done(done) => {
                self.twofa.busy = false;
                let saving = std::mem::take(&mut self.twofa.form.saving);
                match done {
                    Ok(said) => {
                        self.twofa.password = SecretInput::default();
                        self.twofa.again = SecretInput::default();
                        if saving {
                            self.twofa.form = Form::default();
                        }
                        self.twofa.keyring.asking = false;
                        self.note = said.or_else(|| self.note.take());
                    }
                    Err(why) => self.twofa.problem = Some(why),
                }
                self.read_twofa();
            }
            Reply::Looked(looked) => self.twofa_looked(looked),
        }
        tx.animated();
    }

    pub fn twofa_input(&mut self, input: Input, tx: &mut Tx) {
        let state = &mut self.twofa;
        match input {
            Input::Start => self.with_twofa(|t| t.start().map(|()| None)),
            Input::Show => {
                state.password.toggle_visibility();
            }
            Input::ShowAgain => {
                state.again.toggle_visibility();
            }
            Input::Remember(on) => state.keyring.chosen = on,
            Input::Unlock => self.open_vault(),
            Input::Lock => self.with_twofa(|t| t.lock().map(|()| None)),
            Input::Later => {
                state.wanted = false;
                state.password = SecretInput::default();
                state.problem = None;
            }
            Input::Turn(switch, on) => self.turn_twofa(switch, on, tx),
            Input::KeepNothing => {
                state.keyring.asking = false;
                state.password = SecretInput::default();
            }
            Input::New => {
                state.form = Form {
                    editing: Editing::New,
                    ..Form::default()
                };
                tx.focus("twofa-secret", false);
            }
            Input::Edit(id) => self.edit_account(id, tx),
            Input::CloseForm => state.form = Form::default(),
            Input::Agent(on) => state.form.agent = on,
            Input::ShowSecret => {
                state.form.secret.toggle_visibility();
            }
            Input::Save => self.save_account(),
            Input::Grant(id, on) => self.grant_account(id, on),
            Input::Copy(id) => self.with_twofa(move |t| {
                let seconds = t.copy(&id)?;
                Ok(Some(format!(
                    "Copied. It leaves the clipboard in {seconds} seconds."
                )))
            }),
            Input::Remove(id) => self.remove_account(id),
            Input::Import(input) => self.twofa_import(input, tx),
        }
    }

    /// Opens the vault, or makes it when there is none.
    fn open_vault(&mut self) {
        let state = &mut self.twofa;
        let new = state.vault().is_some_and(|v| v.state == Lock::Missing);
        let password = copied(&state.password);
        state.problem = if password.is_empty() {
            Some("Type the master password first.".into())
        } else if new && password != copied(&state.again) {
            Some("The two passwords are not the same.".into())
        } else {
            None
        };
        if state.problem.is_some() {
            return;
        }
        let remember = state.keyring.chosen;
        self.with_twofa(move |twofa| {
            let mut said = twofa.open(new, &password)?;
            if remember {
                let kept = twofa.turn(Switch::Remember, true, &password);
                said = said.or(kept.err().map(|e| e.to_string()));
            }
            Ok(said.map(|why| format!("Unlocked, but it will ask again at the next login. {why}")))
        });
    }

    fn turn_twofa(&mut self, switch: Switch, on: bool, tx: &mut Tx) {
        let state = &mut self.twofa;
        let password = copied(&state.password);
        if switch == Switch::Remember && on && password.is_empty() {
            // Only the person has it, and the vault does not give it back.
            state.problem = state
                .keyring
                .asking
                .then(|| "Type the master password first.".into());
            state.keyring.asking = true;
            tx.focus("twofa-password", false);
            return;
        }
        if let Present::Here(vault) = &mut state.present {
            match switch {
                Switch::Texts => vault.texts = Some(on),
                Switch::Autofill => vault.autofill = Some(on),
                Switch::Remember => (),
            }
        }
        self.with_twofa(move |t| t.turn(switch, on, &password).map(|()| None));
    }

    fn edit_account(&mut self, id: String, tx: &mut Tx) {
        let Some(account) = self.twofa.account(&id) else {
            return;
        };
        self.twofa.form = Form {
            issuer: TextEdit::new(&*account.issuer),
            label: TextEdit::new(&*account.label),
            sites: TextEdit::new(account.domains.join(", ")),
            agent: account.agent,
            editing: Editing::Saved(id),
            secret: SecretInput::default(),
            saving: false,
        };
        self.twofa.leaving = None;
        tx.focus("twofa-issuer", false);
    }

    /// The form stays as it is until twofa has taken it.
    fn save_account(&mut self) {
        let form = &self.twofa.form;
        let entry = Entry::new(
            &form.issuer.text,
            &form.label.text,
            &form.sites.text,
            form.agent,
        );
        if let Editing::Saved(id) = &form.editing {
            let Some(account) = self.twofa.account(id).cloned() else {
                return;
            };
            self.twofa.form.saving = true;
            self.with_twofa(move |t| t.change(&account, &entry).map(|()| None));
            return;
        }
        let secret = copied(&form.secret);
        let link = secret.trim_start().starts_with("otpauth");
        let missing = if secret.trim().is_empty() {
            Some("Paste the setup key or the otpauth link the site gave you.")
        } else if !link && entry.issuer.is_empty() && entry.label.is_empty() {
            Some("Give the account a name first.")
        } else {
            None
        };
        if let Some(why) = missing {
            self.twofa.problem = Some(why.into());
            return;
        }
        self.twofa.form.saving = true;
        self.with_twofa(move |t| {
            let made = t.add(&entry, &secret)?;
            Ok(Some(format!("Added {}.", made.title())))
        });
    }

    fn grant_account(&mut self, id: String, on: bool) {
        if let Present::Here(vault) = &mut self.twofa.present
            && let Some(account) = vault.accounts.iter_mut().find(|a| a.id == id)
        {
            account.agent = on;
        }
        self.with_twofa(move |t| t.grant(&id, on).map(|()| None));
    }

    fn remove_account(&mut self, id: String) {
        if self.twofa.leaving.as_ref() != Some(&id) {
            self.twofa.leaving = Some(id);
            return;
        }
        self.twofa.leaving = None;
        self.with_twofa(move |t| t.remove(&id).map(|()| None));
    }
}
