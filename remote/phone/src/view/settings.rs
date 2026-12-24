//! The phone's few settings, in T3 Code's grouped cards.
use super::{
    Icon, Room, Style,
    apple::{BAR, Bar, Group, Item},
    scroll, viewport,
};
use crate::{State, aside::Look};
use rune::{El, Tx, col, el, row};

const LOOKS: [(Look, &str); 3] = [
    (Look::System, "System"),
    (Look::Light, "Light"),
    (Look::Dark, "Dark"),
];

impl Style<'_> {
    pub(super) fn setting(&self, icon: Icon, name: &str, end: El) -> El {
        self.setting_line(icon.draw(20., self.text), name, Some(end))
    }

    pub(super) fn setting_line(&self, icon: El, name: &str, end: Option<El>) -> El {
        row()
            .w_full()
            .min_h(49.)
            .px(16.)
            .gap(13.)
            .center_y()
            .child(icon)
            .child(self.words(name, 16., 400.).grow(1.))
            .children(end)
    }

    pub(super) fn value(&self, words: &str) -> El {
        self.small(words).max_w(190.).max_lines(1).truncate()
    }

    fn looks(&self, s: &State) -> El {
        let choice = self.segments("look", &LOOKS, s.aside.look, wear);
        self.group([col().w_full().padding(10.).child(choice)])
    }

    /// The same page as the system's own list.
    fn listed_settings(&self, s: &State, room: Room) -> El {
        let mut groups = Vec::new();
        if !s.error.is_empty() {
            let trouble = Item::still("trouble", s.error.clone());
            groups.push(Group::of([trouble
                .when("danger", true)
                .when("still", true)]));
        }
        let looks = LOOKS.map(|(look, name)| {
            let key = format!("look-{}", name.to_lowercase());
            Item::new(key, name, move |s, tx| wear(s, look, tx))
                .always()
                .when("ticked", s.aside.look == look)
        });
        let choice = Item::still("look", "Appearance").choices(looks.into());
        groups.push(self.computers(s).title("Computers"));
        groups.push(
            Group::named("Appearance", [choice])
                .note(format!("BooCode {}", env!("CARGO_PKG_VERSION"))),
        );
        let list = self.list(
            "home/settings",
            (room.top + BAR, room.bottom + 84.),
            &groups,
        );
        let bar = Bar {
            title: "Settings".into(),
            ..Bar::default()
        };
        let whole = Some(0.);
        let page = el().w_full().h_full().child(list).child(
            col()
                .w_full()
                .pt(room.top)
                .child(self.nav("home/nav", &bar))
                .pin(whole, whole, whole, None),
        );
        self.tabbed(s, room, page)
    }

    pub fn settings(&self, s: &State, room: Room) -> El {
        if self.native.is_some() {
            return self.listed_settings(s, room);
        }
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
            .child(self.drawn(vec![self.computers(s)]))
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

fn wear(s: &mut State, look: Look, _: &mut Tx) {
    s.aside.look = look;
    if crate::look::save(look).is_err() {
        s.error = "This phone could not remember that.".into();
    }
}
