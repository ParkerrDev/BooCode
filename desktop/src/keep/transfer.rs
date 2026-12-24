//! Passwords from another password manager, and out to a file. keep reads and
//! writes the file. Here are names, reasons and what the person chose.
use super::{Reply, copied};
use crate::{Action, Studio};
use omarchycode::keep::{Found, Imported, Job, Keep, Standing, Taken, Zeroizing};
use rune::{FileDialogOptions, SecretInput, Tx};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

/// Which of the two is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Moving {
    #[default]
    Nothing,
    In,
    Out,
}

/// How passwords come in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct How {
    /// Agents use them without asking.
    pub trusted: bool,
    /// Their two-factor codes go to twofa.
    pub twofa: bool,
}

#[derive(Default)]
pub struct State {
    pub moving: Moving,
    pub path: Option<PathBuf>,
    /// The password the file opens with.
    pub password: SecretInput,
    /// The same once more, for a file being written.
    pub again: SecretInput,
    /// Write a file that opens without a password.
    pub plain: bool,
    pub found: Option<Found>,
    pub chosen: BTreeSet<u64>,
    pub taken: Taken,
    pub how: How,
    pub busy: bool,
    pub problem: Option<String>,
    pub done: Option<Imported>,
    /// The file took a password to open.
    pub opened: bool,
}

#[derive(Clone, Copy)]
pub enum Input {
    /// Choose the file to import.
    In,
    Out,
    Close,
    Open,
    Show,
    ShowAgain,
    Pick(u64),
    PickAll(bool),
    Taken(Taken),
    Trust(bool),
    Twofa(bool),
    Plain(bool),
    /// Bring in what is chosen.
    Import,
    /// Choose where the export goes, then write it.
    Export,
    /// Delete the file that was imported.
    Shred,
}

/// What the file held, for the file that was asked about.
pub struct Looked(pub PathBuf, pub Result<Found, String>);

impl State {
    /// How many of the chosen are saved: not those saved already, and not
    /// those whose name is taken when the person keeps their own.
    pub fn coming(&self, found: &Found) -> u64 {
        let comes = |state| match state {
            Standing::New => true,
            Standing::Same => false,
            Standing::Taken => self.taken != Taken::Skip,
        };
        let count = found
            .entries
            .iter()
            .filter(|e| comes(e.state) && self.chosen.contains(&e.id))
            .count();
        u64::try_from(count).unwrap_or(u64::MAX)
    }

    fn accept(&mut self, found: Found) {
        // What is saved already with the same value has nothing to bring.
        self.chosen = found
            .entries
            .iter()
            .filter(|e| e.state != Standing::Same)
            .map(|e| e.id)
            .collect();
        self.problem = found
            .wrong
            .then(|| "That is not the file's password.".into());
        self.opened |= found.locked;
        self.found = Some(found);
    }
}

fn choose_import(tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Import passwords".into(),
        ..FileDialogOptions::default()
    }
    .filter("Password exports", &["1pux", "csv", "json"])
    .filter("All files", &["*"]);
    tx.open_files(options, |s: &mut Studio, result, _| match result {
        Ok(Some(files)) => {
            if let Some(path) = files.into_iter().next() {
                s.import_file(path);
            }
        }
        Ok(None) => (),
        Err(error) => s.note = Some(error.to_string()),
    });
}

/// The person's own export, chosen a moment ago, once keep has read it.
fn shred(path: &Path) -> Result<Option<String>, String> {
    std::fs::remove_file(path).map_err(|e| format!("The file could not be deleted. {e}"))?;
    Ok(Some("The export was deleted.".into()))
}

impl Studio {
    pub fn transfer_input(&mut self, input: Input, tx: &mut Tx) {
        let state = &mut self.keep.transfer;
        match input {
            Input::In => choose_import(tx),
            Input::Out => {
                **state = State {
                    moving: Moving::Out,
                    ..State::default()
                };
                tx.focus("export-password", false);
            }
            Input::Close => **state = State::default(),
            Input::Open => self.look_inside(),
            Input::Show => {
                state.password.toggle_visibility();
            }
            Input::ShowAgain => {
                state.again.toggle_visibility();
            }
            Input::Pick(id) => {
                if !state.chosen.remove(&id) {
                    state.chosen.insert(id);
                }
            }
            Input::PickAll(all) => {
                let entries = state
                    .found
                    .as_ref()
                    .map_or_default(|f| f.entries.as_slice());
                let ids = entries.iter().map(|e| e.id);
                state.chosen = if all { ids.collect() } else { BTreeSet::new() };
            }
            Input::Taken(taken) => state.taken = taken,
            Input::Trust(on) => state.how.trusted = on,
            Input::Twofa(on) => state.how.twofa = on,
            Input::Plain(on) => state.plain = on,
            Input::Import => self.bring_in(),
            Input::Export => self.choose_export(tx),
            Input::Shred => {
                if let Some(path) = std::mem::take(&mut *self.keep.transfer).path {
                    self.beside_keep(move |_| Reply::Done(shred(&path)));
                }
            }
        }
    }

    pub(super) fn import_file(&mut self, path: PathBuf) {
        *self.keep.transfer = State {
            moving: Moving::In,
            path: Some(path),
            ..State::default()
        };
        self.look_inside();
    }

    fn look_inside(&mut self) {
        let state = &mut self.keep.transfer;
        let Some(path) = state.path.clone().filter(|_| !state.busy) else {
            return;
        };
        state.busy = true;
        state.problem = None;
        let password = copied(&state.password);
        self.beside_keep(move |keep| {
            let found = keep.look(&path, &password).map_err(|e| e.to_string());
            Reply::Looked(Looked(path, found))
        });
    }

    fn bring_in(&mut self) {
        let state = &mut self.keep.transfer;
        let Some(path) = state.path.clone().filter(|_| !state.busy) else {
            return;
        };
        let job = Job {
            ids: state.chosen.iter().copied().collect(),
            taken: state.taken,
            ask: !state.how.trusted && !state.found.as_ref().is_some_and(Found::own),
            twofa: state.how.twofa,
        };
        state.busy = true;
        state.problem = None;
        let password = copied(&state.password);
        self.beside_keep(move |keep| {
            Reply::Imported(
                keep.bring_in(&path, &password, &job)
                    .map_err(|e| e.to_string()),
            )
        });
    }

    fn choose_export(&mut self, tx: &mut Tx) {
        let state = &mut self.keep.transfer;
        if state.busy {
            return;
        }
        let password = if state.plain {
            Zeroizing::default()
        } else {
            copied(&state.password)
        };
        state.problem = if state.plain {
            None
        } else if password.chars().count() < 8 {
            Some("Choose a password of at least 8 characters for the file.".into())
        } else if password != copied(&state.again) {
            Some("The two passwords are not the same.".into())
        } else {
            None
        };
        if state.problem.is_some() {
            return;
        }
        let name = if state.plain {
            "passwords.csv"
        } else {
            "passwords.json"
        };
        let options = FileDialogOptions {
            title: "Export passwords".into(),
            file_name: Some(name.into()),
            ..FileDialogOptions::default()
        };
        tx.save_file(options, |s: &mut Self, result, _| match result {
            Ok(Some(path)) => s.export_file(path),
            Ok(None) => (),
            Err(error) => s.note = Some(error.to_string()),
        });
    }

    pub(super) fn export_file(&mut self, path: PathBuf) {
        let state = &mut self.keep.transfer;
        if state.moving != Moving::Out || state.busy {
            return;
        }
        let password = if state.plain {
            Zeroizing::default()
        } else {
            copied(&state.password)
        };
        if password.is_empty() && !state.plain {
            return;
        }
        state.busy = true;
        self.beside_keep(move |keep| {
            let written = keep.export(&path, &password);
            let place = path.display();
            Reply::Exported(
                written
                    .map(|count| format!("Exported {count} passwords to {place}."))
                    .map_err(|e| e.to_string()),
            )
        });
    }

    /// Takes in what keep said about a file.
    pub(super) fn looked(&mut self, Looked(path, found): Looked) {
        let state = &mut self.keep.transfer;
        if state.path.as_ref() != Some(&path) || state.moving != Moving::In {
            return;
        }
        state.busy = false;
        match found {
            Ok(found) => state.accept(found),
            Err(why) => state.problem = Some(why),
        }
    }

    pub(super) fn imported(&mut self, done: Result<Imported, String>) {
        let state = &mut self.keep.transfer;
        state.busy = false;
        match done {
            Ok(done) => {
                state.password = SecretInput::default();
                state.done = Some(done);
            }
            Err(why) => state.problem = Some(why),
        }
        self.read_keep();
    }

    pub(super) fn exported(&mut self, done: Result<String, String>) {
        match done {
            Ok(said) => {
                *self.keep.transfer = State::default();
                self.note = Some(said);
            }
            Err(why) => {
                self.keep.transfer.busy = false;
                self.keep.transfer.problem = Some(why);
            }
        }
    }

    /// Work with keep whose answer is a reply of its own.
    fn beside_keep(&mut self, work: impl FnOnce(&Keep) -> Reply + Send + 'static) {
        let Some(worker) = &self.worker else { return };
        let task = worker.task(move |_| {
            crate::Event::Keep(match Keep::find() {
                Some(keep) => work(&keep),
                None => Reply::Done(Err("keep is not installed any more.".into())),
            })
        });
        if let Err(e) = task {
            self.note = Some(e.to_string());
        }
    }
}

/// The action of a control on these cards.
pub fn act(input: Input) -> Action {
    Action::Keep(super::Input::Transfer(input))
}
