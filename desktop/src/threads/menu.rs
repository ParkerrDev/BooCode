//! T3 Code's thread and project menus. Text rows in four groups, with the
//! longer choices in a menu beside their row.
use super::{Field, Input, Sub, Text};
use crate::{
    Action, Studio, Thread,
    controls::{CAPTION, Icon, LABEL, button, scroll},
    references,
};
use omarchycode::{
    thread_link::{self, Reference},
    threads::{Mark, Wake},
};
use rune::{Align, Color, El, Key, KeyEvent, Side, Tx, col, el, row, text};

const ROW: f32 = 30.;
const RULE: f32 = 9.;
/// Projects a thread can be moved to from its menu.
const PROJECTS: usize = 40;

struct Item {
    key: String,
    label: String,
    hint: Option<String>,
    opens: Option<Sub>,
    red: bool,
    disabled: bool,
    action: Action,
}

impl Item {
    fn new(key: impl Into<String>, label: impl Into<String>, action: Action) -> Self {
        Self {
            key: format!("thread-menu-{}", key.into()),
            label: label.into(),
            hint: None,
            opens: None,
            red: false,
            disabled: false,
            action,
        }
    }

    fn of(key: &str, label: &str, input: Input) -> Self {
        Self::new(key, label, Action::Thread(input))
    }

    fn sub(key: &str, label: &str, sub: Sub) -> Self {
        Self {
            opens: Some(sub),
            ..Self::of(key, label, Input::Sub(Some(sub)))
        }
    }

    fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

fn shortcut(keys: &str) -> String {
    let held = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    };
    format!("{held} {keys}")
}

/// Up and Down move through the open menu, as in the system's own menus.
fn step(keys: &[String], at: usize, event: &KeyEvent, tx: &mut Tx) -> bool {
    let next = match event.key {
        Key::Down => at.saturating_add(1),
        Key::Up => at.checked_sub(1).unwrap_or(keys.len().saturating_sub(1)),
        _ => return false,
    };
    if let Some(key) = keys.get(next).or_else(|| keys.first()) {
        tx.focus(key.clone(), true);
    }
    true
}

impl Studio {
    /// The menu for the thread whose row was right clicked, beside that row.
    pub fn thread_menu(&self) -> Option<El> {
        let t = self.thread(self.references.menu?)?;
        if self.origin(t.id).is_some() {
            return self.guest_menu(t);
        }
        let groups = [
            self.at_hand(t),
            self.triage(t),
            self.arrange(t),
            self.reach(t),
            self.remove(t),
        ];
        let (from, place) = match self.top.menu {
            Some(pane) => (
                format!("pane-{pane}/menu"),
                (Side::Bottom, Align::Start, 6.),
            ),
            None => (
                format!("thread-row-{}", t.id),
                (Side::Right, Align::Start, 6.),
            ),
        };
        let menu = self.menu("thread-menu", "Thread actions", 230., groups);
        let menu = match self.submenu(t) {
            Some(sub) => menu.child(sub),
            None => menu,
        };
        Some(
            self.attach(
                menu.modal_tx(true, |s: &mut Self, _| s.close_thread_menus())
                    .modal_secondary_repost(true),
                from,
                place,
            ),
        )
    }

    /// The menu of a thread on another computer: what can be done from here.
    fn guest_menu(&self, t: &Thread) -> Option<El> {
        let pane = self.top.menu?;
        let find = Action::Find(crate::find::Input::Open);
        let items = vec![
            Item::new("find", "Find in thread", find).hint(self.keys.label("find")),
            self.split_item(),
            self.popout_item(t.id),
            Item::sub("copy", "Copy other", Sub::Copy),
        ];
        let remove = Action::Guest(crate::guests::Input::Remove(t.id));
        let remove =
            Item::new("forget", "Remove from this computer", remove).disabled(self.popped(t.id));
        let menu = self
            .menu("thread-menu", "Thread actions", 230., [items, vec![remove]])
            .children(self.submenu(t));
        Some(self.attach(
            menu.modal_tx(true, |s: &mut Self, _| s.close_thread_menus()),
            format!("pane-{pane}/menu"),
            (Side::Bottom, Align::Start, 6.),
        ))
    }

    /// The menu of a pane without a thread.
    pub fn blank_menu(&self) -> Option<El> {
        let pane = self.top.menu?;
        if self.active.target.thread.is_some() {
            return None;
        }
        let menu = self.menu(
            "thread-menu",
            "Pane actions",
            230.,
            [vec![
                self.split_item(),
                self.popout_pane(pane),
                Self::shell_item(),
            ]],
        );
        Some(self.attach(
            menu.modal_tx(true, |s: &mut Self, _| s.close_thread_menus()),
            format!("pane-{pane}/menu"),
            (Side::Bottom, Align::Start, 6.),
        ))
    }

    fn split_item(&self) -> Item {
        Item::new("split", "Split pane", Action::Split)
            .hint(self.keys.label("split"))
            .disabled(!self.space())
    }

    fn popout_pane(&self, pane: u8) -> Item {
        let action = self.popout_action(pane);
        Item::new("popout", "Open in terminal", action).hint(self.keys.label("popout"))
    }

    /// Moves the thread to the terminal app, or back from there.
    fn popout_item(&self, id: i64) -> Item {
        let go = Action::Popout(crate::popout::Input::Thread(id));
        match self.thread(id).filter(|_| self.popped(id)) {
            Some(t) => Item::new("popout", "Bring back from terminal", Self::back_action(t)),
            None => Item::new("popout", "Open in terminal", go).hint(self.keys.label("popout")),
        }
    }

    fn shell_item() -> Item {
        let shell = Action::Launch(crate::worker::App::Terminal);
        Item::new("shell", "Open a shell here", shell)
    }

    /// What the title's menu has more than a row's: things to do with what is
    /// on screen.
    fn at_hand(&self, t: &Thread) -> Vec<Item> {
        if self.top.menu.is_none() {
            return Vec::new();
        }
        let find = Action::Find(crate::find::Input::Open);
        let tree = Action::Show(crate::Panel::Tree);
        vec![
            Item::new("find", "Find in thread", find)
                .hint(self.keys.label("find"))
                .disabled(self.facts(t.id).is_some_and(|f| f.blank)),
            Item::new("tree", "Branches and history", tree),
            self.split_item(),
            Self::shell_item(),
        ]
    }

    fn menu<const N: usize>(
        &self,
        key: &str,
        label: &str,
        width: f32,
        groups: [Vec<Item>; N],
    ) -> El {
        let c = self.data.colors;
        let keys: std::rc::Rc<[String]> = groups
            .iter()
            .flatten()
            .filter(|i| !i.disabled)
            .map(|i| i.key.clone())
            .collect();
        let mut items = scroll(format!("{key}-items")).padding(5.);
        let mut height = 12.;
        let mut first = true;
        for group in groups {
            if group.is_empty() {
                continue;
            }
            if !std::mem::take(&mut first) {
                height += RULE;
                items = items.child(
                    row()
                        .h(RULE)
                        .center_y()
                        .px(4.)
                        .child(el().h(1.).grow(1.).fill(c.line.alpha(0.6))),
                );
            }
            for item in group {
                height += ROW;
                let keys = keys.clone();
                let at = keys.iter().position(|k| *k == item.key);
                items = items.child(self.menu_row(item).on_key(
                    move |_: &mut Self, event: &KeyEvent, tx| {
                        at.is_some_and(|at| step(&keys, at, event, tx))
                    },
                ));
            }
        }
        c.popover(col().key(key.to_owned()).w(width).h(height))
            .role("menu")
            .label(label.to_owned())
            .child(items)
    }

    fn menu_row(&self, item: Item) -> El {
        let c = self.data.colors;
        let open = item.opens.is_some() && item.opens == self.threads.sub;
        let ink = match (item.disabled, item.red) {
            (true, _) => c.muted.alpha(0.6),
            (_, true) => c.error,
            _ => c.text,
        };
        let fill = if open {
            c.text.alpha(0.07)
        } else {
            Color::TRANSPARENT
        };
        let row = button(item.key, item.label.clone(), c, item.action)
            .role("menuitem")
            .h(ROW)
            .disabled(item.disabled)
            .fill(fill)
            .child(
                text(item.label)
                    .font(LABEL)
                    .color(ink)
                    .truncate()
                    .min_w(0.)
                    .shrink()
                    .grow(1.),
            )
            .children(item.hint.map(|h| text(h).font(CAPTION).color(c.muted)));
        if item.opens.is_some() {
            row.child(Icon::Chevron.draw(13., c.muted))
        } else {
            row
        }
    }

    /// Snooze, settle and mark unread.
    fn triage(&self, t: &Thread) -> Vec<Item> {
        let (id, now) = (t.id, self.now());
        let Some(facts) = self.facts(id) else {
            return Vec::new();
        };
        let mark = |key, label, mark| Item::of(key, label, Input::Mark(id, mark));
        let mut items = Vec::new();
        if facts.asleep(now) {
            items.push(mark("snooze", "Wake", Mark::Wake));
        } else if !facts.approval {
            items.push(Item::sub("snooze", "Snooze", Sub::Snooze));
        }
        items.push(
            if facts.settled.is_some() {
                mark("settle", "Un-settle", Mark::Settle(false))
            } else {
                mark("settle", "Settle", Mark::Settle(true))
            }
            .hint(shortcut("Shift S")),
        );
        if facts.replied && !facts.unread && !self.thread_running(id) {
            items.push(mark("unread", "Mark unread", Mark::Unread(true)));
        }
        items
    }

    /// Rename, group and move.
    fn arrange(&self, t: &Thread) -> Vec<Item> {
        let rename = match self.top.menu {
            Some(_) if self.others.is_empty() => Input::EditHere(t.id),
            _ => Input::Edit(t.id, Field::Title),
        };
        let mut items = vec![
            Item::of("rename", "Rename…", rename).hint("F2"),
            Item::sub("group", "Group", Sub::Organize),
        ];
        if self.data.overview.projects.len() > 1 {
            items.push(
                Item::sub("move", "Move to project", Sub::Move).disabled(self.thread_running(t.id)),
            );
        }
        items
    }

    /// Where the thread can go, and what of it can be copied.
    fn reach(&self, t: &Thread) -> Vec<Item> {
        let id = t.id;
        let running = self.thread_running(id);
        let mut items = vec![
            Item::of("fork", "Fork", Input::Fork(id))
                .disabled(running || self.facts(id).is_none_or(|f| !f.replied)),
            Item::of("handoff", "Hand off…", Input::HandOff(id)).disabled(running),
        ];
        if self.panes().all(|p| p.target.thread != Some(id)) {
            let beside = Item::of("beside", "Open in a new pane", Input::Beside(id));
            items.insert(0, beside.disabled(!self.space()));
        }
        items.insert(0, self.popout_item(id));
        if running {
            items.push(Item::of("stop", "Stop", Input::Stop(id)));
        }
        if self.thread_root(id).is_some() {
            items.push(Item::sub("open", "Open folder in", Sub::Open));
        }
        if let Some(reference) = self.reference(id) {
            let what = match &reference {
                Reference::Pull(url) => thread_link::pull_label(url),
                Reference::Thread(_) => "Thread link".into(),
            };
            let copy = |input| Action::Reference(input);
            items.push(
                Item::new(
                    "reference",
                    "Copy reference",
                    copy(references::Input::Reference(id)),
                )
                .hint(what),
            );
            items.push(Item::new(
                "link",
                "Copy link",
                copy(references::Input::Link(id)),
            ));
        }
        items.push(Item::sub("copy", "Copy other", Sub::Copy));
        items
    }

    fn remove(&self, t: &Thread) -> Vec<Item> {
        let archived = self.facts(t.id).is_some_and(|f| f.archived.is_some());
        vec![
            if archived {
                Item::of(
                    "archive",
                    "Unarchive",
                    Input::Mark(t.id, Mark::Archive(false)),
                )
            } else {
                Item::of("archive", "Archive", Input::Mark(t.id, Mark::Archive(true)))
                    .disabled(self.thread_running(t.id))
            },
            Item {
                red: true,
                ..Item::of("delete", "Delete…", Input::Ask(t.id))
            }
            .hint("Del"),
        ]
    }

    fn submenu(&self, t: &Thread) -> Option<El> {
        let sub = self.threads.sub?;
        let (from, items) = match sub {
            Sub::Snooze => ("snooze", self.snoozes(t.id)),
            Sub::Organize => ("group", self.group_items(t.id)),
            Sub::Move => ("move", self.projects_for(t)),
            Sub::Copy => ("copy", self.copies(t.id)),
            Sub::Open => (
                "open",
                vec![
                    Item::of("terminal", "Terminal", Input::OpenIn(t.id, true)),
                    Item::of("t3", "T3 Code", Input::OpenIn(t.id, false)),
                ],
            ),
        };
        let menu = self.menu("thread-submenu", "More thread actions", 210., [items]);
        Some(self.attach(
            menu,
            format!("thread-menu-{from}"),
            (Side::Right, Align::Start, 8.),
        ))
    }

    fn snoozes(&self, id: i64) -> Vec<Item> {
        let now = super::clock::unix();
        let offset = self.data.sidebar.offset;
        Wake::choices(now, offset)
            .into_iter()
            .enumerate()
            .map(|(n, wake)| {
                let item = Item::of(
                    &format!("snooze-{n}"),
                    wake.label,
                    Input::Mark(id, Mark::Snooze(wake.at)),
                );
                match wake.at {
                    Some(at) => item.hint(super::clock::stamp(now, at, offset)),
                    None => item,
                }
            })
            .collect()
    }

    fn group_items(&self, id: i64) -> Vec<Item> {
        let mut items = vec![Item::of(
            "group-name",
            if self.data.groups.contains_key(&id) {
                "Change group…"
            } else {
                "Add to group…"
            },
            Input::Edit(id, Field::Group),
        )];
        if self.data.groups.contains_key(&id) {
            items.push(Item::of(
                "group-remove",
                "Remove from group",
                Input::Ungroup(id),
            ));
        }
        items
    }

    fn projects_for(&self, t: &Thread) -> Vec<Item> {
        self.data
            .overview
            .projects
            .iter()
            .filter(|p| p.id != t.project)
            .take(PROJECTS)
            .map(|p| Item::of(&format!("move-{}", p.id), &p.name, Input::Move(t.id, p.id)))
            .collect()
    }

    fn copies(&self, id: i64) -> Vec<Item> {
        let mut items = vec![Item::of("copy-id", "Thread ID", Input::Copy(id, Text::Id))];
        if self.thread_place(id).is_some() {
            items.push(Item::of(
                "copy-branch",
                "Branch",
                Input::Copy(id, Text::Branch),
            ));
        }
        if self.thread_root(id).is_some() {
            items.push(Item::of("copy-path", "Path", Input::Copy(id, Text::Path)));
        }
        items
    }

    /// The menu for a project's row.
    pub fn project_menu(&self) -> Option<El> {
        let id = self.threads.project?;
        let project = self.data.overview.projects.iter().find(|p| p.id == id)?;
        let new = Item::of("project-new", "New thread", Input::NewIn(id));
        let tasks = Item::of("project-tasks", "Tasks", Input::ProjectTasks(id));
        let open = if project.roots.is_empty() {
            Vec::new()
        } else {
            vec![
                Item::of("project-path", "Copy path", Input::ProjectPath(id)),
                Item::of(
                    "project-terminal",
                    "Open in Terminal",
                    Input::ProjectIn(id, true),
                ),
                Item::of("project-t3", "Open in T3 Code", Input::ProjectIn(id, false)),
            ]
        };
        let mut last = vec![
            Item::of("project-rename", "Rename", Input::RenameProject(id)).hint("F2"),
            Item::of(
                "project-settings",
                "Change folder…",
                Input::ProjectSettings(id),
            ),
        ];
        if self.scratch(project) {
            last.clear();
        }
        let gone = vec![Item {
            red: true,
            ..Item::of("project-remove", "Remove project…", Input::AskProject(id))
        }];
        let menu = self.menu(
            "project-menu",
            "Project actions",
            210.,
            [vec![new, tasks], open, last, gone],
        );
        Some(
            self.attach(
                menu.modal_tx(true, |s: &mut Self, _| s.close_thread_menus())
                    .modal_secondary_repost(true),
                format!("project-row-{id}"),
                (Side::Right, Align::Start, 6.),
            ),
        )
    }
}
