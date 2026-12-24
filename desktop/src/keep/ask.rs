//! The card over the page while an agent waits for a password. It takes no
//! focus, so it never swallows what is being typed elsewhere.
use super::{Input, LIVES, Studio};
use crate::{
    Action,
    controls::{CAPTION, Icon, LABEL, TITLE, primary, small},
    settings::rows::{outline, toggle},
};
use omarchycode::keep::{Asks, Waiting};
use rune::{Edge, El, SecretInput, Transition, col, el, row, secret_input, text};

const WIDTH: f32 = 400.;

impl Studio {
    /// How long to keep a password, as a row of choices.
    pub(super) fn lives(&self, prefix: &str, now: Option<u32>, pick: fn(u32) -> Input) -> El {
        self.ways(
            "Keep it",
            LIVES.into_iter().map(|(hours, label)| {
                (
                    format!("{prefix}-{hours}"),
                    label,
                    now == Some(hours),
                    Action::Keep(pick(hours)),
                )
            }),
        )
    }

    /// A field whose characters stay hidden until the eye is pressed.
    pub(super) fn secret_field(
        &self,
        (key, label): (&'static str, &'static str),
        field: &SecretInput,
        of: fn(&mut Self) -> &mut SecretInput,
        (show, submit): (Input, Input),
    ) -> El {
        self.hidden_field(
            (key, label),
            field,
            of,
            (Action::Keep(show), Action::Keep(submit)),
        )
    }

    /// The same for anything the window sends elsewhere.
    pub fn hidden_field(
        &self,
        (key, label): (&'static str, &'static str),
        field: &SecretInput,
        of: fn(&mut Self) -> &mut SecretInput,
        (show, submit): (Action, Action),
    ) -> El {
        let c = self.data.colors;
        let hidden = !field.is_revealed();
        row()
            .grow(1.)
            .shrink()
            .min_w(0.)
            .h(32.)
            .pl(10.)
            .pr(2.)
            .center_y()
            .radius(c.round(8.))
            .border(1., if field.is_focused() { c.signal } else { c.line })
            .fill(c.background.alpha(0.4))
            .child(
                secret_input(field, LABEL)
                    .key(key)
                    .label(label)
                    .placeholder(label, c.muted)
                    .color(c.text)
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .on_secret_edit(of)
                    .on_submit(move |s: &mut Self, tx| {
                        s.act(submit.clone(), tx);
                    }),
            )
            .child(small(
                format!("{key}-show"),
                if hidden { "Show" } else { "Hide" },
                if hidden { Icon::Eye } else { Icon::EyeOff },
                c,
                show,
            ))
    }

    pub fn password_card(&self, top: f32) -> Option<El> {
        let asked = self.keep.waiting.first()?;
        let c = self.data.colors;
        let title = match asked.kind {
            Asks::Value => "An agent needs a password",
            Asks::Use => "An agent wants to use a password",
        };
        let card = c
            .popover(col().key("password-ask").w(WIDTH))
            .role("dialog")
            .label(title)
            .padding(16.)
            .gap(12.)
            .child(
                row()
                    .center_y()
                    .gap(9.)
                    .child(Icon::Key.draw(16., c.signal))
                    .child(text(title).font(TITLE).color(c.text)),
            )
            .child(self.asked_for(asked))
            .children((asked.kind == Asks::Value).then(|| self.answer_form()))
            .child(self.answer_buttons(asked));
        Some(
            row()
                .key("password-place")
                .pin(None, Some(top), Some(16.), None)
                .child(self.paced(card, Transition::move_edge(Edge::Top))),
        )
    }

    fn asked_for(&self, asked: &Waiting) -> El {
        let c = self.data.colors;
        let mut words = col().gap(3.).child(
            text(asked.item.title().to_owned())
                .font(TITLE)
                .color(c.text)
                .wrap_anywhere(),
        );
        let reason = asked.reason.trim();
        let lines = [reason, asked.item.username.as_str()];
        for line in lines.into_iter().filter(|l| !l.is_empty()) {
            let line = line.to_owned();
            words = words.child(text(line).font(LABEL).color(c.muted).wrap_anywhere());
        }
        let left = self.keep.waiting.len().saturating_sub(1);
        if left > 0 {
            let more = format!("{left} more after this one.");
            words = words.child(text(more).font(CAPTION).color(c.muted));
        }
        words
    }

    fn answer_form(&self) -> El {
        let c = self.data.colors;
        let answer = &self.keep.answer;
        col()
            .gap(10.)
            .child(row().child(self.secret_field(
                ("password-answer", "Password or key"),
                &answer.value,
                |s| &mut s.keep.answer.value,
                (Input::AnswerShow, Input::Give),
            )))
            .child(row().child(self.lives("answer-life", Some(answer.hours), Input::AnswerLife)))
            .child(trust_line(
                "answer-trust",
                answer.trusted,
                c,
                Input::AnswerTrust(!answer.trusted),
            ))
            .child(
                text("It goes to keep. The agent uses it by name and never sees it.")
                    .font(CAPTION)
                    .color(c.muted)
                    .wrap(),
            )
    }

    fn answer_buttons(&self, asked: &Waiting) -> El {
        let c = self.data.colors;
        let (no, yes) = match asked.kind {
            Asks::Value => ("Not now", "Save"),
            Asks::Use => ("Deny", "Allow once"),
        };
        row()
            .gap(8.)
            .child(el().grow(1.))
            .child(outline("password-refuse", no, c, Action::Keep(Input::Refuse)).h(32.))
            .child(primary("password-give", yes, c, Action::Keep(Input::Give)))
    }
}

/// Whether agents may use a password without asking every time.
pub(super) fn trust_line(key: &'static str, on: bool, c: crate::theme::Colors, input: Input) -> El {
    let label = "Agents use it without asking";
    row()
        .center_y()
        .gap(10.)
        .child(
            text(label)
                .font(LABEL)
                .color(c.text)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .wrap(),
        )
        .child(toggle(key, label, on, c, Action::Keep(input)))
}
