//! The buttons and the mark. The same icon stands for the terminal app
//! everywhere, and a plain terminal stays the sign of a shell.
use super::Input;
use crate::{
    Action, Studio, Target, Thread,
    controls::{Icon, small},
    side::Tab,
};
use omarchycode::seat::Place;
use rune::El;

const OPEN: &str = "Open in terminal";
const BACK: &str = "Bring back from terminal";

impl Studio {
    /// Moves a pane to the terminal app, or takes its thread back.
    pub fn popout_button(&self, number: u8) -> El {
        let c = self.data.colors;
        let thread = self.pane(number).and_then(|p| p.target.thread);
        let there = thread.is_some_and(|id| self.popped(id));
        let label = if there { BACK } else { OPEN };
        let button = small(
            format!("pane-{number}/popout"),
            label,
            Icon::Popout,
            c,
            self.popout_action(number),
        );
        let place = thread.map(Place::Thread);
        button
            .help(self.keys.hint(label, "popout"))
            .fill(if there { c.tint } else { c.text.alpha(0.) })
            .disabled(place.is_some_and(|place| self.leaves(place)))
    }

    fn leaves(&self, place: Place) -> bool {
        self.popout.going.as_ref().is_some_and(|g| g.place == place)
    }

    /// What the button and the shortcut do for a pane right now.
    pub fn popout_action(&self, number: u8) -> Action {
        let thread = self.pane(number).and_then(|p| p.target.thread);
        let there = thread.filter(|id| self.popped(*id));
        match there.and_then(|id| self.thread(id)) {
            Some(thread) => Self::back_action(thread),
            None => Action::Popout(Input::Pane(number)),
        }
    }

    pub fn back_action(thread: &Thread) -> Action {
        Action::Popout(Input::Back(Target {
            project: thread.project,
            thread: Some(thread.id),
            parent: None,
        }))
    }

    /// A click in the list. A thread in a terminal comes back with its draft.
    pub fn open_action(&self, target: Target) -> Action {
        if target.thread.is_some_and(|id| self.popped(id)) {
            Action::Popout(Input::Back(target))
        } else {
            Action::Select(target)
        }
    }

    fn page_button(&self, key: &str, input: Input, place: Place) -> El {
        let c = self.data.colors;
        small(key.to_owned(), OPEN, Icon::Popout, c, Action::Popout(input))
            .disabled(self.leaves(place))
    }

    pub fn popout_usage(&self) -> El {
        self.page_button("usage-popout", Input::Usage, Place::Usage)
    }

    /// Only the changes are a page there. It stands last, so the tabs stay
    /// where they are when it goes.
    pub fn popout_changes(&self) -> Option<El> {
        (self.side_tab() == Some(Tab::Changes))
            .then(|| self.page_button("changes-popout", Input::Changes, Place::Changes))
    }

    /// Says on a card that the thread is open in a terminal.
    pub fn popout_mark(&self, thread: i64) -> Option<El> {
        let ink = self.data.colors.muted;
        self.popped(thread)
            .then(|| Icon::Popout.draw(12., ink).help("Open in a terminal"))
    }
}
