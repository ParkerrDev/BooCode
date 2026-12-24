//! What comes over a page on the iPhone: the system's sheets and alerts.
use super::{
    Icon, Style,
    apple::{Group, Item, flat},
    computers::computer_name,
    sheets,
};
use crate::{
    Invite, State,
    aside::Sheet,
    net::Gateway,
    pocket::{Act, Task, TaskChange},
};
use rune::TextEdit;
use serde_json::{Value, json};

/// A sheet: its name for the system, its title, and its buttons.
struct Over<'a> {
    key: &'a str,
    title: &'a str,
    ends: Vec<Item>,
}

fn close() -> Item {
    Item::new("close-sheet", "Close", |s, _| s.aside.sheet = None).always()
}

impl Style<'_> {
    /// The open sheet, described for the system.
    pub(super) fn over(&self, s: &State) -> Option<Value> {
        let sheet = s.aside.sheet?;
        self.teach(&[close()]);
        let plain = |key, title| Over {
            key,
            title,
            ends: Vec::new(),
        };
        let (over, groups) = match sheet {
            Sheet::Rename(id) => return Some(self.rename_alert(s, id)),
            Sheet::Delete(id) => return Some(self.delete_alert(s, id)),
            Sheet::Invite => return Some(self.invite_alert(s)),
            Sheet::Joined => Self::joined_sheet(s),
            Sheet::Projects => (plain("projects", "Projects"), self.projects(s)),
            Sheet::Shown => (plain("shown", "Show"), sheets::shown(s)),
            Sheet::Thread(id) => {
                let title = sheets::thread_title(s, id);
                (plain("thread", title), sheets::thread(s, id))
            }
            Sheet::Tasks => (plain("tasks", "Tasks"), task_rows(s)),
            Sheet::Models => (plain("models", "Model"), Self::model_menu(s)),
            Sheet::Computers => (plain("computers", "Computers"), self.pick_computer(s)),
            Sheet::Computer(slot) => {
                let title = computer_name(s, slot);
                (plain("computer", title), self.one_computer(s, slot))
            }
        };
        let groups = flat(groups);
        self.teach(&over.ends);
        self.teach_all(&groups);
        Some(json!({
            "key": format!("sheet-{}", over.key),
            "title": over.title,
            "trailing": over.ends.iter().map(Item::json).collect::<Vec<_>>(),
            "sections": groups.iter().map(Group::json).collect::<Vec<_>>(),
        }))
    }

    fn alert(&self, (key, title, words): (&str, &str, &str), items: &[Item]) -> Value {
        self.teach(items);
        json!({
            "kind": "alert",
            "key": key,
            "title": title,
            "message": words,
            "items": items.iter().map(Item::json).collect::<Vec<_>>(),
        })
    }

    fn rename_alert(&self, s: &State, id: i64) -> Value {
        let save = Item::still("rename-save", "Save")
            .hears(move |s, name, tx| {
                s.aside.sheet = None;
                let name = name.trim();
                if !name.is_empty() {
                    s.organize(id, Act::Rename(name.to_owned()), tx);
                }
            })
            .always()
            .with("style", "main");
        let cancel = close().with("style", "cancel");
        let mut alert = self.alert(("rename", "Rename", ""), &[cancel, save]);
        let field = json!({"key": "rename", "text": s.aside.name.text, "hint": "Name"});
        if let Some(facts) = alert.as_object_mut() {
            facts.insert("field".into(), field);
        }
        alert
    }

    fn delete_alert(&self, s: &State, id: i64) -> Value {
        let words = format!(
            "“{}” is deleted on your computer too.",
            sheets::thread_title(s, id)
        );
        let delete = Item::new("delete-now", "Delete", move |s, tx| {
            s.organize(id, Act::Delete, tx);
        })
        .always()
        .when("danger", true);
        let keep = Item::new("delete-keep", "Cancel", |s, _| s.aside.sheet = None)
            .always()
            .with("style", "cancel");
        self.alert(("delete", "Delete thread?", &words), &[keep, delete])
    }

    fn invite_alert(&self, s: &State) -> Value {
        let name = match &s.invitation {
            Some(Invite::Home(home)) => home.name.as_str(),
            _ => "",
        };
        let words = format!("This phone will open threads on {name}.");
        let connect = Item::new("pair", "Connect", |s, _| {
            s.aside.sheet = None;
            s.connect();
        })
        .with("style", "main");
        let cancel = Item::new("cancel-pair", "Cancel", |s, _| {
            s.invitation = None;
            s.aside.sheet = None;
        })
        .always()
        .with("style", "cancel");
        self.alert(("invite", "Add this computer?", &words), &[cancel, connect])
    }

    /// A computer is being added, or stands in the list now.
    fn joined_sheet(s: &State) -> (Over<'static>, Vec<Group>) {
        let still = |key: String, name: &str| Item::still(key, name).when("still", true);
        if let Some(name) = &s.aside.joining {
            let row = still("joining".into(), name).icon(Icon::Devices);
            let over = Over {
                key: "joined",
                title: "Connecting",
                ends: Vec::new(),
            };
            return (over, vec![Group::of([row.when("busy", true)])]);
        }
        let fleet = s.gateway.as_ref().and_then(Gateway::fleet);
        let members = fleet.into_iter().flat_map(|f| &f.members).map(|m| {
            still(format!("joined-{}", m.slot), &m.home.name)
                .icon(Icon::Devices)
                .when("ticked", true)
        });
        let another = Item::new("scan-another", "Scan another computer", State::open_camera)
            .icon(Icon::Scan)
            .when("link", true);
        let over = Over {
            key: "joined",
            title: "Connected",
            ends: vec![Item::new("done", "Done", |s, _| s.aside.sheet = None).always()],
        };
        (over, vec![Group::of(members), Group::of([another])])
    }

    /// The models as a menu: how hard it thinks, the favorites, then each
    /// provider's.
    pub(super) fn model_menu(s: &State) -> Vec<Group> {
        let now = Self::chosen(s);
        let plain = s.plain_providers();
        let models: Vec<_> = s.aside.models.iter().chain(&plain).collect();
        if models.is_empty() {
            let wait = Item::still("models-wait", "Loading…").when("off", true);
            return vec![Group::of([wait])];
        }
        let row = |model: &crate::pocket::Model| {
            let choice = model.clone();
            let key = format!("model-{}-{}", model.provider, model.id);
            Item::new(key, &model.name, move |s, tx| {
                s.choose_model(&choice, None, tx);
                s.aside.sheet = None;
            })
            .quiet()
            .when("ticked", sheets::runs(model, now))
        };
        let mut all = Vec::new();
        let current = models.iter().find(|m| sheets::runs(m, now));
        all.extend(current.and_then(|m| efforts(s, m)).map(|e| Group::of([e])));
        let liked: Vec<Item> = models
            .iter()
            .filter(|m| m.favorite)
            .map(|m| row(m))
            .collect();
        if !liked.is_empty() {
            all.push(Group::named("Favorites", liked));
        }
        let mut providers: Vec<(&str, Vec<Item>)> = Vec::new();
        for model in models {
            let name = model.provider.as_str();
            match providers.iter_mut().find(|(known, _)| *known == name) {
                Some((_, rows)) => rows.push(row(model)),
                None => providers.push((name, vec![row(model)])),
            }
        }
        all.push(Group::of(providers.into_iter().map(|(name, rows)| {
            Item::still(format!("models-of-{name}"), name).menu(vec![Group::of(rows)])
        })));
        all
    }
}

/// How hard the model that runs here should think.
fn efforts(s: &State, model: &crate::pocket::Model) -> Option<Item> {
    if model.levels.is_empty() {
        return None;
    }
    let now = s.aside.pick.level.as_deref().unwrap_or(&model.level);
    let rows = model.levels.iter().map(|level| {
        let (choice, to) = (model.clone(), level.clone());
        Item::new(
            format!("level-{level}"),
            sheets::title_case(level),
            move |s, tx| {
                s.choose_model(&choice, Some(to.clone()), tx);
                s.aside.pick.level = Some(to.clone());
                s.aside.sheet = None;
            },
        )
        .quiet()
        .when("ticked", level == now)
    });
    Some(
        Item::still("effort", "Effort")
            .icon(Icon::Gauge)
            .with("detail", sheets::title_case(now))
            .menu(vec![Group::of(rows)]),
    )
}

fn task_rows(s: &State) -> Vec<Group> {
    let mut list = Group::of(s.aside.tasks.iter().map(|task| task_row(s, task)));
    let mut all = Vec::new();
    if s.aside.tasks.is_empty() && !s.ws.control {
        list = Group::of([Item::still("no-tasks", "No tasks")
            .when("faint", true)
            .when("still", true)]);
    }
    all.push(list);
    if s.ws.control {
        let add = Item::still("task-new", "Add a task")
            .hears(|s, title, _| {
                s.aside.task = TextEdit::new(title);
                s.add_task();
            })
            .always()
            .quiet()
            .when("input", true);
        let mut group = Group::of([add]);
        if s.aside.tasks.is_empty() {
            all.clear();
            group = group.note("Agents keep their list here. Add one and they read it as they go.");
        }
        all.push(group);
    }
    all
}

fn task_row(s: &State, task: &Task) -> Item {
    let (id, done) = (task.id, task.state == "done");
    let symbol = match task.state.as_str() {
        "done" => "checkmark.circle.fill",
        "doing" => "circle.dotted.circle",
        _ => "circle",
    };
    let row = Item::new(format!("task-check-{id}"), &task.title, move |s, tx| {
        tx.haptic(rune::Haptic::Selection);
        s.change_task(TaskChange::Done(id, !done));
    })
    .always()
    .quiet()
    .with("symbol", symbol)
    .when("faint", done);
    if !s.ws.control {
        return row.when("still", true);
    }
    row.swipe(
        Item::new(format!("task-remove-{id}"), "Remove", move |s, _| {
            s.change_task(TaskChange::Remove(id));
        })
        .always(),
    )
}
