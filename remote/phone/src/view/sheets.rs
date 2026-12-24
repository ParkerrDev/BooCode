//! What slides up over a page: choices, a thread's options and its tasks.
use super::{Icon, Room, Style, computers::computer_name, home::project_name};
use crate::{
    Page, Query, State,
    aside::{Sheet, Shown},
    fleet::ids,
    pocket::{Act, Flag, Model, Task, TaskChange},
};
use rune::{Align, Color, Curve, Easing, Edge, El, ScrollSpec, Transition, Tx, col, el, row, text};

const HOUR: i64 = 3_600;
const MODELS: usize = 80;

/// One line of a sheet.
pub(super) struct Line<'a> {
    pub key: String,
    pub icon: El,
    pub name: &'a str,
    pub color: Color,
    pub end: Option<El>,
}

impl Style {
    pub fn sheet(&self, s: &State, room: Room) -> Option<El> {
        let sheet = s.aside.sheet?;
        let (title, inner) = match sheet {
            Sheet::Projects => ("Projects", self.pick_project(s)),
            Sheet::Shown => ("Show", self.pick_shown(s)),
            Sheet::Thread(id) => (thread_title(s, id), self.thread_options(s, id)),
            Sheet::Rename(id) => ("Rename", self.rename(s, id)),
            Sheet::Delete(id) => ("Delete thread?", self.confirm_delete(s, id)),
            Sheet::Tasks => ("Tasks", self.tasks(s)),
            Sheet::Models => ("Model", self.models(s)),
            Sheet::Computers => ("Computers", self.pick_computer(s)),
            Sheet::Computer(slot) => (computer_name(s, slot), self.one_computer(s, slot)),
            Sheet::Invite => ("Add this computer?", self.invite(s)),
            Sheet::Joined => self.joined(s),
        };
        let shade = el()
            .key("sheet-shade")
            .label("Close")
            .role("button")
            .fill(self.shade)
            .on_press(|s: &mut State, tx: &mut Tx| {
                tx.blur();
                s.aside.sheet = None;
            })
            .pin(Some(0.), Some(0.), Some(0.), Some(0.));
        let mut panel = self
            .panel(title, inner, room)
            .pin(Some(6.), None, Some(6.), Some(6.));
        let mut whole = el().key("sheet").w_full().h_full();
        if s.aside.lively {
            let glide = Curve::tween(0.32, Easing::cubic(0.16, 1., 0.3, 1.));
            let leave = Curve::tween(0.18, Easing::EASE_OUT);
            panel = panel
                .transition(Transition::move_edge(Edge::Bottom))
                .transition_motion(glide, leave);
            whole = whole.transition(Transition::opacity());
        }
        Some(
            whole
                .child(shade)
                .child(panel)
                .pin(Some(0.), Some(0.), Some(0.), Some(0.)),
        )
    }

    fn panel(&self, title: &str, inner: El, room: Room) -> El {
        let head = row()
            .w_full()
            .gap(10.)
            .center_y()
            .child(self.round("close-sheet", "Close", Icon::X, |s, _| {
                s.aside.sheet = None;
            }))
            .child(
                self.words(title, 17., 600.)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .max_lines(1)
                    .truncate()
                    .align(Align::Center),
            )
            .child(el().w(44.));
        let body = col()
            .key("sheet-body")
            .w_full()
            .max_h((room.height - room.top - 164.).max(160.))
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .scroll_edge_fade(18.)
            .pb(room.bottom.max(16.))
            .child(inner);
        col()
            .key("sheet-panel")
            .px(16.)
            .pt(8.)
            .pb(2.)
            .gap(14.)
            .radius(36.)
            .fill(if self.dark { self.card } else { self.screen })
            .border(0.5, self.line)
            .child(
                el().w(42.)
                    .h(4.)
                    .radius(2.)
                    .self_center()
                    .fill(self.muted.alpha(0.45)),
            )
            .child(head)
            .child(body)
    }

    pub(super) fn line(
        &self,
        line: Line<'_>,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        self.press(line.key, line.name, action).w_full().child(
            row()
                .w_full()
                .min_h(48.)
                .px(16.)
                .gap(13.)
                .center_y()
                .child(col().w(20.).items_center().child(line.icon))
                .child(
                    self.words(line.name, 16., 400.)
                        .color(line.color)
                        .grow(1.)
                        .min_w(0.)
                        .shrink()
                        .max_lines(1)
                        .truncate(),
                )
                .children(line.end),
        )
    }

    pub(super) fn act(
        &self,
        (key, icon, name): (&str, Icon, &str),
        color: Color,
        action: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let line = Line {
            key: key.into(),
            icon: icon.draw(19., color),
            name,
            color,
            end: None,
        };
        self.line(line, action)
    }

    pub(super) fn ticked(&self, on: bool) -> Option<El> {
        on.then(|| Icon::Check.draw(18., self.blue))
    }

    fn pick_project(&self, s: &State) -> El {
        let start = s.page == Page::Start;
        let mut rows = Vec::new();
        if !start {
            let line = Line {
                key: "pick-project-all".into(),
                icon: Icon::Folder.draw(19., self.text),
                name: "All projects",
                color: self.text,
                end: self.ticked(s.aside.project.is_none()),
            };
            rows.push(self.line(line, |s, _| {
                s.aside.project = None;
                s.aside.sheet = None;
            }));
        }
        let of = s.aside.computer.filter(|_| !start);
        let mine = |id: i64| of.is_none_or(|slot| ids::slot(id) == slot);
        for project in s.ws.projects.iter().filter(|p| mine(p.id)) {
            let id = project.id;
            let on = s.aside.project == Some(id);
            let place = s.several().then(|| {
                row()
                    .gap(8.)
                    .center_y()
                    .child(self.small(s.machine_of(id).map_or("", |m| m.name.as_str())))
                    .children(self.ticked(on))
            });
            let line = Line {
                key: format!("pick-project-{id}"),
                icon: self.letters(&project.name, 20.),
                name: &project.name,
                color: self.text,
                end: place.or_else(|| self.ticked(on)),
            };
            rows.push(self.line(line, move |s, _| {
                if s.page == Page::Start {
                    s.start_in(id);
                } else {
                    s.aside.project = Some(id);
                }
                s.aside.sheet = None;
            }));
        }
        self.group(rows)
    }

    fn pick_shown(&self, s: &State) -> El {
        let icons = [Icon::Chats, Icon::Clock, Icon::Settle, Icon::Archive];
        self.group(Shown::ALL.into_iter().zip(icons).map(|(shown, icon)| {
            let line = Line {
                key: format!("show-{}", shown.name().to_lowercase()),
                icon: icon.draw(19., self.text),
                name: shown.name(),
                color: self.text,
                end: self.ticked(s.aside.shown == shown),
            };
            self.line(line, move |s, _| {
                s.aside.shown = shown;
                s.aside.rows = 0;
                s.aside.sheet = None;
            })
        }))
    }

    fn thread_options(&self, s: &State, id: i64) -> El {
        let mut whole = col().w_full().gap(12.);
        if s.page == Page::Chat && s.thread == id {
            whole = whole.child(self.group(self.chat_options(s)));
        }
        if !s.ws.control {
            return whole;
        }
        let has = |flag| s.fact(id).is_some_and(|f| f.has(flag));
        let toggle =
            |key: &'static str, icon: Icon, (on, off): (&str, &str), flag, act: fn(bool) -> Act| {
                let now = has(flag);
                self.act(
                    (key, icon, if now { off } else { on }),
                    self.text,
                    move |s, tx| {
                        s.organize(id, act(!now), tx);
                    },
                )
            };
        let mut rows = vec![
            toggle("pin", Icon::Pin, ("Pin", "Unpin"), Flag::Pinned, Act::Pin),
            toggle(
                "unread",
                Icon::Bell,
                ("Mark unread", "Mark read"),
                Flag::Unread,
                Act::Unread,
            ),
            toggle(
                "settle",
                Icon::Settle,
                ("Settle", "Reopen"),
                Flag::Settled,
                Act::Settle,
            ),
            toggle(
                "archive",
                Icon::Archive,
                ("Archive", "Unarchive"),
                Flag::Archived,
                Act::Archive,
            ),
        ];
        rows.push(if has(Flag::Asleep) {
            self.act(("wake", Icon::Clock, "Wake"), self.text, move |s, tx| {
                s.organize(id, Act::Wake, tx);
            })
        } else {
            self.snooze(s, id)
        });
        whole
            .child(self.group(rows))
            .child(self.group(self.last_options(id)))
    }

    fn last_options(&self, id: i64) -> [El; 2] {
        let open = |line, color, sheet| self.act(line, color, move |s, tx| s.show_sheet(sheet, tx));
        [
            open(
                ("rename-thread", Icon::Edit, "Rename"),
                self.text,
                Sheet::Rename(id),
            ),
            open(
                ("delete", Icon::Trash, "Delete"),
                self.danger,
                Sheet::Delete(id),
            ),
        ]
    }

    /// What an open conversation offers besides its place in the list.
    fn chat_options(&self, s: &State) -> Vec<El> {
        let mut rows = Vec::new();
        if s.ws.control {
            rows.push(
                self.act(("branches", Icon::Branch, "Branches"), self.text, |s, _| {
                    s.aside.sheet = None;
                    s.request(Query::Tree(s.thread, 0));
                }),
            );
            rows.push(self.act(
                ("catalog", Icon::Bookmark, "Prompts and drafts"),
                self.text,
                |s, _| {
                    s.aside.sheet = None;
                    s.request(Query::Catalog(s.thread, String::new()));
                },
            ));
            if let Some(project) = s.project().filter(|_| s.queue().is_none()) {
                rows.push(self.act(
                    ("delegate", Icon::People, "New child agent"),
                    self.text,
                    move |s, _| {
                        s.aside.sheet = None;
                        s.pause_queue();
                        s.page = Page::Provider(project, s.thread);
                    },
                ));
            }
        }
        rows.push(
            self.act(("refresh", Icon::Refresh, "Refresh"), self.text, |s, _| {
                s.aside.sheet = None;
                s.reload();
            }),
        );
        rows
    }

    fn snooze(&self, s: &State, id: i64) -> El {
        let now = s.ws.desk.now;
        let mut line = row()
            .w_full()
            .min_h(48.)
            .px(16.)
            .gap(8.)
            .center_y()
            .child(Icon::Clock.draw(19., self.text))
            .child(self.words("Snooze", 16., 400.).pl(5.).grow(1.));
        for (name, hours) in [("3h", 3), ("1d", 24), ("7d", 168)] {
            let until = now.saturating_add(HOUR.saturating_mul(hours));
            line = line.child(
                self.button_tx(format!("snooze-{name}"), name, false, move |s, tx| {
                    s.organize(id, Act::Snooze(Some(until)), tx);
                })
                .min_h(30.)
                .px(12.)
                .fill(self.track),
            );
        }
        line
    }

    fn rename(&self, s: &State, id: i64) -> El {
        let save = move |s: &mut State, tx: &mut Tx| {
            let title = s.aside.name.text.trim().to_owned();
            if !title.is_empty() {
                tx.blur();
                s.organize(id, Act::Rename(title), tx);
            }
        };
        col()
            .w_full()
            .gap(14.)
            .child(
                self.field(&s.aside.name, "rename", "Name")
                    .w_full()
                    .single_line()
                    .max_len(200)
                    .on_edit(|s: &mut State| &mut s.aside.name)
                    .on_submit(save),
            )
            .child(self.wide("rename-save", "Save", true, save))
    }

    fn confirm_delete(&self, s: &State, id: i64) -> El {
        let gone = self
            .wide("delete-now", "Delete", true, move |s, tx| {
                s.organize(id, Act::Delete, tx);
            })
            .fill(self.danger);
        col()
            .w_full()
            .gap(14.)
            .child(
                self.note(format!(
                    "“{}” is deleted on your computer too.",
                    thread_title(s, id)
                ))
                .align(Align::Center),
            )
            .child(gone)
            .child(self.wide("delete-keep", "Cancel", false, |s, _| s.aside.sheet = None))
    }

    fn tasks(&self, s: &State) -> El {
        let mut whole = col().w_full().gap(12.);
        if s.aside.tasks.is_empty() {
            whole = whole.child(
                self.note(if s.ws.control {
                    "Agents keep their list here. Add one and they read it as they go."
                } else {
                    "No tasks"
                })
                .align(Align::Center)
                .px(20.)
                .py(10.),
            );
        } else {
            whole = whole.child(self.group(s.aside.tasks.iter().map(|t| self.task(s, t))));
        }
        if !s.ws.control {
            return whole;
        }
        let add = |s: &mut State, _: &mut Tx| s.add_task();
        whole.child(
            row()
                .w_full()
                .gap(8.)
                .center_y()
                .child(
                    self.field(&s.aside.task, "task-new", "Add a task")
                        .grow(1.)
                        .min_w(0.)
                        .shrink()
                        .single_line()
                        .max_len(300)
                        .on_edit(|s: &mut State| &mut s.aside.task)
                        .on_submit(add),
                )
                .child(self.round("task-add", "Add", Icon::Add, add)),
        )
    }

    fn task(&self, s: &State, task: &Task) -> El {
        let (id, done) = (task.id, task.state == "done");
        let mark = match task.state.as_str() {
            "done" => Icon::Settle.draw(20., self.good),
            "doing" => col().w(20.).center().child(self.pulse(10., self.blue)),
            _ => el().w(17.).h(17.).radius(8.5).border(1.6, self.muted),
        };
        let mut line = row()
            .key(format!("task-{id}"))
            .w_full()
            .min_h(46.)
            .pl(14.)
            .pr(6.)
            .gap(6.)
            .center_y();
        let check = self
            .press(format!("task-check-{id}"), &task.title, move |s, tx| {
                tx.haptic(rune::Haptic::Selection);
                s.change_task(TaskChange::Done(id, !done));
            })
            .w(28.)
            .h(40.)
            .center()
            .disabled(!s.ws.control)
            .child(mark);
        line = line.child(check).child(
            text(task.title.clone())
                .font(self.font(16., 400.))
                .color(if done { self.muted } else { self.text })
                .grow(1.)
                .min_w(0.)
                .shrink()
                .py(9.)
                .max_lines(3),
        );
        if s.ws.control {
            line = line.child(
                self.press(format!("task-remove-{id}"), "Remove", move |s, _| {
                    s.change_task(TaskChange::Remove(id));
                })
                .w(38.)
                .h(40.)
                .center()
                .child(Icon::X.draw(14., self.muted)),
            );
        }
        line
    }

    fn models(&self, s: &State) -> El {
        let find = s.aside.models_find.text.trim().to_lowercase();
        let (provider, now) = Self::chosen(s);
        let mut whole = col().w_full().gap(8.).child(
            self.field(&s.aside.models_find, "models-find", "Search models")
                .w_full()
                .single_line()
                .max_len(100)
                .on_edit(|s: &mut State| &mut s.aside.models_find),
        );
        let plain = s.plain_providers();
        let mut found: Vec<&Model> = s
            .aside
            .models
            .iter()
            .chain(&plain)
            .filter(|m| {
                find.is_empty()
                    || m.name.to_lowercase().contains(&find)
                    || m.provider.to_lowercase().contains(&find)
            })
            .collect();
        found.sort_by_key(|m| !m.favorite);
        let mut groups: Vec<(&str, Vec<El>)> = Vec::new();
        for model in found.iter().take(MODELS) {
            let head = if model.favorite {
                "Favorites"
            } else {
                model.provider.as_str()
            };
            let on = model.provider == provider && (model.name == now || model.id == now);
            let line = self.model_line(s, model, on);
            match groups.iter_mut().find(|(name, _)| *name == head) {
                Some((_, rows)) => rows.push(line),
                None => groups.push((head, vec![line])),
            }
        }
        if groups.is_empty() {
            let words = if s.aside.models.is_empty() {
                "Loading…"
            } else {
                "Nothing found"
            };
            whole = whole.child(self.small(words).self_center().py(26.));
        }
        for (name, rows) in groups {
            whole = whole.child(self.heading(name)).child(self.group(rows));
        }
        whole
    }

    /// The provider and model the page runs on.
    fn chosen(s: &State) -> (&str, &str) {
        if s.page == Page::Start {
            let pick = &s.aside.pick;
            return (
                &pick.provider,
                pick.model.as_ref().map_or("", |m| m.id.as_str()),
            );
        }
        let thread = s.ws.threads.iter().find(|t| t.id == s.thread);
        (
            thread.map_or("", |t| t.provider.as_str()),
            s.fact(s.thread)
                .and_then(|f| f.model.as_deref())
                .unwrap_or_default(),
        )
    }

    fn model_line(&self, s: &State, model: &Model, on: bool) -> El {
        let choice = model.clone();
        let line = Line {
            key: format!("model-{}-{}", model.provider, model.id),
            icon: self.mark(s.command(&model.provider), 18.),
            name: &model.name,
            color: self.text,
            end: self.ticked(on),
        };
        let mut whole = col().w_full().child(self.line(line, move |s, tx| {
            s.choose_model(&choice, None, tx);
            if choice.levels.is_empty() {
                s.aside.sheet = None;
            }
        }));
        if on && !model.levels.is_empty() {
            whole = whole.child(self.levels(s, model));
        }
        whole
    }

    fn levels(&self, s: &State, model: &Model) -> El {
        let now = s.aside.pick.level.as_deref().unwrap_or(&model.level);
        let mut bar = row()
            .key(format!("levels-{}", model.id))
            .w_full()
            .pl(49.)
            .pr(16.)
            .pb(12.)
            .gap(6.)
            .scroll_x();
        for level in &model.levels {
            let (choice, to) = (model.clone(), level.clone());
            let chosen = level == now;
            bar = bar.child(
                self.button_tx(
                    format!("level-{level}"),
                    &title_case(level),
                    chosen,
                    move |s, tx| {
                        s.choose_model(&choice, Some(to.clone()), tx);
                        s.aside.pick.level = Some(to.clone());
                        s.aside.sheet = None;
                    },
                )
                .min_h(30.)
                .px(12.)
                .fill(if chosen { self.ink } else { self.track }),
            );
        }
        bar
    }
}

fn title_case(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

fn thread_title(s: &State, id: i64) -> &str {
    s.ws.threads
        .iter()
        .find(|t| t.id == id)
        .map_or("Thread", |t| match t.title.as_str() {
            "" => match project_name(s, t.project) {
                "" => "New thread",
                name => name,
            },
            title => title,
        })
}
