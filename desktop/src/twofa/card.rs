//! The card that asks for the master password while an agent waits for a code,
//! and the fields it shares with the page.
use super::{Input, Studio};
use crate::{
    Action,
    controls::{CAPTION, Icon, LABEL, TITLE, primary},
    settings::rows::outline,
};
use rune::{Edge, El, Transition, col, el, row, text};

impl Studio {
    pub fn twofa_card(&self, top: f32) -> Option<El> {
        let state = &self.twofa;
        if !state.wanted || !state.locked() || self.twofa_open() {
            return None;
        }
        let c = self.data.colors;
        let card = c
            .popover(col().key("twofa-ask"))
            .w(372.)
            .padding(16.)
            .gap(12.)
            .child(
                row()
                    .center_y()
                    .gap(9.)
                    .child(Icon::Code.draw(16., c.signal))
                    .child(
                        text("An agent needs a two-factor code")
                            .font(TITLE)
                            .color(c.text),
                    ),
            )
            .child(self.twofa_words("Your vault is locked. Unlock it and ask the agent to go on."))
            .child(self.master_field())
            .children(self.twofa_problem())
            .child(self.remember_line())
            .child(
                row()
                    .gap(8.)
                    .child(el().grow(1.))
                    .child(outline("twofa-later", "Not now", c, act(Input::Later)).h(32.))
                    .child(primary("twofa-unlock", "Unlock", c, act(Input::Unlock))),
            );
        Some(
            row()
                .key("twofa-place")
                .pin(None, Some(top), Some(16.), None)
                .child(self.paced(card, Transition::move_edge(Edge::Top))),
        )
    }

    pub(super) fn twofa_words(&self, words: &str) -> El {
        text(words.to_owned())
            .font(LABEL)
            .color(self.data.colors.muted)
            .wrap()
    }

    pub(super) fn master_field(&self) -> El {
        row().child(self.hidden_field(
            ("twofa-password", "Master password"),
            &self.twofa.password,
            |s| &mut s.twofa.password,
            (act(Input::Show), act(Input::Unlock)),
        ))
    }

    pub(super) fn remember_line(&self) -> El {
        let c = self.data.colors;
        let on = self.twofa.keyring.chosen;
        let title = "Open it by itself when I log in";
        row()
            .center_y()
            .gap(10.)
            .child(self.twofa_words(title).grow(1.).shrink().min_w(0.))
            .child(crate::settings::rows::toggle(
                "twofa-remember-new",
                title,
                on,
                c,
                act(Input::Remember(!on)),
            ))
    }

    pub(super) fn twofa_problem(&self) -> Option<El> {
        let c = self.data.colors;
        let why = self.twofa.problem.clone()?;
        Some(
            row()
                .key("twofa-problem")
                .gap(8.)
                .center_y()
                .child(Icon::Alert.draw(14., c.error))
                .child(
                    text(why)
                        .font(CAPTION)
                        .color(c.text)
                        .shrink()
                        .min_w(0.)
                        .wrap(),
                ),
        )
    }
}

pub(super) fn act(input: Input) -> Action {
    Action::Twofa(input)
}
