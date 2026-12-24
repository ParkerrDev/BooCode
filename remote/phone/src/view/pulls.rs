//! The pull requests of your projects.
use super::{
    Icon, Room, Style,
    apple::{BAR, Bar, Item},
    home::age,
    scroll, viewport,
};
use crate::{
    Query, State,
    pocket::{Pull, Pulls},
};
use rune::{Color, El, Tx, col, el, row, text};

const ROWS: usize = 100;

impl Style<'_> {
    pub fn pulls(&self, s: &State, room: Room) -> El {
        let filter = self.segments(
            "pulls",
            &[(true, "Open"), (false, "All")],
            s.aside.open_pulls,
            |s, open, _| s.aside.open_pulls = open,
        );
        if self.native.is_some() {
            let again = Item::new("pulls-refresh", "Refresh", |s, _| s.ask(Query::Pulls));
            let bar = Bar {
                title: "Pull requests".into(),
                trailing: vec![again.icon(Icon::Refresh)],
                ..Bar::default()
            };
            let head = room.top + BAR + 44.;
            let bars = col()
                .w_full()
                .child(self.nav("home/nav", &bar))
                .child(col().w_full().px(16.).child(filter));
            let page = self.under(room, head + 10., self.pull_list(s, room, head + 4.), bars);
            return self.tabbed(s, room, page);
        }
        let head = self.head("Pull requests").child(self.round(
            "pulls-refresh",
            "Refresh",
            Icon::Refresh,
            |s, _| s.ask(Query::Pulls),
        ));
        let page = col()
            .w_full()
            .h_full()
            .pt(room.top)
            .child(head)
            .child(col().w_full().px(20.).pt(12.).pb(6.).child(filter))
            .child(self.pull_list(s, room, 0.));
        self.tabbed(s, room, page)
    }

    fn pull_list(&self, s: &State, room: Room, top: f32) -> El {
        let list = scroll("pulls-list", false).pt(top).pb(room.bottom + 84.);
        viewport(match &s.aside.pulls {
            None => list.child(self.nothing(Icon::Pull, "Loading…")),
            Some(Pulls {
                note: Some(note), ..
            }) => list.child(self.nothing(Icon::Pull, note)),
            Some(pulls) => {
                let shown: Vec<_> = pulls
                    .rows
                    .iter()
                    .filter(|p| !s.aside.open_pulls || matches!(p.state.as_str(), "open" | "draft"))
                    .take(ROWS)
                    .map(|p| self.pull(p, pulls.now))
                    .collect();
                let none = if s.aside.open_pulls {
                    "None open"
                } else {
                    "No pull requests"
                };
                if shown.is_empty() {
                    list.child(self.nothing(Icon::Pull, none))
                } else {
                    list.children(shown)
                }
            }
        })
    }

    fn pull(&self, p: &Pull, now: i64) -> El {
        let url = p.url.clone();
        let color = match p.state.as_str() {
            "merged" => self.purple(),
            "closed" => self.danger,
            "draft" => self.muted,
            _ => self.good,
        };
        let body = col()
            .grow(1.)
            .min_w(0.)
            .shrink()
            .gap(3.)
            .child(self.pull_place(p, now))
            .child(
                text(p.title.clone())
                    .font(self.font(16., 500.))
                    .color(self.text)
                    .w_full()
                    .max_lines(2),
            )
            .child(self.pull_facts(p));
        col()
            .key(format!("pull-{}-{}", p.repo, p.number))
            .role("button")
            .label(format!("{}, {}", p.title, p.state))
            .w_full()
            .pl(20.)
            .press_fill(self.group)
            .on_press(move |s: &mut State, tx: &mut Tx| s.browse(&url, tx))
            .child(
                row()
                    .w_full()
                    .py(11.)
                    .pr(20.)
                    .gap(10.)
                    .items_start()
                    .child(Icon::Pull.draw(18., color))
                    .child(body),
            )
            .child(el().w_full().h(1.).fill(self.line))
    }

    fn pull_place(&self, p: &Pull, now: i64) -> El {
        let quiet = |words: String| self.words(words, 13., 400.).color(self.muted);
        row()
            .w_full()
            .gap(6.)
            .center_y()
            .child(
                quiet(format!("{} #{}", p.repo, p.number))
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .max_lines(1)
                    .truncate(),
            )
            .child(quiet(age(now, p.updated)))
    }

    fn pull_facts(&self, p: &Pull) -> El {
        let mut line = row().w_full().gap(6.).center_y().min_h(20.);
        for (name, color) in p.labels.iter().take(3) {
            let ink = color.map_or(self.muted, Color::srgb);
            line = line.child(
                row()
                    .h(20.)
                    .px(8.)
                    .gap(5.)
                    .center_y()
                    .radius(10.)
                    .fill(self.group)
                    .child(el().w(7.).h(7.).radius(3.5).fill(ink))
                    .child(self.words(name, 12., 400.).color(self.muted).max_lines(1)),
            );
        }
        line = line.child(el().grow(1.));
        line = match p.checks.as_deref() {
            Some("passing") => line.child(Icon::Check.draw(14., self.good)),
            Some("failing") => line.child(Icon::X.draw(14., self.danger)),
            Some(_) => line.child(Icon::Clock.draw(14., self.warn)),
            None => line,
        };
        line.child(
            self.words(format!("+{}", p.added), 13., 400.)
                .color(self.good),
        )
        .child(
            self.words(format!("-{}", p.removed), 13., 400.)
                .color(self.danger),
        )
    }
}
