//! Thread rows as T3 Code lays them out: title and state on one line, where
//! the work happens and what it is linked to below, and Settle on hover.
use super::{
    Field, Input, Shelf,
    cards::{Face, Shape},
    clock,
};
use crate::{
    Action, Studio, Target, Thread,
    controls::{CAPTION, Icon, LABEL, TITLE, button, small, turning},
    places::Carried,
    references,
    theme::Colors,
};
use omarchycode::threads::Mark;
use rune::{Color, El, Key, TextStyle, row, text, text_input};
use std::cmp::Reverse;

const STATE: TextStyle = TextStyle::new(12., 500.);
/// Rows one list draws.
const ROWS: usize = 256;
/// Room for the hover buttons, so they never cover a title.
const SLOT: f32 = 50.;

/// T3 Code's status inks, which stay readable on light and dark sidebars.
#[derive(Clone, Copy)]
pub enum Tone {
    Info,
    Warning,
    Success,
    Merged,
}

impl Tone {
    pub fn ink(self, c: Colors) -> Color {
        let (dark, light) = match self {
            Self::Info => (0x0060_a5fa, 0x001d_4ed8),
            Self::Warning => (0x00fb_bf24, 0x00b4_5309),
            Self::Success => (0x0034_d399, 0x0004_7857),
            Self::Merged => (0x00c0_84fc, 0x007e_22ce),
        };
        Color::srgb(if c.dark() { dark } else { light })
    }
}

/// What a row says at its top right. Without one it shows the time.
struct Status {
    label: String,
    icon: Icon,
    ink: Color,
}

impl Shelf {
    pub const ALL: [Self; 3] = [Self::Snoozed, Self::Settled, Self::Archived];

    fn name(self) -> &'static str {
        match self {
            Self::Snoozed => "Snoozed",
            Self::Settled => "Settled",
            Self::Archived => "Archived",
        }
    }
}

impl Studio {
    pub fn shelf_of(&self, t: &Thread) -> Option<Shelf> {
        let facts = self.facts(t.id)?;
        if facts.archived.is_some() {
            Some(Shelf::Archived)
        } else if facts.asleep(self.now()) {
            Some(Shelf::Snoozed)
        } else if facts.settled.is_some() {
            Some(Shelf::Settled)
        } else {
            None
        }
    }

    /// Threads in the main list: neither put away below, nor only opened, nor
    /// on another computer, whose own list has them.
    pub fn listed(&self, t: &Thread) -> bool {
        self.shelf_of(t).is_none() && !self.unwritten(t) && self.origin(t.id).is_none()
    }

    /// A thread with nothing said in it and no draft for it.
    fn unwritten(&self, t: &Thread) -> bool {
        self.facts(t.id).is_some_and(|f| f.blank)
            && !self.jobs.contains_key(&t.id)
            && !self.popped(t.id)
            && !self
                .panes()
                .chain(&self.drafts)
                .any(|p| p.target.thread == Some(t.id) && p.has_draft())
    }

    pub(super) fn shape(&self, card: bool) -> Shape {
        match (self.display.compact, card) {
            (true, _) => Shape::Slim,
            (_, true) => Shape::Card,
            _ => Shape::Folder,
        }
    }

    /// Every listed thread, the last one worked on first.
    pub fn recent_threads(&self) -> Vec<&Thread> {
        let mut threads: Vec<_> = self
            .data
            .overview
            .threads
            .iter()
            .filter(|t| self.listed(t))
            .collect();
        threads.sort_by_key(|t| Reverse(self.facts(t.id).and_then(|f| f.active)));
        threads
    }

    /// Threads of every computer in one list, the last one worked on first.
    pub fn recent_rows(&self, mut list: El) -> El {
        let mut all: Vec<(Option<i64>, El)> = self
            .recent_threads()
            .into_iter()
            .take(ROWS)
            .map(|t| {
                let at = self.facts(t.id).and_then(|f| f.active);
                (at, self.thread_row(t, self.shape(true)))
            })
            .collect();
        all.extend(self.away_cards());
        all.sort_by_key(|(at, _)| Reverse(*at));
        for (_, card) in all {
            list = list.child(card);
        }
        list
    }

    pub fn project_thread(&self, t: &Thread) -> El {
        self.thread_row(t, self.shape(false))
    }

    /// Snoozed, settled and archived threads, each folded behind a count.
    pub fn shelf_rows(&self, mut list: El) -> El {
        let c = self.data.colors;
        for shelf in Shelf::ALL {
            let threads: Vec<_> = self
                .data
                .overview
                .threads
                .iter()
                .filter(|t| self.shelf_of(t) == Some(shelf))
                .take(ROWS)
                .collect();
            if threads.is_empty() {
                continue;
            }
            let open = self.threads.shelves.contains(&shelf);
            let name = shelf.name();
            list = list.child(
                button(
                    format!("shelf-{}", name.to_ascii_lowercase()),
                    format!("{name}, {}", threads.len()),
                    c,
                    Action::Thread(Input::Shelf(shelf)),
                )
                .expanded(open)
                .gap(6.)
                .child(turning(open, 15., c.text))
                .child(text(name).font(CAPTION).color(c.muted).grow(1.))
                .child(text(threads.len().to_string()).font(CAPTION).color(c.muted)),
            );
            if open {
                for t in threads {
                    list = list.child(self.thread_row(t, Shape::Slim));
                }
            }
        }
        list
    }

    /// "Settled, Fix login" with a way back, for a few seconds.
    pub fn undo_row(&self) -> Option<El> {
        let undo = self.threads.undo.as_ref()?;
        let c = self.data.colors;
        Some(
            row()
                .key("thread-undo")
                .h(34.)
                .center_y()
                .gap(6.)
                .pl(10.)
                .pr(3.)
                .radius(c.round(8.))
                .fill(c.text.alpha(0.07))
                .child(
                    text(format!("{}, {}", undo.label, undo.title))
                        .font(CAPTION)
                        .color(c.muted)
                        .truncate()
                        .min_w(0.)
                        .shrink()
                        .grow(1.),
                )
                .child(
                    button("thread-undo-action", "Undo", c, Action::Thread(Input::Undo))
                        .h(26.)
                        .px(8.)
                        .child(text("Undo").font(CAPTION).color(c.text)),
                ),
        )
    }

    /// A thread in the sidebar, with its menu behind a hover button and a right click. The
    /// row, not the thread's button, shows hover and selection, so they span the buttons.
    fn thread_row(&self, t: &Thread, shape: Shape) -> El {
        let c = self.data.colors;
        let id = t.id;
        let open = self.row_menu(id);
        let active = self.active.target;
        let selected = active.thread == Some(id) && active.parent.is_none();
        let editing = self
            .threads
            .editing
            .as_ref()
            .filter(|e| e.thread == id && !e.header);
        let item = if editing.is_some() {
            self.row_body(t, shape, row().px(9.).center_y())
        } else {
            let menu = references::Input::Menu(Some(id));
            self.row_button(t, shape)
                .hover(c.text.alpha(0.))
                .on_double_press(move |s: &mut Self, tx: &mut rune::Tx| {
                    s.act(Action::Thread(Input::Edit(id, Field::Title)), tx);
                })
                .on_key(move |s: &mut Self, event, tx| s.row_key(id, event, tx))
                .on_secondary_press(move |s: &mut Self, _, tx| {
                    s.close_thread_menus();
                    s.act(Action::Reference(menu), tx);
                })
        };
        let item = row()
            .key(format!("thread-row-{id}"))
            .hover_group()
            .child(item.grow(1.).min_w(0.).shrink());
        let mut item = self.card(item, self.card_tone(t.project), selected || open);
        if editing.is_none() {
            item = item.child(
                self.row_controls(t, open)
                    .pin(None, Some(4.), Some(4.), None),
            );
        }
        item
    }

    /// The menu beside this row is open.
    fn row_menu(&self, id: i64) -> bool {
        self.references.menu == Some(id) && self.top.menu.is_none()
    }

    /// A thread's button outside the sidebar, as in search results.
    pub fn thread_item(&self, t: &Thread) -> El {
        let selected = self.active.target.thread == Some(t.id);
        let item = self.row_button(t, self.shape(true));
        self.card(item, self.card_tone(t.project), selected)
    }

    fn row_controls(&self, t: &Thread, open: bool) -> El {
        let c = self.data.colors;
        let id = t.id;
        let mark = |key: &str, label, icon, mark| {
            small(
                format!("thread-{key}-{id}"),
                label,
                icon,
                c,
                Action::Thread(Input::Mark(id, mark)),
            )
        };
        let quick = match self.shelf_of(t) {
            Some(Shelf::Archived) => {
                mark("restore", "Unarchive", Icon::UndoEdit, Mark::Archive(false))
            }
            Some(Shelf::Snoozed) => mark("wake", "Wake", Icon::Alarm, Mark::Wake),
            Some(Shelf::Settled) => {
                mark("unsettle", "Un-settle", Icon::UndoEdit, Mark::Settle(false))
            }
            None => mark("settle", "Settle", Icon::Settle, Mark::Settle(true)),
        };
        let more = small(
            format!("thread-more-{id}"),
            "Thread actions",
            Icon::More,
            c,
            Action::Reference(references::Input::Menu(Some(id))),
        )
        .label(format!("Thread actions for {}", self.display_title(t)))
        .has_popup(rune::HasPopup::Menu);
        row()
            .gap(0.)
            .child(quick.w(24.).h(26.))
            .child(more.w(24.).h(26.))
            .group_opacity(if open { 1. } else { 0. }, 1.)
    }

    fn row_button(&self, t: &Thread, shape: Shape) -> El {
        let c = self.data.colors;
        let id = t.id;
        let target = Target {
            project: t.project,
            thread: Some(id),
            parent: None,
        };
        let frame = button(
            format!("thread-{id}"),
            self.display_title(t),
            c,
            self.open_action(target),
        )
        .help(self.row_help(t))
        .on_press_with(rune::Mods::CMD, move |s: &mut Self, tx: &mut rune::Tx| {
            s.act(Action::Thread(Input::Beside(id)), tx);
        })
        .draggable(move |_: &Self| Some(rune::DragPayload::new(Carried(id))))
        .drag_preview_label(self.display_title(t));
        self.row_body(t, shape, frame)
    }

    fn row_body(&self, t: &Thread, shape: Shape, frame: El) -> El {
        let face = Face {
            project: self.card_project(t.project),
            branch: self
                .thread_place(t.id)
                .filter(|_| !self.loose(t.project))
                .map(|p| p.branch.as_str()),
            title: self.row_title(t),
            slot: self.row_slot(t),
            provider: self.provider_mark(&t.provider, 13.),
            draft: self.waiting_draft(t.id),
            device: self.own_device(),
            marks: self.row_marks(t),
        };
        self.card_face(frame, shape, face)
    }

    /// The title, or the field that changes it or the thread's group.
    fn row_title(&self, t: &Thread) -> El {
        if let Some(field) = self.edit_field(t.id, false) {
            return field;
        }
        let unread = self.facts(t.id).is_some_and(|f| f.unread);
        text(self.display_title(t).to_owned())
            .font(if unread { TITLE } else { LABEL })
            .color(self.data.colors.text)
            .truncate()
            .min_w(0.)
            .shrink()
            .grow(1.)
    }

    /// The field that renames a thread where its title stands.
    pub fn edit_field(&self, id: i64, header: bool) -> Option<El> {
        let edit = self
            .threads
            .editing
            .as_ref()
            .filter(|e| e.thread == id && e.header == header)?;
        let c = self.data.colors;
        let (label, hint) = match edit.field {
            Field::Title => ("Thread title", "Title"),
            Field::Group => ("Group", "Group name"),
        };
        Some(
            in_place(
                &edit.text,
                "thread-edit",
                if header { TITLE } else { LABEL },
                c,
            )
            .label(label)
            .placeholder(hint, c.muted)
            .on_edit(|s: &mut Self| match s.threads.editing.as_mut() {
                Some(edit) => &mut edit.text,
                None => &mut s.name,
            })
            .on_input_key(|s: &mut Self, event, tx| {
                let input = match event.key {
                    Key::Enter => Input::Commit,
                    Key::Escape => Input::Cancel,
                    _ => return false,
                };
                s.act(Action::Thread(input), tx);
                true
            })
            .on_focus_change(|s: &mut Self, on, tx| {
                if !on {
                    s.act(Action::Thread(Input::Commit), tx);
                }
            }),
        )
    }

    fn row_status(&self, t: &Thread) -> Option<Status> {
        let c = self.data.colors;
        let status = |label: &str, icon, ink| {
            Some(Status {
                label: label.into(),
                icon,
                ink,
            })
        };
        let job = self.jobs.get(&t.id);
        let facts = self.facts(t.id);
        if job.is_some_and(crate::worker::Job::stopping) {
            return status("Stopping", Icon::Stop, c.muted);
        }
        if job.is_some_and(|j| j.permission.is_some()) || facts.is_some_and(|f| f.approval) {
            return status("Approval", Icon::Ask, Tone::Warning.ink(c));
        }
        if self.thread_running(t.id) {
            let label = self.working_since(t.id).map_or("Working".into(), |at| {
                format!("Working {}", clock::working(clock::unix(), at))
            });
            return status(&label, Icon::Working, Tone::Info.ink(c));
        }
        if t.status == "failed" {
            return status("Failed", Icon::Alert, c.error);
        }
        if facts.is_some_and(|f| f.woke(self.now())) {
            return status("Woke", Icon::Alarm, Tone::Info.ink(c));
        }
        if facts.is_some_and(|f| f.unread) {
            return status("Done", Icon::Settle, Tone::Success.ink(c));
        }
        (t.status == "stopped").then(|| Status {
            label: "Stopped".into(),
            icon: Icon::Stop,
            ink: c.muted,
        })
    }

    /// Its state, if any, and when the thread was last active. Hover
    /// swaps it for the buttons.
    fn row_slot(&self, t: &Thread) -> El {
        let c = self.data.colors;
        let slot = row().min_w(SLOT).gap(4.).center_y().justify_end();
        let status = self.row_status(t);
        let facts = self.facts(t.id);
        let asleep = status.is_none() && facts.is_some_and(|f| f.asleep(self.now()));
        let time = match facts {
            // How long it has been at work stands in the state itself.
            _ if self.jobs.contains_key(&t.id) || self.thread_running(t.id) => None,
            Some(f) if asleep => Some(clock::wakes(self.now(), f.wake)),
            Some(f) => f.active.map(|at| clock::age(self.now(), at)),
            None => None,
        };
        let state = status.map(|status| {
            row()
                .center_y()
                .gap(4.)
                .child(status.icon.draw(12., status.ink))
                .child(
                    text(status.label)
                        .key(format!("thread-state-{}", t.id))
                        .font(STATE)
                        .color(status.ink),
                )
        });
        let slot = slot
            .children(state)
            .children(asleep.then(|| Icon::Clock.draw(12., c.muted)))
            .children(time.map(|time| {
                text(time)
                    .key(format!("thread-time-{}", t.id))
                    .font(CAPTION)
                    .color(c.muted)
            }));
        let hidden = self.row_menu(t.id);
        slot.group_opacity(if hidden { 0. } else { 1. }, 0.)
    }

    /// What works beside the thread, what it is linked to and how far it is.
    fn row_marks(&self, t: &Thread) -> Vec<El> {
        let c = self.data.colors;
        let mut marks = Vec::new();
        if t.parent.is_some() {
            marks.push(Icon::Reply.draw(12., c.muted));
        }
        marks.extend(self.popout_mark(t.id));
        if let Some(facts) = self.facts(t.id) {
            if facts.side > 0 {
                marks.push(
                    counted(Icon::People, facts.side, Tone::Info.ink(c))
                        .help(format!("{} side threads working", facts.side)),
                );
            }
            if facts.issues > 0 {
                marks.push(
                    counted(Icon::Issue, facts.issues, c.muted)
                        .help(format!("{} linked issues", facts.issues)),
                );
            }
            if t.pull.is_some() || facts.pull.is_some() {
                marks.push(self.pull_mark(t, facts.pull.as_deref()));
            }
        }
        if let Some(done) = self.tasks_word(t.id) {
            let help = format!("{done} tasks done");
            marks.push(worded(Icon::Tasks, done, c.muted).help(help));
        }
        marks
    }

    /// The linked pull request in the color of its last known state.
    fn pull_mark(&self, t: &Thread, state: Option<&str>) -> El {
        let c = self.data.colors;
        let ink = match state {
            Some("open") => Tone::Success.ink(c),
            Some("merged") => Tone::Merged.ink(c),
            Some("closed") => c.error,
            _ => c.muted,
        };
        let number = t
            .pull
            .as_deref()
            .and_then(|url| url.rsplit('/').next())
            .filter(|n| n.chars().all(|ch| ch.is_ascii_digit()));
        let state = state.unwrap_or("state unknown");
        row()
            .center_y()
            .gap(3.)
            .help(match number {
                Some(n) => format!("Pull request {n}, {state}"),
                None => format!("Pull request, {state}"),
            })
            .child(Icon::Pull.draw(12., ink))
            .children(number.map(|n| text(format!("#{n}")).font(CAPTION).color(ink)))
    }

    pub fn project_name(&self, id: i64) -> &str {
        self.any_project(id).map_or("Project", |p| {
            if self.loose(p.id) {
                "Chat"
            } else {
                p.name.as_str()
            }
        })
    }

    /// Everything the row had to shorten.
    fn row_help(&self, t: &Thread) -> String {
        let mut lines = vec![
            self.display_title(t).to_owned(),
            format!("{} · {}", t.provider, self.thread_detail(t)),
        ];
        if let Some(place) = self.thread_place(t.id) {
            lines.push(format!("Branch {}", place.branch));
            if place.worktree
                && let Some(root) = self.thread_root(t.id)
            {
                lines.push(format!("Worktree {root}"));
            }
        }
        if let Some(at) = self.facts(t.id).and_then(|f| f.active) {
            let when = clock::stamp(clock::unix(), at, self.data.sidebar.offset);
            lines.push(format!("Last active {when}"));
        }
        lines.join("\n")
    }
}

/// The words themselves, open for writing where they stand. No box appears and
/// nothing moves.
pub(super) fn in_place(edit: &rune::TextEdit, key: &'static str, font: TextStyle, c: Colors) -> El {
    text_input(edit, font)
        .key(key)
        .single_line()
        .color(c.text)
        .grow(1.)
        .min_w(0.)
        .shrink()
}

pub(super) fn counted(icon: Icon, n: u32, ink: Color) -> El {
    worded(icon, n.to_string(), ink)
}

fn worded(icon: Icon, words: String, ink: Color) -> El {
    row()
        .center_y()
        .gap(3.)
        .child(icon.draw(12., ink))
        .child(text(words).font(CAPTION).color(ink))
}
