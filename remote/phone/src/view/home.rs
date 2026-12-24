//! The threads: the page the phone opens on.
use super::{Icon, Room, Style, logo, scroll, viewport};
use crate::{
    Page, State,
    agents::{self, Agent},
    aside::{Sheet, Shown, Tab},
    fleet::ids,
    pocket::Flag,
};
use rune::{Color, El, PointerEvent, Tx, col, el, row, text, text_input};

/// Rows shown before "More" is tapped.
const FIRST: usize = 60;
const TABS: [(Tab, Icon, &str); 4] = [
    (Tab::Threads, Icon::Chats, "Threads"),
    (Tab::Pulls, Icon::Pull, "Pull requests"),
    (Tab::Usage, Icon::Usage, "Usage"),
    (Tab::Settings, Icon::Settings, "Settings"),
];

/// How a thread stands, by what matters most.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stand {
    Quiet,
    Working,
    Approval,
    Limited,
    Failed,
}

pub fn age(now: i64, at: i64) -> String {
    let whole = |s: i64, unit: i64| s.checked_div(unit).unwrap_or_default();
    match now.saturating_sub(at) {
        ..60 => "now".into(),
        s @ 60..3_600 => format!("{}m", whole(s, 60)),
        s @ 3_600..86_400 => format!("{}h", whole(s, 3_600)),
        s => format!("{}d", whole(s, 86_400)),
    }
}

fn stand(s: &State, agent: &Agent<'_>) -> Stand {
    let fact = s.fact(agent.thread.id);
    let has = |flag| fact.is_some_and(|f| f.has(flag));
    if agent.review || agent.children.reviews > 0 || has(Flag::Approval) {
        Stand::Approval
    } else if agent.thread.status == "running" || agent.children.running > 0 {
        Stand::Working
    } else if has(Flag::Limited) {
        Stand::Limited
    } else if fact.is_some_and(|f| f.trouble.is_some()) {
        Stand::Failed
    } else {
        Stand::Quiet
    }
}

/// The threads people started, the pinned and then the latest first.
fn listed(s: &State) -> Vec<Agent<'_>> {
    let find = s.aside.find.text.trim().to_lowercase();
    let mut rows: Vec<Agent<'_>> = agents::projects(&s.ws)
        .into_values()
        .flatten()
        .filter(|a| a.parent.is_none())
        .filter(|a| s.aside.project.is_none_or(|p| a.thread.project == p))
        .filter(|a| {
            let slot = ids::slot(a.thread.id);
            s.aside.computer.is_none_or(|c| c == slot)
        })
        .filter(|a| {
            let fact = s.fact(a.thread.id);
            let empty = fact.is_some_and(|f| f.has(Flag::Blank));
            (!empty || s.saved.contains_key(&a.thread.id))
                && if s.aside.finding && !find.is_empty() {
                    a.thread.title.to_lowercase().contains(&find)
                        || project_name(s, a.thread.project)
                            .to_lowercase()
                            .contains(&find)
                } else {
                    s.aside.shown.takes(fact)
                }
        })
        .collect();
    rows.sort_by_key(|a| {
        let fact = s.fact(a.thread.id);
        let pinned = fact.is_some_and(|f| f.has(Flag::Pinned));
        let active = fact.and_then(|f| f.active).unwrap_or_default();
        std::cmp::Reverse((pinned, active, a.thread.id))
    });
    rows
}

pub fn project_name(s: &State, id: i64) -> &str {
    s.ws.projects
        .iter()
        .find(|p| p.id == id)
        .map_or("", |p| p.name.as_str())
}

impl Style {
    pub fn threads(&self, s: &State, room: Room) -> El {
        let mut page = col()
            .w_full()
            .h_full()
            .pt(room.top)
            .child(if s.aside.finding {
                self.find_bar(s)
            } else {
                self.home_bar(s)
            });
        if !s.aside.finding {
            page = page.child(self.filters(s));
        }
        if !s.error.is_empty() {
            page = page.child(col().w_full().px(20.).pb(8.).child(self.trouble(&s.error)));
        }
        self.tabbed(s, room, page.child(self.thread_list(s, room)))
    }

    /// A tab's page with the bar floating over it.
    pub fn tabbed(&self, s: &State, room: Room, page: El) -> El {
        let mut whole = el().w_full().h_full().child(page);
        if !room.keyboard {
            whole = whole.child(self.tab_bar(s, room).pin(
                Some(0.),
                None,
                Some(0.),
                Some((room.bottom - 13.).max(12.)),
            ));
        }
        whole
    }

    fn tab_bar(&self, s: &State, room: Room) -> El {
        let mut tabs = row()
            .w((room.width - 113.).clamp(220., 304.))
            .h(62.)
            .padding(4.)
            .center_y();
        for (tab, icon, name) in TABS {
            let on = s.aside.tab == tab;
            let mut item = self
                .press(
                    format!("tab-{}", name.to_lowercase()),
                    name,
                    move |s, tx| {
                        s.open_tab(tab, tx);
                    },
                )
                .grow(1.)
                .h(54.)
                .center()
                .radius(27.)
                .child(icon.draw(23., if on { self.blue } else { self.text }));
            if on {
                item = item.fill(self.track);
            }
            tabs = tabs.child(item);
        }
        let mut bar = row()
            .w_full()
            .justify_center()
            .gap(11.)
            .child(self.frost(tabs, 31.));
        if s.ws.control {
            let new = self
                .press("compose", "New thread", State::start_page)
                .w(62.)
                .h(62.)
                .center()
                .child(Icon::New.draw(23., self.text));
            bar = bar.child(self.frost(new, 31.));
        }
        bar
    }

    /// The name of a tab's page, with room for a button.
    pub fn head(&self, title: &str) -> El {
        row()
            .w_full()
            .h(44.)
            .px(20.)
            .center_y()
            .child(self.words(title, 18., 600.).grow(1.))
    }

    fn home_bar(&self, s: &State) -> El {
        let name = if s.aside.offline {
            row()
                .center_y()
                .gap(10.)
                .child(self.pulse(9., self.warn))
                .child(self.words("Reconnecting…", 17., 600.))
        } else {
            row()
                .center_y()
                .label_static("BooCode")
                .child(logo::brand(27., None))
                .child(self.words("Boo", 21., 700.).pl(7.))
                .child(self.words("Code", 21., 400.).color(self.muted))
        };
        row()
            .w_full()
            .h(44.)
            .px(20.)
            .center_y()
            .child(name)
            .child(el().grow(1.))
            .child(self.round("find", "Search threads", Icon::Search, |s, tx| {
                s.aside.finding = true;
                s.aside.find.clear();
                tx.focus("find-text", false);
            }))
    }

    fn find_bar(&self, s: &State) -> El {
        let field = text_input(&s.aside.find, self.font(16., 400.))
            .key("find-text")
            .label("Search threads")
            .color(self.text)
            .placeholder("Search threads", self.muted)
            .single_line()
            .max_len(200)
            .grow(1.)
            .on_edit(|s: &mut State| &mut s.aside.find);
        let glass = row()
            .h(44.)
            .px(14.)
            .gap(9.)
            .center_y()
            .child(Icon::Search.draw(18., self.muted))
            .child(field);
        row()
            .w_full()
            .px(20.)
            .pb(10.)
            .gap(10.)
            .center_y()
            .child(self.frost(glass, 22.).grow(1.).min_w(0.).shrink())
            .child(self.round("find-close", "Close search", Icon::X, |s, _| {
                s.aside.finding = false;
                s.aside.find.clear();
            }))
    }

    fn pill(
        &self,
        key: &str,
        name: &str,
        lead: Option<El>,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let pill = self.press(key, name, action).child(
            row()
                .h(30.)
                .px(12.)
                .gap(6.)
                .center_y()
                .children(lead)
                .child(self.small(name).max_lines(1).max_w(150.).truncate())
                .child(Icon::Down.draw(13., self.muted)),
        );
        self.frost(pill, 15.)
    }

    fn filters(&self, s: &State) -> El {
        let project = s
            .aside
            .project
            .map_or("All projects", |id| project_name(s, id));
        let computer = super::computers::shown_name(s);
        let dot = el().w(7.).h(7.).radius(3.5).fill(self.light(s));
        row()
            .key("filters")
            .w_full()
            .px(20.)
            .pt(12.)
            .pb(8.)
            .gap(7.)
            .scroll_x()
            .child(self.pill("computer", &computer, Some(dot), |s, tx| {
                s.show_sheet(Sheet::Computers, tx);
            }))
            .child(self.pill("project-filter", project, None, |s, tx| {
                s.show_sheet(Sheet::Projects, tx);
            }))
            .child(
                self.pill("shown-filter", s.aside.shown.name(), None, |s, tx| {
                    s.show_sheet(Sheet::Shown, tx);
                }),
            )
    }

    fn thread_list(&self, s: &State, room: Room) -> El {
        let rows = listed(s);
        let limit = FIRST.saturating_add(s.aside.rows);
        let mut list = scroll("projects", false).pb(if room.keyboard {
            room.bottom
        } else {
            room.bottom + 84.
        });
        for agent in rows.iter().take(limit) {
            list = list.child(self.thread_row(s, agent));
        }
        if rows.len() > limit {
            list = list.child(
                self.button("more-threads", "More", false, |s| {
                    s.aside.rows = s.aside.rows.saturating_add(FIRST);
                })
                .self_center()
                .mt(14.),
            );
        }
        if rows.is_empty() {
            let words = if s.aside.finding {
                "Nothing found"
            } else if s.aside.shown == Shown::Active {
                "No threads yet"
            } else {
                "Nothing here"
            };
            list = list.child(self.nothing(Icon::Chats, words));
        }
        viewport(list)
    }

    /// A page with nothing on it.
    pub fn nothing(&self, icon: Icon, words: &str) -> El {
        col()
            .w_full()
            .pt(150.)
            .gap(12.)
            .items_center()
            .child(icon.draw(28., self.muted))
            .child(self.small(words))
    }

    fn project_icon(&self, s: &State, project: i64) -> El {
        let name = project_name(s, project);
        if name.is_empty() || s.loose(project) {
            Icon::Chats.draw(20., self.muted)
        } else {
            self.letters(name, 20.)
        }
    }

    fn thread_row(&self, s: &State, agent: &Agent<'_>) -> El {
        let id = agent.thread.id;
        let stand = stand(s, agent);
        let title = match agent.thread.title.as_str() {
            "" => "New thread",
            title => title,
        };
        let body = col()
            .grow(1.)
            .min_w(0.)
            .shrink()
            .gap(2.)
            .child(self.first_line(s, agent, title, stand))
            .child(self.second_line(s, agent, stand));
        let inside = row()
            .w_full()
            .pt(10.)
            .pb(8.)
            .pr(20.)
            .gap(9.)
            .items_start()
            .child(
                col()
                    .pt(1.)
                    .child(self.project_icon(s, agent.thread.project)),
            )
            .child(body);
        col()
            .key(format!("thread-{id}"))
            .role("button")
            .label(format!("{title}, {}", stand_name(stand)))
            .w_full()
            .pl(20.)
            .press_fill(self.group)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                tx.blur();
                s.select_agent(id);
            })
            .on_long_press(move |s: &mut State, _: PointerEvent, tx: &mut Tx| {
                tx.haptic(rune::Haptic::Impact(rune::ImpactStrength::Medium));
                s.show_sheet(Sheet::Thread(id), tx);
            })
            .child(inside)
            .child(el().w_full().h(1.).fill(self.line))
    }

    fn first_line(&self, s: &State, agent: &Agent<'_>, title: &str, stand: Stand) -> El {
        let fact = s.fact(agent.thread.id);
        let unread = fact.is_some_and(|f| f.has(Flag::Unread));
        let loud = unread || !matches!(stand, Stand::Quiet | Stand::Working);
        let name = text(title.to_owned())
            .font(self.font(16., if loud { 600. } else { 400. }))
            .color(if loud {
                self.text
            } else {
                self.text.alpha(0.82)
            })
            .grow(1.)
            .min_w(0.)
            .shrink()
            .max_lines(2);
        let mut line = row().w_full().gap(8.).items_start().child(name);
        let mut end = row().h(22.).gap(6.).center_y();
        if fact.is_some_and(|f| f.has(Flag::Pinned)) {
            end = end.child(Icon::Pin.draw(12., self.muted));
        }
        end = match stand {
            Stand::Working => end
                .child(self.pulse(8., self.blue))
                .child(self.label("Working", self.blue)),
            Stand::Approval => end.child(self.label("Approval", self.warn)),
            Stand::Limited => end
                .child(Icon::Alert.draw(14., self.warn))
                .child(self.label("Limited", self.warn)),
            Stand::Failed => end.child(self.label("Error", self.danger)),
            Stand::Quiet => match fact.and_then(|f| f.active) {
                Some(at) => end.child(self.small(age(s.ws.desk.now, at))),
                None => end,
            },
        };
        if unread && stand == Stand::Quiet {
            end = end.child(el().w(8.).h(8.).radius(4.).fill(self.blue));
        }
        line = line.child(end);
        line
    }

    fn label(&self, words: &str, color: Color) -> El {
        self.words(words, 14., 600.).color(color)
    }

    fn second_line(&self, s: &State, agent: &Agent<'_>, stand: Stand) -> El {
        let fact = s.fact(agent.thread.id);
        let trouble = fact
            .and_then(|f| f.trouble.as_deref())
            .filter(|_| matches!(stand, Stand::Limited | Stand::Failed));
        let mut line = row().w_full().h(20.).gap(9.).center_y();
        line = match trouble {
            Some(words) => line.child(
                text(words.lines().next().unwrap_or_default().to_owned())
                    .font(self.font(13., 400.))
                    .color(if stand == Stand::Limited {
                        self.warn
                    } else {
                        self.danger
                    })
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .max_lines(1)
                    .truncate(),
            ),
            None if s.several() => {
                let name = s.machine_of(agent.thread.id).map_or("", |m| &m.name);
                line.child(self.words(name, 13., 400.).color(self.muted).grow(1.))
            }
            None => line.child(el().grow(1.)),
        };
        if s.saved.contains_key(&agent.thread.id) {
            line = line.child(Icon::Edit.draw(13., self.muted));
        }
        if let Some(fact) = fact {
            if fact.tasks > 0 {
                let count = format!("{}/{}", fact.done, fact.tasks);
                line = line.child(self.chip(Icon::Tasks, &count, self.muted));
            }
            if let Some(pull) = &fact.pull {
                let color = match pull.as_str() {
                    "merged" => self.purple(),
                    "closed" => self.danger,
                    _ => self.good,
                };
                line = line.child(Icon::Pull.draw(13., color));
            }
        }
        if agent.children.total > 0 {
            let count = agent.children.total.to_string();
            line = line.child(self.chip(Icon::Branch, &count, self.muted));
        }
        line.child(self.mark(s.command(&agent.thread.provider), 15.))
    }

    pub fn purple(&self) -> Color {
        Color::srgb(if self.dark { 0x00a7_8bfa } else { 0x007c_3aed })
    }

    fn chip(&self, icon: Icon, words: &str, color: Color) -> El {
        row()
            .gap(4.)
            .center_y()
            .child(icon.draw(13., color))
            .child(self.words(words, 13., 400.).color(color))
    }

    /// A computer that let this phone in only to look.
    pub fn looking(&self, s: &State) -> Option<El> {
        (s.page == Page::Chat && !s.ws.control).then(|| self.small("View only").self_center())
    }
}

const fn stand_name(stand: Stand) -> &'static str {
    match stand {
        Stand::Quiet => "idle",
        Stand::Working => "working",
        Stand::Approval => "needs approval",
        Stand::Limited => "limited",
        Stand::Failed => "failed",
    }
}
