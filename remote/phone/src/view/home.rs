//! The threads: the page the phone opens on.
use super::{
    Icon, Room, Style,
    apple::{self, BAR, Bar, Item},
    computers::known_name,
    logo, scroll, sheets, viewport,
};
use crate::{
    Page, State,
    agents::{self, Agent},
    aside::{Sheet, Shown, Tab},
    fleet::ids,
    pocket::Flag,
};
use rune::{Color, El, PointerEvent, TextEdit, Tx, col, el, row, text, text_input};
use serde_json::json;

/// Rows shown before "More" is tapped.
const FIRST: usize = 60;
/// More projects than this are a sheet, not a menu.
const MENU: usize = 12;
const PILLS: f32 = 44.;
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

/// The threads people started, the latest first.
fn listed(s: &State) -> Vec<Agent<'_>> {
    let find = s.aside.find.text.trim().to_lowercase();
    let mut rows: Vec<Agent<'_>> = agents::projects(&s.ws)
        .into_values()
        .flatten()
        .filter(|a| a.parent.is_none())
        .filter(|a| {
            let at = a.thread.project;
            let chosen = |p| at == p || (s.loose(p) && s.loose(at));
            s.aside.project.is_none_or(chosen)
        })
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
        let active = s.fact(a.thread.id).and_then(|f| f.active);
        std::cmp::Reverse((active.unwrap_or_default(), a.thread.id))
    });
    rows
}

/// A project's name. A chat has none.
pub fn project_name(s: &State, id: i64) -> &str {
    let mut all = s.ws.projects.iter();
    all.find(|p| p.id == id && !s.loose(id))
        .map_or("", |p| p.name.as_str())
}

/// The same where something has to be chosen, so a chat needs a word too.
pub fn place_name(s: &State, id: i64) -> &str {
    if s.loose(id) {
        "Chat"
    } else {
        project_name(s, id)
    }
}

impl Style<'_> {
    pub fn threads(&self, s: &State, room: Room) -> El {
        if self.native.is_some() {
            let pills = if s.aside.finding { 0. } else { PILLS + 8. };
            let head = room.top + BAR + pills;
            let page = self.under(
                room,
                head + 10.,
                self.thread_list(s, room, head + 8.),
                self.home_bars(s),
            );
            return self.tabbed(s, room, page);
        }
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
        self.tabbed(s, room, page.child(self.thread_list(s, room, 2.)))
    }

    /// A tab's page with the bar floating over it.
    pub fn tabbed(&self, s: &State, room: Room, page: El) -> El {
        let whole = el().w_full().h_full().child(page);
        if room.keyboard {
            return whole;
        }
        if let Some(native) = self.native {
            let items = Self::tabs(s);
            self.teach(&items);
            let all: Vec<_> = items.iter().map(Item::json).collect();
            let bar = native.place("home/tabs", &json!({"kind": "tabs", "items": all}));
            let edge = Some(0.);
            return whole.child(bar.pin(edge, edge, edge, edge));
        }
        whole.child(self.tab_bar(s, room).pin(
            Some(0.),
            None,
            Some(0.),
            Some((room.bottom - 13.).max(12.)),
        ))
    }

    /// The system's tabs, with the button for a new thread set apart.
    fn tabs(s: &State) -> Vec<Item> {
        let mut all: Vec<Item> = TABS
            .into_iter()
            .map(|(tab, icon, name)| {
                let key = format!("tab-{}", name.to_lowercase());
                Item::new(key, name, move |s, tx| s.open_tab(tab, tx))
                    .always()
                    .icon(icon)
                    .when("ticked", s.aside.tab == tab)
            })
            .collect();
        if s.ws.control && boocode_native::glass() {
            all.push(Self::compose().when("apart", true));
        }
        all
    }

    fn compose() -> Item {
        Item::new("compose", "New thread", State::start_page).icon(Icon::New)
    }

    /// The name, the search and the filters over the threads.
    fn home_bars(&self, s: &State) -> El {
        let mut bar = Bar::default();
        if s.aside.finding {
            let find = Item::still("find-text", "Search threads").hears(|s, text, _| {
                s.aside.find = TextEdit::new(text);
            });
            bar.search = Some(self.typed(find, "find-text", &s.aside.find.text));
            let close = Item::new("find-close", "Close search", |s, _| {
                s.aside.finding = false;
                s.aside.find.clear();
            });
            bar.trailing.push(close.always().icon(Icon::X));
            return self.nav("home/nav", &bar);
        }
        // Older systems have no place of their own for it beside the tabs.
        if s.ws.control && !boocode_native::glass() {
            bar.trailing.push(Self::compose());
        }
        let find = Item::new("find", "Search threads", |s, tx| {
            s.aside.finding = true;
            s.aside.find.clear();
            s.focus("find-text", tx);
        });
        bar.trailing.push(find.always().icon(Icon::Search));
        let name = self
            .home_name(s)
            .h(44.)
            .pin(Some(20.), Some(0.), None, None);
        let top = el().w_full().child(name).child(self.nav("home/nav", &bar));
        let pills = self.together(("pills", "home/filters"), PILLS, &self.filter_items(s));
        col().w_full().child(top).child(pills)
    }

    fn filter_items(&self, s: &State) -> Vec<Item> {
        let open = |sheet| move |s: &mut State, tx: &mut Tx| s.show_sheet(sheet, tx);
        let glass = |item: Item| item.titled().when("small", true).with("style", "glass");
        let name = s
            .aside
            .project
            .map_or("All projects", |id| place_name(s, id));
        let mut project = Item::new("project-filter", name, open(Sheet::Projects));
        if s.ws.projects.len() <= MENU {
            project = project.menu(self.projects(s));
        }
        vec![
            glass(
                Item::still("computer", super::computers::shown_name(s))
                    .with("symbol", "circle.fill")
                    .when("dot", true)
                    .color("ink", self.light(s))
                    .menu(self.pick_computer(s)),
            ),
            glass(project),
            glass(Item::still("shown-filter", s.aside.shown.name()).menu(sheets::shown(s))),
        ]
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

    fn home_name(&self, s: &State) -> El {
        if s.aside.offline {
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
        }
    }

    fn home_bar(&self, s: &State) -> El {
        row()
            .w_full()
            .h(44.)
            .px(20.)
            .center_y()
            .child(self.home_name(s))
            .child(el().grow(1.))
            .child(self.round("find", "Search threads", Icon::Search, |s, tx| {
                s.aside.finding = true;
                s.aside.find.clear();
                s.focus("find-text", tx);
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
            .map_or("All projects", |id| place_name(s, id));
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

    fn thread_list(&self, s: &State, room: Room, top: f32) -> El {
        let rows = listed(s);
        let limit = FIRST.saturating_add(s.aside.rows);
        let mut list = scroll("projects", false)
            .px(12.)
            .pt(top)
            .gap(8.)
            .pb(if room.keyboard {
                room.bottom
            } else {
                room.bottom + 84.
            });
        if self.native.is_some() && !s.error.is_empty() {
            list = list.child(self.trouble(&s.error));
        }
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

    pub fn place_icon(&self, s: &State, project: i64, size: f32) -> El {
        match project_name(s, project) {
            "" => Icon::Chat.draw(size, self.muted),
            name => self.letters(name, size),
        }
    }

    /// A thread is a card in its project's color. The project is on the first
    /// line and the title under it. A chat has no project, so no such line.
    fn thread_row(&self, s: &State, agent: &Agent<'_>) -> El {
        let id = agent.thread.id;
        let stand = stand(s, agent);
        let title = match agent.thread.title.as_str() {
            "" => "New thread",
            title => title,
        };
        let project = project_name(s, agent.thread.project);
        let tone = (!project.is_empty()).then(|| self.tone(project));
        let mut body = col().w_full().px(14.).py(11.).gap(5.);
        let mut head = row().w_full().gap(8.).items_start();
        let name = self
            .card_title(s, id, title, stand)
            .grow(1.)
            .min_w(0.)
            .shrink();
        if let Some(tone) = tone {
            head = head
                .child(self.card_place(project, tone).children(self.branch(s, id)))
                .child(self.card_state(s, agent, stand));
            body = body.child(head).child(name);
        } else {
            head = head
                .child(col().pt(1.).child(Icon::Chat.draw(19., self.muted)))
                .child(name.grow(1.).min_w(0.).shrink())
                .child(self.card_state(s, agent, stand));
            body = body.child(head);
        }
        let card = self.tinted(body, tone);
        let card = if self.native.is_some() {
            card.system_context_menu(
                move |s: &State| apple::popup(&sheets::thread(s, id)),
                move |s: &mut State, key, tx| {
                    for group in sheets::thread(s, id) {
                        group.run(key, s, tx);
                    }
                },
            )
        } else {
            card.on_long_press(move |s: &mut State, _: PointerEvent, tx: &mut Tx| {
                tx.haptic(rune::Haptic::Impact(rune::ImpactStrength::Medium));
                s.show_sheet(Sheet::Thread(id), tx);
            })
        };
        card.key(format!("thread-{id}"))
            .role("button")
            .label(format!("{title}, {}", stand_name(stand)))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                tx.blur();
                s.select_agent(id);
            })
            .children(self.draft_line(s, id))
            .child(self.last_line(s, agent, stand))
    }

    fn card_place(&self, project: &str, tone: Color) -> El {
        let name = self
            .words(project, 13., 600.)
            .color(tone)
            .min_w(0.)
            .shrink()
            .max_lines(1)
            .truncate();
        row()
            .grow(1.)
            .min_w(0.)
            .shrink()
            .h(22.)
            .gap(7.)
            .center_y()
            .child(self.letters(project, 18.))
            .child(name)
    }

    fn tinted(&self, card: El, tone: Option<Color>) -> El {
        let (fill, edge, press) = tone.map_or((self.group, self.line, self.track), |tone| {
            (tone.alpha(0.09), tone.alpha(0.24), tone.alpha(0.2))
        });
        card.radius(18.)
            .fill(fill)
            .border(1., edge)
            .press_fill(press)
    }

    fn branch(&self, s: &State, id: i64) -> Option<El> {
        let branch = s.fact(id)?.branch.clone()?;
        Some(
            row()
                .gap(4.)
                .center_y()
                .min_w(0.)
                .shrink_by(3.)
                .child(Icon::Git.draw(12., self.muted))
                .child(
                    self.words(branch, 13., 400.)
                        .color(self.muted)
                        .min_w(0.)
                        .shrink()
                        .max_lines(1)
                        .truncate(),
                ),
        )
    }

    fn card_title(&self, s: &State, id: i64, title: &str, stand: Stand) -> El {
        let unread = s.fact(id).is_some_and(|f| f.has(Flag::Unread));
        let loud = unread || !matches!(stand, Stand::Quiet | Stand::Working);
        text(title.to_owned())
            .font(self.font(16., if loud { 600. } else { 500. }))
            .color(self.text)
            .max_lines(2)
    }

    /// Its state, or how long ago it was used.
    fn card_state(&self, s: &State, agent: &Agent<'_>, stand: Stand) -> El {
        let fact = s.fact(agent.thread.id);
        let unread = fact.is_some_and(|f| f.has(Flag::Unread));
        let mut end = row().h(22.).gap(6.).center_y();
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
        end
    }

    fn label(&self, words: &str, color: Color) -> El {
        self.words(words, 14., 600.).color(color)
    }

    /// What was typed there and not sent.
    fn draft_line(&self, s: &State, id: i64) -> Option<El> {
        let words = s.saved.get(&id)?.lines().find(|l| !l.trim().is_empty())?;
        let words: String = words.trim().chars().take(120).collect();
        Some(
            row()
                .w_full()
                .h(20.)
                .gap(7.)
                .center_y()
                .child(Icon::Edit.draw(13., self.warn))
                .child(self.cut(words, self.warn)),
        )
    }

    fn cut(&self, words: impl Into<String>, color: Color) -> El {
        text(words.into())
            .font(self.font(13., 400.))
            .color(color)
            .grow(1.)
            .min_w(0.)
            .shrink()
            .max_lines(1)
            .truncate()
    }

    /// Where it runs, or what went wrong, and what it is linked to.
    fn last_line(&self, s: &State, agent: &Agent<'_>, stand: Stand) -> El {
        let fact = s.fact(agent.thread.id);
        let trouble = fact
            .and_then(|f| f.trouble.as_deref())
            .filter(|_| matches!(stand, Stand::Limited | Stand::Failed));
        let mut line = row().w_full().h(20.).gap(9.).center_y();
        line = match trouble {
            Some(words) => {
                let ink = if stand == Stand::Limited {
                    self.warn
                } else {
                    self.danger
                };
                line.child(self.cut(words.lines().next().unwrap_or_default(), ink))
            }
            None => match known_name(s, crate::fleet::ids::slot(agent.thread.id)) {
                Some(name) => line
                    .child(Icon::Devices.draw(13., self.muted))
                    .child(self.cut(name, self.muted)),
                None => line.child(el().grow(1.)),
            },
        };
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
