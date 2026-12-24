//! Accounts from another authenticator's export.
use super::{Event, Reply, Studio, copied};
use omarchycode::twofa::{Found, Twofa};
use rune::{FileDialogOptions, SecretInput, Tx};
use std::path::PathBuf;

#[derive(Default)]
pub struct State {
    pub path: Option<PathBuf>,
    pub password: SecretInput,
    pub found: Option<Found>,
    pub busy: bool,
    pub problem: Option<String>,
}

#[derive(Clone, Copy)]
pub enum Input {
    Choose,
    Show,
    Open,
    Go,
    Close,
}

/// What the file held, or that it came in.
pub struct Looked {
    path: PathBuf,
    /// It was brought in, not only looked at.
    done: bool,
    found: Result<Found, String>,
}

impl Studio {
    pub(super) fn twofa_import(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Choose => {
                let options = FileDialogOptions {
                    title: "Import two-factor accounts".into(),
                    ..FileDialogOptions::default()
                };
                tx.open_files(options, |s: &mut Self, result, _| match result {
                    Ok(Some(files)) => {
                        s.twofa.import = State {
                            path: files.into_iter().next(),
                            ..State::default()
                        };
                        s.twofa_file(true);
                    }
                    Ok(None) => (),
                    Err(error) => s.note = Some(error.to_string()),
                });
            }
            Input::Show => {
                self.twofa.import.password.toggle_visibility();
            }
            Input::Open => self.twofa_file(true),
            Input::Go => self.twofa_file(false),
            Input::Close => self.twofa.import = State::default(),
        }
    }

    /// Looks into the chosen file, or brings it in.
    fn twofa_file(&mut self, look: bool) {
        let state = &mut self.twofa.import;
        let (Some(path), Some(worker)) = (state.path.clone(), &self.worker) else {
            return;
        };
        if state.busy {
            return;
        }
        let password = copied(&state.password);
        let task = worker.task(move |_| {
            let found = match Twofa::find() {
                Ok(Some(twofa)) => twofa.import(&path, &password, look),
                Ok(None) => Ok(Found::default()),
                Err(e) => Err(e),
            };
            Event::Twofa(Reply::Looked(Looked {
                path,
                done: !look,
                found: found.map_err(|e| e.to_string()),
            }))
        });
        state.busy = task.is_ok();
        state.problem = None;
    }

    pub(super) fn twofa_looked(&mut self, looked: Looked) {
        let state = &mut self.twofa.import;
        if state.path.as_ref() != Some(&looked.path) {
            return;
        }
        state.busy = false;
        match looked.found {
            Err(why) => state.problem = Some(why),
            Ok(found) if looked.done => {
                self.note = Some(format!(
                    "Imported {} two-factor account{}.",
                    found.added,
                    if found.added == 1 { "" } else { "s" }
                ));
                self.twofa.import = State::default();
                self.read_twofa();
            }
            Ok(found) => state.found = Some(found),
        }
    }
}
