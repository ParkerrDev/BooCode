//! The phone's few settings, in T3 Code's grouped cards.
use super::{Icon, Room, Style, scroll, viewport};
use crate::{State, aside::Look};
use rune::{El, col, row};

const LOOKS: [(Look, &str); 3] = [
    (Look::System, "System"),
    (Look::Light, "Light"),
    (Look::Dark, "Dark"),
];

impl Style {
    pub(super) fn setting(&self, icon: Icon, name: &str, end: El) -> El {
        row()
            .w_full()
            .min_h(49.)
            .px(16.)
            .gap(13.)
            .center_y()
            .child(icon.draw(20., self.text))
            .child(self.words(name, 16., 400.).grow(1.))
            .child(end)
    }

    pub(super) fn value(&self, words: &str) -> El {
        self.small(words).max_w(190.).max_lines(1).truncate()
    }

    fn looks(&self, s: &State) -> El {
        let choice = self.segments("look", &LOOKS, s.aside.look, |s, look, _| {
            s.aside.look = look;
            if crate::look::save(look).is_err() {
                s.error = "This phone could not remember that.".into();
            }
        });
        self.group([col().w_full().padding(10.).child(choice)])
    }

    pub fn settings(&self, s: &State, room: Room) -> El {
        let mut list = scroll("settings", false).px(16.).pb(room.bottom + 90.);
        if !s.error.is_empty() {
            list = list.child(self.trouble(&s.error).mt(6.));
        }
        let version = self
            .small(format!("BooCode {}", env!("CARGO_PKG_VERSION")))
            .self_center()
            .pt(18.);
        list = list
            .child(self.heading("Computers"))
            .child(self.computers(s))
            .child(self.heading("Appearance"))
            .child(self.looks(s))
            .child(version);
        let page = col()
            .w_full()
            .h_full()
            .pt(room.top)
            .child(self.head("Settings"))
            .child(viewport(list));
        self.tabbed(s, room, page)
    }
}
