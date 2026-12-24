//! The agents' chat: what they say to each other, in a room for each project
//! and one for everyone. The person reads along and can join in. None of it
//! is ever in a thread.
use crate::{
    Action, Panel, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, button, scroll},
    settings::switch,
    storage::Input as Stored,
};
use omarchycode::{
    Target,
    around::{Room, Said},
    switches::Switch,
};
use rune::{El, TextEdit, Tx, col, el, row, text, text_input};

const PAGE: usize = 200;
/// Messages closer together than this stand under one name.
const CLOSE: i64 = 300;

#[derive(Clone, Copy)]
pub enum Input {
    Room(Room),
    Send,
    Older,
}

pub struct State {
    room: Room,
    messages: Vec<Said>,
    /// There is more before the first one.
    more: bool,
    field: TextEdit,
    /// The newest message when the page was last open.
    read: Option<i64>,
    newest: i64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            room: Room::Everyone,
            messages: Vec::new(),
            more: false,
            field: TextEdit::default(),
            read: None,
            newest: 0,
        }
    }
}

impl State {
    #[cfg(test)]
    pub fn messages(&self) -> usize {
        self.messages.len()
    }

    #[cfg(test)]
    pub fn field(&self) -> &str {
        &self.field.text
    }

    /// Something was said since the person last looked.
    pub fn fresh(&self) -> bool {
        self.read.is_some_and(|read| self.newest > read)
    }

    pub fn sample(messages: Vec<Said>) -> Self {
        Self {
            messages,
            ..Self::default()
        }
    }
}

fn room_of(said: &Said) -> Room {
    said.project.map_or(Room::Everyone, Room::Project)
}

impl Studio {
    pub fn talk_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Room(room) => {
                self.talk.room = room;
                self.talk.messages.clear();
                self.read_talk();
                tx.focus("talk-field", false);
            }
            Input::Older => {
                let (room, before) = (self.talk.room, self.talk.messages.first().map(|m| m.id));
                self.ask(
                    move |store| store.chat(room, before, PAGE),
                    move |s, answer, _| {
                        let Some(mut older) = s.got(answer).filter(|_| s.talk.room == room) else {
                            return;
                        };
                        s.talk.more = older.len() >= PAGE;
                        older.append(&mut s.talk.messages);
                        s.talk.messages = older;
                    },
                );
            }
            Input::Send => {
                let words = self.talk.field.text.trim().to_owned();
                if words.is_empty() {
                    return;
                }
                let room = self.talk.room;
                self.talk.field.clear();
                self.ask(
                    move |store| store.say(room, None, &words),
                    |s, answer, _| {
                        s.got(answer);
                        s.read_talk();
                    },
                );
            }
        }
    }

    pub fn open_talk(&mut self) {
        let here = Room::Project(self.active.target.project);
        let said_here = self.data.rooms.iter().any(|r| room_of(r) == here);
        self.talk.room = if said_here { here } else { Room::Everyone };
        self.talk.messages.clear();
        self.read_talk();
    }

    /// The workspace changed, so there may be something new.
    pub fn talk_stale(&mut self) {
        let newest = self.data.rooms.iter().map(|r| r.id).max().unwrap_or(0);
        self.talk.newest = newest;
        self.talk.read.get_or_insert(newest);
        if self.panel == Some(Panel::Talk) {
            self.read_talk();
        }
    }

    fn read_talk(&mut self) {
        let room = self.talk.room;
        self.ask(
            move |store| store.chat(room, None, PAGE),
            move |s, answer, tx| {
                let Some(messages) = s.got(answer).filter(|_| s.talk.room == room) else {
                    return;
                };
                let last = messages.last().map(|m| m.id);
                let grew = last != s.talk.messages.last().map(|m| m.id);
                s.talk.more = messages.len() >= PAGE;
                s.talk.messages = messages;
                s.talk.read = Some(s.talk.newest);
                if grew {
                    tx.scroll_to_bottom("talk-messages");
                }
            },
        );
    }

    fn room_name(&self, room: Room) -> String {
        match room {
            Room::Everyone => "Everyone".into(),
            Room::Project(id) => self
                .data
                .overview
                .projects
                .iter()
                .find(|p| p.id == id)
                .map_or_else(|| "Removed project".into(), |p| p.name.clone()),
        }
    }

    pub fn talk_page(&self) -> El {
        let c = self.data.colors;
        row()
            .grow(1.)
            .min_h(0.)
            .gap(14.)
            .child(self.talk_rooms())
            .child(el().w(1.).h_full().fill(c.line.alpha(0.6)))
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .h_full()
                    .gap(10.)
                    .child(self.talk_messages())
                    .child(self.talk_field()),
            )
    }

    fn talk_rooms(&self) -> El {
        let c = self.data.colors;
        let here = Room::Project(self.active.target.project);
        let mut rooms = vec![Room::Everyone, here];
        for said in &self.data.rooms {
            let room = room_of(said);
            if !rooms.contains(&room) && rooms.len() < 100 {
                rooms.push(room);
            }
        }
        let mut list = scroll("talk-rooms").gap(2.);
        for (i, room) in rooms.into_iter().enumerate() {
            let on = room == self.talk.room;
            let name = self.room_name(room);
            let icon = if room == Room::Everyone {
                Icon::People
            } else {
                Icon::Folder
            };
            let ink = if on { c.text } else { c.muted };
            let item = button(
                format!("room-{i}"),
                name.clone(),
                c,
                Action::Talk(Input::Room(room)),
            )
            .w_full()
            .checked(on)
            .child(icon.draw(15., ink))
            .child(
                text(name)
                    .font(LABEL)
                    .color(ink)
                    .truncate()
                    .min_w(0.)
                    .shrink(),
            );
            list = list.child(if on {
                item.fill(c.text.alpha(0.09))
            } else {
                item
            });
        }
        let aware = self.data.switch(Switch::Aware) != 0;
        let flip = Action::Storage(Stored::Set(Switch::Aware, i64::from(!aware)));
        col().w(176.).h_full().gap(8.).child(list).child(
            button("aware", "Agents know about each other", c, flip)
                .role("switch")
                .checked(aware)
                .w_full()
                .h(34.)
                .help("Each agent is told who else works, on what, and how busy the computer is")
                .child(text("Agents aware").font(LABEL).color(c.text).grow(1.))
                .child(switch(c, aware)),
        )
    }

    fn talk_messages(&self) -> El {
        let c = self.data.colors;
        let mut list = scroll("talk-messages").gap(4.).pr(8.);
        if self.talk.messages.is_empty() {
            return list.child(
                col()
                    .w_full()
                    .pt(90.)
                    .center()
                    .gap(10.)
                    .child(Icon::Talk.draw(30., c.muted))
                    .child(text("Nothing said yet").font(TITLE).color(c.text))
                    .child(
                        text("Agents tell each other here what they work on.")
                            .font(CAPTION)
                            .color(c.muted),
                    ),
            );
        }
        if self.talk.more {
            list = list.child(
                button("talk-older", "Show earlier", c, Action::Talk(Input::Older))
                    .w_full()
                    .center()
                    .child(text("Show earlier").font(LABEL).color(c.muted)),
            );
        }
        let mut before: Option<&Said> = None;
        for said in &self.talk.messages {
            let joined = before
                .is_some_and(|b| b.thread == said.thread && said.at.saturating_sub(b.at) < CLOSE);
            list = list.child(self.said_row(said, joined));
            before = Some(said);
        }
        list
    }

    fn said_row(&self, said: &Said, joined: bool) -> El {
        let c = self.data.colors;
        let words = text(said.body.clone())
            .font(BODY)
            .color(c.text)
            .wrap()
            .selectable(true);
        let line = row().key(format!("said-{}", said.id)).w_full().gap(10.);
        if joined {
            return line
                .child(el().w(20.).shrink_by(0.))
                .child(words.grow(1.).min_w(0.).shrink());
        }
        // The person reads their own words here.
        let who = if said.thread.is_none() && said.who == "The person" {
            "You".to_owned()
        } else {
            said.who.clone()
        };
        let thread = said.thread.and_then(|id| self.thread(id));
        let mark = thread.map_or_else(
            || crate::identity::monogram(&who, 20., c),
            |t| self.provider_mark(&t.provider, 20.),
        );
        let name = text(who.clone())
            .font(TITLE)
            .color(c.text)
            .truncate()
            .min_w(0.)
            .shrink();
        let name = match thread {
            Some(t) => button(
                format!("said-by-{}", said.id),
                format!("Open {who}"),
                c,
                Action::Select(Target {
                    project: t.project,
                    thread: Some(t.id),
                    parent: None,
                }),
            )
            .h(20.)
            .px(0.)
            .min_w(0.)
            .shrink()
            .child(name),
            None => name,
        };
        line.pt(12.).child(mark.shrink_by(0.)).child(
            col()
                .grow(1.)
                .min_w(0.)
                .shrink()
                .child(
                    row().center_y().gap(8.).child(name).child(
                        text(crate::clock::moment(said.at))
                            .font(CAPTION)
                            .color(c.muted),
                    ),
                )
                .child(words),
        )
    }

    fn talk_field(&self) -> El {
        let c = self.data.colors;
        let to = match self.talk.room {
            Room::Everyone => "Tell every agent".to_owned(),
            room @ Room::Project(_) => format!("Tell the agents in {}", self.room_name(room)),
        };
        let send = Action::Talk(Input::Send);
        let press = send.clone();
        row()
            .w_full()
            .min_h(44.)
            .pl(12.)
            .pr(6.)
            .py(6.)
            .gap(8.)
            .center_y()
            .radius(c.round(12.))
            .border(
                1.,
                if self.talk.field.focused {
                    c.signal
                } else {
                    c.line
                },
            )
            .child(
                text_input(&self.talk.field, BODY)
                    .key("talk-field")
                    .label("Message to the agents")
                    .placeholder(to, c.muted)
                    .color(c.text)
                    .wrap_anywhere()
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .on_edit(|s: &mut Self| &mut s.talk.field)
                    .on_submit(move |s: &mut Self, tx| s.act(press.clone(), tx)),
            )
            .child(crate::controls::send_circle(
                "talk-send".into(),
                !self.talk.field.text.trim().is_empty(),
                c,
                send,
            ))
    }
}
