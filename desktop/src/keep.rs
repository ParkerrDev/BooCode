//! The person's passwords, kept by keep: a card when an agent asks for one, a
//! page in Settings, and a word when one turned up where it should not. A
//! value goes from its field to keep and nowhere else.
mod ask;
mod cards;
mod page;
mod sample;
#[cfg(test)]
mod tests;
mod transfer;
#[cfg(test)]
mod transfer_tests;

use crate::{Event, Panel, Studio, settings::Page};
use omarchycode::{
    Store,
    keep::{Asks, Entry, Exposure, Imported, Keep, Options, Saved, Waiting, Zeroizing},
    notices,
};
use rune::{SecretInput, TextEdit, Tx};
use std::time::{Duration, Instant};

/// How often to look for something new. A look is two file times.
const LOOK: Duration = Duration::from_secs(1);
/// How often to look for keep itself, while it is not installed.
const SEEK: Duration = Duration::from_secs(30);

/// How long a password can be kept, in hours. Zero is for good.
const LIVES: [(u32, &str); 5] = [
    (0, "For good"),
    (1, "1 hour"),
    (24, "1 day"),
    (168, "1 week"),
    (720, "30 days"),
];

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
    label: TextEdit,
    username: TextEdit,
    domains: TextEdit,
    note: TextEdit,
    value: SecretInput,
    trusted: bool,
    /// keep has it, and has not answered yet.
    saving: bool,
    /// None leaves the end of a saved password as it is.
    hours: Option<u32>,
}

/// The answer to an agent's request, while it is being written.
#[derive(Default)]
struct Answer {
    id: String,
    value: SecretInput,
    trusted: bool,
    hours: u32,
    /// keep was told that the person types it here.
    begun: bool,
}

#[derive(Default)]
pub struct State {
    /// keep is installed and answers.
    ready: bool,
    /// None while keep is too old to import, export and be configured.
    options: Option<Options>,
    transfer: Box<transfer::State>,
    /// Messages are checked for saved passwords.
    checked: bool,
    /// None until keep was asked.
    saved: Option<Saved>,
    /// Why keep could not be read.
    problem: Option<String>,
    waiting: Vec<Waiting>,
    /// Requests answered here that keep may still list for a moment.
    handled: Vec<String>,
    answer: Answer,
    form: Form,
    /// The password whose removal waits for a second press.
    leaving: Option<String>,
    filter: TextEdit,
    seen: Option<u64>,
    looked: Option<Instant>,
    reading: bool,
}

impl State {
    pub fn ready(&self) -> bool {
        self.ready
    }
}

/// What keep said, read beside the window.
pub struct Read {
    ready: bool,
    options: Option<Options>,
    checked: bool,
    saved: Result<Saved, String>,
    waiting: Vec<Waiting>,
}

pub enum Reply {
    Read(Box<Read>),
    /// Something was done. Says so, or why not.
    Done(Result<Option<String>, String>),
    /// The same for the form, which closes once keep has it.
    Saved(Result<Option<String>, String>),
    Looked(transfer::Looked),
    Imported(Result<Imported, String>),
    Exported(Result<String, String>),
    Options(Result<Options, String>),
}

#[derive(Clone)]
pub enum Input {
    /// Write down a new password in Settings.
    New,
    Edit(String),
    CloseForm,
    /// Save the form, with a random value when true.
    Save(bool),
    Trust(bool),
    Life(u32),
    Show,
    Copy(String),
    Remove(String),
    Settle(String),
    Check(bool),
    AnswerTrust(bool),
    AnswerLife(u32),
    AnswerShow,
    Transfer(transfer::Input),
    /// Change how keep behaves.
    Options(Options),
    /// Give an agent the typed value, or allow one use.
    Give,
    Refuse,
}

pub fn copied(field: &SecretInput) -> Zeroizing<String> {
    field.expose_secret(|typed| Zeroizing::new(typed.to_owned()))
}

fn read(store: &Store) -> Read {
    let checked = store.password_check().unwrap_or(true);
    let Some(keep) = Keep::find() else {
        return Read {
            ready: false,
            options: None,
            checked,
            saved: Ok(Saved::default()),
            waiting: Vec::new(),
        };
    };
    let saved = keep.saved();
    if let Ok(saved) = &saved {
        tell(store, &saved.exposures);
    }
    Read {
        ready: true,
        options: keep.has_files().then(|| keep.options().ok()).flatten(),
        checked,
        saved: saved.map_err(|e| e.to_string()),
        waiting: keep.waiting().unwrap_or_default(),
    }
}

/// Every exposure goes in the list. The desktop hears of those a model read.
fn tell(store: &Store, exposures: &[Exposure]) {
    let Ok(new) = store.note_exposures(exposures) else {
        return;
    };
    let mut said = std::collections::BTreeSet::new();
    for notice in new.iter().filter(|n| n.reached).take(4) {
        if said.insert(&notice.title) {
            // The bell has it either way.
            let _shown = notices::desktop(&notice.title, &notice.body);
        }
    }
}

impl Studio {
    /// Looks for a new request or exposure, and tells keep once an answer is
    /// being typed here so that nothing else asks for it.
    pub fn poll_keep(&mut self, tx: &mut Tx) -> bool {
        if !self.library_ui.interactive || self.worker.is_none() {
            return false;
        }
        if !self.keep.answer.begun && !self.keep.answer.value.is_empty() {
            self.keep.answer.begun = true;
            let id = self.keep.answer.id.clone();
            self.with_keep(move |keep| keep.begin(&id).map(|()| None));
        }
        let every = if self.keep.ready { LOOK } else { SEEK };
        let since = self.keep.looked.map(|at| at.elapsed());
        if let Some(left) = since.and_then(|age| every.checked_sub(age)) {
            tx.wake_after(left);
            return false;
        }
        self.keep.looked = Some(Instant::now());
        tx.wake_after(every);
        let now = omarchycode::keep::activity();
        if !self.keep.ready || self.keep.seen != Some(now) {
            self.keep.seen = Some(now);
            self.read_keep();
        }
        false
    }

    pub fn read_keep(&mut self) {
        let Some(worker) = self.worker.as_ref().filter(|_| !self.keep.reading) else {
            return;
        };
        let task = worker.task(|store| Event::Keep(Reply::Read(Box::new(read(store)))));
        self.keep.reading = task.is_ok();
    }

    /// One request to keep, off the window's thread.
    fn with_keep(
        &mut self,
        work: impl FnOnce(&Keep) -> omarchycode::Result<Option<String>> + Send + 'static,
    ) {
        self.ask_keep(Reply::Done, work);
    }

    fn ask_keep(
        &mut self,
        reply: fn(Result<Option<String>, String>) -> Reply,
        work: impl FnOnce(&Keep) -> omarchycode::Result<Option<String>> + Send + 'static,
    ) {
        let Some(worker) = &self.worker else { return };
        let task = worker.task(move |_| {
            let done = match Keep::find() {
                Some(keep) => work(&keep).map_err(|e| e.to_string()),
                None => Err("keep is not installed any more.".into()),
            };
            Event::Keep(reply(done))
        });
        if let Err(e) = task {
            self.note = Some(e.to_string());
        }
    }

    pub fn keep_reply(&mut self, reply: Reply, tx: &mut Tx) {
        match reply {
            Reply::Read(read) => {
                self.keep.reading = false;
                self.keep.ready = read.ready;
                self.keep.options = read.options;
                self.keep.checked = read.checked;
                self.keep.waiting = read.waiting;
                let handled = &self.keep.handled;
                self.keep.waiting.retain(|w| !handled.contains(&w.id));
                match read.saved {
                    Ok(saved) => {
                        self.keep.saved = Some(saved);
                        self.keep.problem = None;
                    }
                    Err(why) => self.keep.problem = Some(why),
                }
                self.next_answer();
                tx.animated();
            }
            Reply::Looked(looked) => {
                self.looked(looked);
                tx.animated();
            }
            Reply::Imported(done) => {
                self.imported(done);
                tx.animated();
            }
            Reply::Exported(done) => {
                self.exported(done);
                tx.animated();
            }
            Reply::Options(done) => match done {
                Ok(options) => self.keep.options = Some(options),
                Err(why) => {
                    self.note = Some(why);
                    self.read_keep();
                }
            },
            Reply::Saved(done) => {
                self.keep.form.saving = false;
                if done.is_ok() {
                    self.keep.form = Form::default();
                }
                tx.animated();
                self.keep_reply(Reply::Done(done), tx);
            }
            Reply::Done(done) => {
                if done.is_err() {
                    // Whatever it was is still open, so its card comes back.
                    self.keep.handled.clear();
                }
                match done {
                    Ok(None) => (),
                    Ok(Some(note)) | Err(note) => self.note = Some(note),
                }
                self.read_keep();
            }
        }
    }

    pub fn keep_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::New => {
                self.show(Panel::Settings, tx);
                self.set_section(Page::Passwords);
                self.edit_password(Editing::New);
                tx.focus("password-label", false);
            }
            Input::Edit(name) => {
                self.edit_password(Editing::Saved(name));
                tx.focus("password-label", false);
            }
            Input::CloseForm => self.keep.form = Form::default(),
            Input::Save(random) => self.save_password(random),
            Input::Trust(on) => self.keep.form.trusted = on,
            Input::Life(hours) => self.keep.form.hours = Some(hours),
            Input::Show => {
                self.keep.form.value.toggle_visibility();
            }
            Input::Copy(name) => self.with_keep(move |keep| {
                let seconds = keep.copy(&name)?;
                Ok(Some(format!(
                    "Copied. It leaves the clipboard in {seconds} seconds."
                )))
            }),
            Input::Remove(name) => self.remove_password(name),
            Input::Settle(name) => self.with_keep(move |keep| keep.settle(&name).map(|()| None)),
            Input::Check(on) => {
                self.keep.checked = on;
                self.keep(move |store| store.set_password_check(on));
            }
            Input::AnswerTrust(on) => self.keep.answer.trusted = on,
            Input::AnswerLife(hours) => self.keep.answer.hours = hours,
            Input::AnswerShow => {
                self.keep.answer.value.toggle_visibility();
            }
            Input::Transfer(input) => self.transfer_input(input, tx),
            Input::Options(options) => self.set_keep(options),
            Input::Give => self.give_password(),
            Input::Refuse => self.refuse_password(),
        }
    }

    /// Shows at once, and goes back if keep does not take it.
    fn set_keep(&mut self, options: Options) {
        self.keep.options = Some(options);
        let Some(worker) = &self.worker else { return };
        let task = worker.task(move |_| {
            let keep = Keep::find();
            let set = keep.map(|k| k.configure(&options).map_err(|e| e.to_string()));
            let gone = || Err("keep is not installed any more.".into());
            Event::Keep(Reply::Options(set.unwrap_or_else(gone)))
        });
        if let Err(e) = task {
            self.note = Some(e.to_string());
        }
    }

    fn edit_password(&mut self, editing: Editing) {
        let mut form = Form {
            hours: (editing == Editing::New).then_some(0),
            ..Form::default()
        };
        if let Editing::Saved(name) = &editing
            && let Some(item) = self.saved_password(name)
        {
            form.label = TextEdit::new(item.title());
            form.username = TextEdit::new(&*item.username);
            form.domains = TextEdit::new(item.domains.join(", "));
            form.note = TextEdit::new(&*item.note);
            form.trusted = !item.asks_each_use;
            form.hours = item.expires.is_none().then_some(0);
        }
        form.editing = editing;
        self.keep.leaving = None;
        self.keep.form = form;
    }

    fn saved_password(&self, name: &str) -> Option<&omarchycode::keep::Item> {
        let saved = self.keep.saved.as_ref()?;
        saved.items.iter().find(|item| item.name == name)
    }

    /// The form stays as it is until keep has taken it.
    fn save_password(&mut self, random: bool) {
        let form = &self.keep.form;
        if form.saving || form.editing == Editing::Nothing {
            return;
        }
        let mut entry = Entry {
            name: String::new(),
            label: form.label.text.trim().to_owned(),
            username: form.username.text.trim().to_owned(),
            note: form.note.text.trim().to_owned(),
            domains: form.domains.text.trim().to_owned(),
            trusted: form.trusted,
            hours: form.hours.unwrap_or_default(),
        };
        let typed = (!random && !form.value.is_empty()).then(|| copied(&form.value));
        let missing = if entry.label.is_empty() {
            Some("Give the password a name first.")
        } else if form.editing == Editing::New && typed.is_none() && !random {
            Some("Type the password, or let BooCode make a random one.")
        } else {
            None
        };
        if let Some(why) = missing {
            self.note = Some(why.into());
            return;
        }
        let (editing, hours) = (form.editing.clone(), form.hours);
        self.keep.form.saving = true;
        self.ask_keep(Reply::Saved, move |keep| {
            let Editing::Saved(name) = editing else {
                let name = keep.save(&entry, typed.as_ref())?;
                return Ok(Some(format!("Saved. Agents know it as {name}.")));
            };
            entry.name = name;
            if random || typed.is_some() {
                keep.replace(&entry.name, typed.as_ref())?;
            }
            keep.change(&entry, hours)?;
            Ok(Some("Saved.".into()))
        });
    }

    fn remove_password(&mut self, name: String) {
        if self.keep.leaving.as_ref() != Some(&name) {
            self.keep.leaving = Some(name);
            return;
        }
        self.keep.leaving = None;
        self.with_keep(move |keep| {
            keep.forget(&name)?;
            Ok(Some(format!("Deleted {name}.")))
        });
    }

    /// Give what was asked for: the typed value, or leave for one use.
    fn give_password(&mut self) {
        let answer = &self.keep.answer;
        let typed = copied(&answer.value);
        let choice = (answer.trusted, answer.hours);
        let kind = self.keep.waiting.first().map(|w| w.kind);
        if kind == Some(Asks::Value) && typed.is_empty() {
            self.note = Some("Type the password first.".into());
            return;
        }
        let Some(asked) = self.handled() else { return };
        self.with_keep(move |keep| {
            if asked.kind == Asks::Use {
                return keep.decide(&asked.id, true).map(|()| None);
            }
            keep.answer(&asked.id, &typed, choice)?;
            Ok(Some("Saved. The agent can use it now, by name.".into()))
        });
    }

    /// An empty answer for the request that is first now.
    fn next_answer(&mut self) {
        let first = self.keep.waiting.first().map(|w| w.id.clone());
        let id = first.unwrap_or_default();
        if id != self.keep.answer.id {
            self.keep.answer = Answer {
                id,
                ..Answer::default()
            };
        }
    }

    /// Takes the first request off the window: it is being answered.
    fn handled(&mut self) -> Option<Waiting> {
        if self.keep.waiting.is_empty() {
            return None;
        }
        let asked = self.keep.waiting.remove(0);
        if self.keep.handled.len() >= 64 {
            self.keep.handled.remove(0);
        }
        self.keep.handled.push(asked.id.clone());
        self.next_answer();
        Some(asked)
    }

    fn refuse_password(&mut self) {
        let Some(asked) = self.handled() else { return };
        self.with_keep(move |keep| {
            match asked.kind {
                Asks::Use => keep.decide(&asked.id, false),
                Asks::Value => keep.cancel(&asked.id),
            }
            .map(|()| None)
        });
    }
}
