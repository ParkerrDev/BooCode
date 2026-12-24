//! Room for a long prompt: the composer takes its whole pane. There Enter
//! starts a new line and Ctrl+Enter sends.
use crate::{
    Action, Pane, PaneAction, Studio,
    controls::{CAPTION, Icon, small},
};
use omarchycode::Target;
use rune::{El, Tx, row, text};

/// The pane whose composer is tall, and what it was opened for.
#[derive(Default)]
pub struct State(Option<(u8, Target)>);

impl Studio {
    pub fn is_tall(&self, pane: &Pane) -> bool {
        self.tall.0 == Some((pane.number, pane.target))
    }

    pub fn toggle_tall(&mut self, number: u8, tx: &mut Tx) {
        let Some(target) = self.pane(number).map(|p| p.target) else {
            return;
        };
        let next = Some((number, target));
        self.tall.0 = if self.tall.0 == next { None } else { next };
        self.focus_pane(number, tx);
        tx.animated();
    }

    /// Back to the usual composer, if it was tall.
    pub fn shrink_composer(&mut self) -> bool {
        self.tall.0.take().is_some()
    }

    /// Escape shrinks it, once nothing else is open.
    pub fn shrink_first(&mut self, tx: &mut Tx) -> bool {
        let shrinks = self.panel.is_none() && self.shrink_composer();
        if shrinks {
            tx.animated();
        }
        shrinks
    }

    /// Takes the height that is left when the pane's composer is tall.
    pub fn stretched(&self, pane: &Pane, part: El) -> El {
        if self.is_tall(pane) {
            part.h(0.).min_h(0.).grow(1.).shrink()
        } else {
            part
        }
    }

    /// The prompt in use has something to refine.
    pub fn can_refine(&self, pane: &Pane) -> bool {
        pane.number == self.active.number
            && !pane.draft.text.trim().is_empty()
            && !self.extend.hides("refine")
    }

    /// At the top right of what is written, away from the tools below it.
    pub fn tall_button(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let tall = self.is_tall(pane);
        let (label, icon) = if tall {
            ("Shrink the prompt", Icon::Restore)
        } else {
            ("Expand the prompt", Icon::Expand)
        };
        let send = if cfg!(target_os = "macos") {
            "⌘ Enter to send"
        } else {
            "Ctrl+Enter to send"
        };
        let button = small(
            format!("pane-{n}/expand"),
            label,
            icon,
            c,
            Action::InPane(n, PaneAction::Tall),
        )
        .help(self.keys.hint(label, "expand"))
        .w(24.)
        .h(24.);
        row()
            .center_y()
            .gap(2.)
            .pin(None, Some(0.), Some(0.), None)
            .children(tall.then(|| text(send).font(CAPTION).color(c.muted).px(4.)))
            .children(self.can_refine(pane).then(|| self.refine_button(n)))
            .child(button)
    }
}
