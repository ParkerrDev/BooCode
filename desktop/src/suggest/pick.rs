//! What a picked row puts into the prompt, or does instead.
use super::{Input, What};
use crate::{Action, Panel, Studio};
use rune::Tx;

fn mention(path: &str) -> String {
    if path.contains(char::is_whitespace) {
        format!("@{path:?} ")
    } else {
        format!("@{path} ")
    }
}

impl Studio {
    pub fn suggest_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Pick(id) => self.pick_suggestion(&id, tx),
            Input::Skill(name) => {
                self.panel = None;
                let draft = &mut self.active.draft;
                let before = draft.text.get(..draft.focus).unwrap_or_default();
                let gap = if before.is_empty() || before.ends_with(char::is_whitespace) {
                    ""
                } else {
                    " "
                };
                draft.insert(&format!("{gap}${name} "));
                self.draft_changed(tx);
                self.focus_editor(tx);
            }
        }
    }

    /// Replaces the word at the caret, with the one space after it.
    fn complete(&mut self, start: usize, words: &str) {
        let draft = &mut self.active.draft;
        let mut end = draft.focus;
        if words.ends_with(' ') && draft.text.get(end..).is_some_and(|t| t.starts_with(' ')) {
            end = end.saturating_add(1);
        }
        draft.set_selection(start, end);
        draft.insert(words);
    }

    fn pick_suggestion(&mut self, id: &str, tx: &mut Tx) {
        let Some(start) = self.suggesting().map(|t| t.start) else {
            return;
        };
        let Some(item) = self.suggest.items.iter().find(|i| i.id == id).cloned() else {
            return;
        };
        match item.what {
            What::Path(path, _) => self.complete(start, &mention(&path)),
            What::Command(name) => self.complete(start, &format!("/{name} ")),
            What::Goal => self.complete(start, "/goal "),
            What::Organize => self.complete(start, "$organize-threads "),
            What::Skill(name, _) => self.complete(start, &format!("${name} ")),
            What::Thread(thread) => {
                self.complete(start, "");
                if let Some(link) = self.thread_link(thread) {
                    self.active.draft.insert_pill(link.url(), &item.label);
                    self.active.draft.insert(" ");
                }
            }
            What::Pull(url, _) => {
                self.complete(start, "");
                self.active.draft.insert_pill(url, &item.label);
                self.active.draft.insert(" ");
            }
            command => {
                self.complete(start, "");
                self.draft_changed(tx);
                self.sync_suggest();
                self.run_own(&command, tx);
                return;
            }
        }
        self.draft_changed(tx);
        self.focus_editor(tx);
        self.sync_suggest();
    }

    fn run_own(&mut self, command: &What, tx: &mut Tx) {
        match command {
            What::Model => self.show(Panel::Picker, tx),
            What::Secret => self.act(Action::Keep(crate::keep::Input::New), tx),
            What::Side => self.act(Action::Split, tx),
            What::Fork => {
                if let Some(id) = self.active.target.thread {
                    self.act(Action::Thread(crate::threads::Input::Fork(id)), tx);
                }
            }
            What::Clear => self.act(Action::New, tx),
            _ => (),
        }
    }
}
