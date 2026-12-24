//! Changing a message where it stands. The bubble itself takes the typing, so
//! the conversation around it stays in view.

use crate::{
    Action, Change, Done, Studio,
    controls::{CAPTION, Icon, LABEL, button, tool},
    outbox::Tag,
    worker::Worker,
};
use rune::{El, Key, TextEdit, Tx, col, el, row, text, text_input};

pub const FIELD: &str = "in-place";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum What {
    /// A saved message at the version that was read.
    Message(i64, i64),
    /// One that waits in a thread's line.
    Queued(i64, Tag),
}

#[derive(Clone, Copy)]
pub enum Input {
    Open(i64, i64),
    Save,
    Cancel,
    /// Answer it again in a branch. The original stays.
    Again,
    /// Look at what it said that many edits ago. Zero is the text being edited.
    Back(u32),
}

pub struct InPlace {
    pub what: What,
    pub text: TextEdit,
    first: String,
    earlier: Option<omarchycode::Revision>,
    saving: bool,
}

impl InPlace {
    fn unsaved(&self) -> bool {
        self.text.text != self.first
    }
}

impl Studio {
    /// Whether an edit would be lost by closing.
    pub fn editing_unsaved(&self) -> bool {
        self.inplace.as_ref().is_some_and(InPlace::unsaved)
    }

    /// Whether the typing goes to a message now and not to the composer.
    pub fn writing_in_place(&self) -> bool {
        self.inplace.as_ref().is_some_and(|e| e.text.focused)
    }

    pub fn edit_in_place(&mut self, what: What, body: String, tx: &mut Tx) {
        if self
            .inplace
            .as_ref()
            .is_some_and(|e| e.what != what && e.unsaved())
        {
            self.note = Some("Save or cancel the message you are changing first.".into());
            return;
        }
        let mut draft = TextEdit::new(body.clone());
        draft.set_caret(draft.text.len());
        draft.focused = true;
        self.inplace = Some(InPlace {
            what,
            text: draft,
            first: body,
            earlier: None,
            saving: false,
        });
        self.note = None;
        tx.focus(FIELD, false);
    }

    pub fn in_place_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Open(id, version) => {
                let body = self
                    .message_by_id(id)
                    .filter(|m| m.version == version)
                    .map(|m| m.body.clone());
                if let Some(body) = body {
                    self.edit_in_place(What::Message(id, version), body, tx);
                }
            }
            Input::Save => self.save_in_place(tx),
            Input::Cancel => self.leave_in_place(tx),
            Input::Again => self.answer_again(),
            Input::Back(depth) => self.look_back(depth),
        }
    }

    fn leave_in_place(&mut self, tx: &mut Tx) {
        self.inplace = None;
        self.focus_editor(tx);
    }

    fn save_in_place(&mut self, tx: &mut Tx) {
        let Some(edit) = self.inplace.as_mut().filter(|e| !e.saving) else {
            return;
        };
        if !edit.unsaved() {
            return self.leave_in_place(tx);
        }
        let draft = edit.text.text.clone();
        match edit.what {
            What::Message(id, version) => {
                edit.saving = true;
                self.write(Change::Revise(id, version, Some(draft)));
            }
            What::Queued(thread, tag) => match self.save_queued(thread, tag, &draft) {
                Ok(()) => {
                    self.note = None;
                    self.leave_in_place(tx);
                }
                Err(error) => self.note = Some(error.to_string()),
            },
        }
    }

    fn answer_again(&mut self) {
        let Some(edit) = self.inplace.as_mut().filter(|e| !e.saving) else {
            return;
        };
        let What::Message(id, version) = edit.what else {
            return;
        };
        if self.jobs.len() >= 16 {
            self.note = Some("Stop a running agent before starting another.".into());
            return;
        }
        edit.saving = true;
        let draft = edit.text.text.clone();
        self.write(Change::Branch(id, version, Some(draft), true));
    }

    fn look_back(&mut self, depth: u32) {
        let Some(edit) = self.inplace.as_mut() else {
            return;
        };
        if depth == 0 {
            edit.earlier = None;
            return;
        }
        let What::Message(id, version) = edit.what else {
            return;
        };
        let asked = self
            .worker
            .as_ref()
            .map(|w: &Worker| w.history(id, version, depth));
        if let Some(Err(error)) = asked {
            self.note = Some(error.to_string());
        }
    }

    pub fn accept_history(
        &mut self,
        id: i64,
        version: i64,
        result: Result<omarchycode::Revision, String>,
    ) {
        let Some(edit) = self
            .inplace
            .as_mut()
            .filter(|e| e.what == What::Message(id, version))
        else {
            return;
        };
        match result {
            Ok(earlier) => edit.earlier = Some(earlier),
            Err(error) => self.note = Some(error),
        }
    }

    /// Closes the editor once its change is saved.
    pub fn edited_in_place(&mut self, done: &Done) {
        if matches!(done, Done::Saved | Done::Branch(..))
            && self.inplace.as_ref().is_some_and(|e| e.saving)
        {
            self.inplace = None;
        }
    }

    /// The change was refused, so the words stay open for another try.
    pub fn refused_in_place(&mut self) {
        if let Some(edit) = &mut self.inplace {
            edit.saving = false;
        }
    }

    fn in_place_key(&mut self, ev: &rune::KeyEvent, reply: bool, tx: &mut Tx) -> bool {
        match ev.key {
            Key::Escape => self.leave_in_place(tx),
            // A reply has many lines, so there Enter only starts another.
            Key::Enter if ev.mods.cmd || !(ev.mods.shift || reply) => self.save_in_place(tx),
            _ => return false,
        }
        true
    }

    /// The editor in place of a person's bubble.
    pub fn bubble_editor(&self, edit: &InPlace) -> El {
        let c = self.data.colors;
        let width = (self.column_width() * 0.8).min(900.);
        row()
            .key("in-place-row")
            .w_full()
            .max_w(self.column_width())
            .justify_end()
            .child(el().w(28.))
            .child(
                self.editor_card(edit, false)
                    .grow(1.)
                    .max_w(width)
                    .radius(c.round(16.))
                    .fill(c.bubble),
            )
    }

    /// The editor in place of an agent's reply.
    pub fn reply_editor(&self, edit: &InPlace) -> El {
        let c = self.data.colors;
        self.editor_card(edit, true)
            .w_full()
            .radius(c.round(12.))
            .fill(c.text.alpha(0.03))
    }

    /// The editor for a message, when that is the one being changed.
    pub fn message_editor(&self, message: &omarchycode::Message) -> Option<El> {
        let edit = self
            .inplace
            .as_ref()
            .filter(|e| matches!(e.what, What::Message(id, _) if id == message.id))?;
        Some(if message.role == "user" {
            self.bubble_editor(edit)
        } else {
            self.reply_editor(edit)
        })
    }

    fn editor_card(&self, edit: &InPlace, reply: bool) -> El {
        let c = self.data.colors;
        let body = if let Some(earlier) = &edit.earlier {
            text(earlier.body.clone())
                .font(self.message_style())
                .color(c.muted)
                .wrap_anywhere()
                .selectable(true)
                .w_full()
        } else {
            text_input(&edit.text, self.message_style())
                .key(FIELD)
                .label("Message")
                .placeholder("Message", c.muted)
                .color(c.text)
                .wrap_anywhere()
                .w_full()
                .on_edit_opt(|s: &mut Self| s.inplace.as_mut().map(|e| &mut e.text))
                .on_input_key(move |s: &mut Self, ev, tx| s.in_place_key(ev, reply, tx))
        };
        col()
            .key("in-place-card")
            .min_w(0.)
            .shrink()
            .padding(12.)
            .gap(10.)
            .border(1., c.accent.alpha(0.55))
            .child(body)
            .child(self.editor_tools(edit))
    }

    fn editor_tools(&self, edit: &InPlace) -> El {
        let c = self.data.colors;
        let act = |key: &str, label: &'static str, input| {
            button(format!("in-place-{key}"), label, c, Action::InPlace(input))
                .h(28.)
                .px(10.)
                .radius(c.soft(8.))
        };
        let quiet = |key: &str, label: &'static str, input| {
            act(key, label, input).child(text(label).font(LABEL).color(c.muted))
        };
        let mut bar = row()
            .w_full()
            .center_y()
            .gap(4.)
            .children(self.version_steps(edit))
            .child(el().grow(1.));
        if edit.earlier.is_some() {
            return bar.child(quiet("return", "Back to editing", Input::Back(0)));
        }
        bar = bar.child(quiet("cancel", "Cancel", Input::Cancel));
        if let Some(label) = self.again_label(edit) {
            bar = bar.child(
                quiet("again", label, Input::Again)
                    .help("Opens a branch and answers there. This conversation stays."),
            );
        }
        bar.child(
            act("save", "Save", Input::Save)
                .fill(c.accent)
                .hover(c.accent.mix(c.text, 0.09))
                .disabled(edit.saving)
                .child(text("Save").font(LABEL).color(c.ink())),
        )
    }

    fn again_label(&self, edit: &InPlace) -> Option<&'static str> {
        let What::Message(id, _) = edit.what else {
            return None;
        };
        let user = self.message_by_id(id)?.role == "user";
        if user {
            Some("Send again")
        } else {
            (!edit.unsaved()).then_some("Answer again")
        }
    }

    /// Steps through what the message said before its edits.
    fn version_steps(&self, edit: &InPlace) -> Option<El> {
        let What::Message(id, _) = edit.what else {
            return None;
        };
        if !self.message_by_id(id).is_some_and(|m| m.edited) {
            return None;
        }
        let c = self.data.colors;
        let (depth, total) = edit
            .earlier
            .as_ref()
            .map_or((0, None), |e| (e.depth, Some(e.total)));
        let label = total.map_or_else(
            || "Earlier versions".to_owned(),
            |total| {
                let at = total.saturating_sub(depth).saturating_add(1);
                format!("Version {at} of {total}")
            },
        );
        let last = total.is_some_and(|total| depth >= total);
        Some(
            row()
                .center_y()
                .gap(2.)
                .child(
                    tool(
                        "in-place-older",
                        "Older version",
                        Icon::Back,
                        c,
                        Action::InPlace(Input::Back(depth.saturating_add(1))),
                    )
                    .disabled(last),
                )
                .children((depth > 0).then(|| {
                    tool(
                        "in-place-newer",
                        "Newer version",
                        Icon::Chevron,
                        c,
                        Action::InPlace(Input::Back(depth.saturating_sub(1))),
                    )
                }))
                .child(text(label).font(CAPTION).color(c.muted)),
        )
    }
}
