//! The phone's few settings, in T3 Code's grouped cards.
use super::{Icon, Room, Style, scroll, viewport};
use crate::{Page, State, aside::Look, net::Gateway};
use rune::{El, col, el, row};

const LOOKS: [(Look, &str); 3] = [
    (Look::System, "System"),
    (Look::Light, "Light"),
    (Look::Dark, "Dark"),
];

impl Style {
    fn setting(&self, icon: Icon, name: &str, end: El) -> El {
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

    fn value(&self, words: &str) -> El {
        self.small(words).max_w(190.).max_lines(1).truncate()
    }

    /// The computer, whether it answers, and what this phone may do there.
    fn computer(&self, s: &State) -> El {
        let name = match s.ws.desk.computer.as_str() {
            "" => "Computer",
            name => name,
        };
        let (light, words) = if s.aside.offline {
            (self.warn, "Reconnecting")
        } else {
            (self.good, "Connected")
        };
        let state = row()
            .gap(7.)
            .center_y()
            .child(el().w(8.).h(8.).radius(4.).fill(light))
            .child(self.value(words));
        let mut rows = vec![self.setting(Icon::Devices, name, state)];
        if let Some(Gateway::Home(home)) = &s.gateway {
            let place = home.addresses.first().map_or("", String::as_str);
            rows.push(self.setting(Icon::Link, "Address", self.value(place)));
        }
        let access = if s.ws.control { "Full" } else { "View only" };
        rows.push(self.setting(Icon::Shield, "Access", self.value(access)));
        self.group(rows)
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
        let leave = self
            .press("leave", "Forget this computer", |s, _| {
                s.page = Page::Projects;
                s.back();
            })
            .w_full()
            .min_h(49.)
            .center()
            .child(
                self.words("Forget this computer", 16., 400.)
                    .color(self.danger),
            );
        let mut list = scroll("settings", false).px(16.).pb(room.bottom + 90.);
        if !s.error.is_empty() {
            list = list.child(self.trouble(&s.error).mt(6.));
        }
        let version = self
            .small(format!("BooCode {}", env!("CARGO_PKG_VERSION")))
            .self_center()
            .pt(18.);
        list = list
            .child(self.heading("Computer"))
            .child(self.computer(s))
            .child(self.heading("Appearance"))
            .child(self.looks(s))
            .child(el().h(22.))
            .child(self.group([leave]))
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
