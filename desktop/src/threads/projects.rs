//! A project in the sidebar, as T3 Code draws one: its own icon, its whole
//! name, and what can be done with it on hover, on a double click and in the
//! menu. Nothing holds room for a button that is not there.
use super::{Input, Reply};
use crate::{
    Action, Studio, Target,
    controls::{CAPTION, Icon, TITLE, button, small, turning},
    identity::monogram,
    worker::Event,
};
use omarchycode::Project;
use rune::{El, Image, ImageCache, Key, SurfaceFit, TextEdit, TextStyle, Tx, Waker, el, row, text};
use std::collections::BTreeMap;

const ICON: f32 = 18.;
/// Folders one round of looking for icons reads.
const ROUND: usize = 64;
const HELD: usize = 512;

/// The icons found in project folders.
#[derive(Default)]
pub struct Marks {
    cache: Option<ImageCache>,
    /// Every folder asked about, with the icon it turned out to have.
    held: BTreeMap<String, Option<Image>>,
}

/// A folder and the image found in it.
pub type Found = Vec<(String, Option<Vec<u8>>)>;

impl Marks {
    pub fn start(&mut self, wake: Waker) {
        self.cache = Some(ImageCache::new(wake));
    }

    pub fn forget(&mut self) {
        self.held.clear();
    }

    pub fn keep(&mut self, found: Found) {
        let Some(cache) = &self.cache else { return };
        for (root, bytes) in found {
            let image = bytes.map(|bytes| cache.load_scaled(bytes, 24., 2.));
            self.held.insert(root, image);
        }
    }

    fn get(&self, root: &str) -> Option<&Image> {
        let image = self.held.get(root)?.as_ref()?;
        (image.is_ready() && image.error().is_none()).then_some(image)
    }
}

/// A project whose name is being changed where it stands.
pub struct Renaming {
    pub project: i64,
    pub text: TextEdit,
}

impl Studio {
    /// Looks for the icons of folders not asked about yet.
    pub fn fetch_marks(&mut self) {
        let marks = &mut self.threads.marks;
        if marks.cache.is_none() {
            return;
        }
        let projects = &self.data.overview.projects;
        let next: Vec<String> = projects
            .iter()
            .filter_map(|p| p.roots.first())
            .filter(|root| !marks.held.contains_key(*root))
            .take(ROUND.min(HELD.saturating_sub(marks.held.len())))
            .cloned()
            .collect();
        if next.is_empty() {
            return;
        }
        for root in &next {
            marks.held.insert(root.clone(), None);
        }
        let Some(worker) = &self.worker else { return };
        // Without its icon a project still has its initials.
        let _sent = worker.task(move |_| {
            let found = next
                .into_iter()
                .map(|root| {
                    let icon = omarchycode::project_icon::find(&root);
                    (root, icon)
                })
                .collect();
            Event::Thread(Reply::Marks(found))
        });
    }

    pub fn scratch(&self, project: &Project) -> bool {
        self.store.as_ref().is_some_and(|s| s.is_scratch(project))
    }

    /// The project's own icon, or its initials.
    pub fn project_mark(&self, id: i64, size: f32) -> El {
        let c = self.data.colors;
        let projects = &self.data.overview.projects;
        let Some(project) = projects.iter().find(|p| p.id == id) else {
            return monogram("Project", size, c);
        };
        if self.scratch(project) {
            return row()
                .w(size)
                .h(size)
                .center()
                .child(Icon::Chat.draw(size - 2., c.muted));
        }
        let root = project.roots.first();
        match root.and_then(|root| self.threads.marks.get(root)) {
            Some(image) => el()
                .w(size)
                .h(size)
                .radius(c.soft(size * 0.25))
                .pixels_fit(image.pixels(), SurfaceFit::Fit),
            None => monogram(&project.name, size, c),
        }
    }

    pub fn project_row(&self, project: &Project, used: bool) -> El {
        let c = self.data.colors;
        let id = project.id;
        if let Some(edit) = self.threads.renaming.as_ref().filter(|e| e.project == id) {
            return row()
                .key(format!("project-row-{id}"))
                .h(32.)
                .px(9.)
                .gap(8.)
                .center_y()
                .radius(c.round(8.))
                .fill(c.text.alpha(0.07))
                .child(self.project_mark(id, ICON))
                .child(self.project_field(edit, TITLE));
        }
        let add = small(
            format!("new-in-{id}"),
            "New thread in this project",
            Icon::New,
            c,
            Action::Thread(Input::NewIn(id)),
        )
        .w(26.)
        .h(26.)
        .fill(c.surface)
        .hover(c.surface.mix(c.text, 0.1))
        .group_opacity(0., 1.)
        .pin(None, Some(3.), Some(3.), None);
        row()
            .key(format!("project-row-{id}"))
            .hover_group()
            .child(self.project_button(project, used))
            .child(add)
    }

    /// The row itself. It folds the threads below, or starts the first one.
    fn project_button(&self, project: &Project, used: bool) -> El {
        let c = self.data.colors;
        let id = project.id;
        let threads = &self.data.overview.threads;
        let count = threads
            .iter()
            .filter(|t| t.project == id && self.listed(t))
            .count();
        let folds = used && count > 0;
        let hidden = folds && self.collapsed.contains(&id);
        let action = if folds {
            Action::Fold(id)
        } else {
            Action::Thread(Input::NewIn(id))
        };
        let mut item = button(format!("project-{id}"), project.name.clone(), c, action)
            .grow(1.)
            .min_w(0.)
            .shrink()
            .help(project.name.clone())
            .child(self.project_mark(id, ICON))
            .child(
                text(project.name.clone())
                    .color(c.text)
                    .font(TITLE)
                    .truncate()
                    .shrink()
                    .min_w(0.),
            );
        if folds {
            item = item.expanded(!hidden);
        }
        if hidden {
            item = item.child(turning(false, 11., c.muted)).child(
                text(count.to_string())
                    .key(format!("project-count-{id}"))
                    .font(CAPTION)
                    .color(c.muted),
            );
        }
        if Target::blank(id) == self.active.target {
            item = item.fill(c.tint);
        }
        Self::project_presses(item, id, !self.scratch(project))
    }

    /// Double-click or F2 renames, Delete asks, and the menu holds the rest.
    fn project_presses(item: El, id: i64, renames: bool) -> El {
        item.on_double_press(move |s: &mut Self, tx: &mut Tx| {
            if renames {
                s.act(Action::Thread(Input::RenameProject(id)), tx);
            }
        })
        .on_key(move |s: &mut Self, event, tx| {
            let input = match event.key {
                Key::Function(2) if renames => Input::RenameProject(id),
                Key::Delete => Input::AskProject(id),
                _ => return false,
            };
            s.act(Action::Thread(input), tx);
            true
        })
        .on_secondary_press(move |s: &mut Self, _, tx| {
            s.close_thread_menus();
            s.act(Action::Thread(Input::Project(Some(id))), tx);
        })
    }

    /// The name itself, open for writing.
    pub fn project_field(&self, edit: &Renaming, font: TextStyle) -> El {
        let c = self.data.colors;
        super::rows::in_place(&edit.text, "project-edit", font, c)
            .label("Project name")
            .placeholder("Name", c.muted)
            .on_edit(|s: &mut Self| match s.threads.renaming.as_mut() {
                Some(edit) => &mut edit.text,
                None => &mut s.name,
            })
            .on_input_key(|s: &mut Self, event, tx| {
                match event.key {
                    Key::Enter => s.act(Action::Thread(Input::CommitProject), tx),
                    Key::Escape => s.threads.renaming = None,
                    _ => return false,
                }
                true
            })
            .on_focus_change(|s: &mut Self, on, tx| {
                if !on {
                    s.act(Action::Thread(Input::CommitProject), tx);
                }
            })
    }

    pub(super) fn rename_project(&mut self, id: i64, tx: &mut Tx) {
        let projects = &self.data.overview.projects;
        let Some(name) = projects.iter().find(|p| p.id == id).map(|p| &p.name) else {
            return;
        };
        self.threads.renaming = Some(Renaming {
            project: id,
            text: super::chosen(name.clone()),
        });
        tx.focus("project-edit", false);
    }

    pub(super) fn commit_project(&mut self) {
        let Some(edit) = self.threads.renaming.take() else {
            return;
        };
        let name = edit.text.text.trim().to_owned();
        let projects = &mut self.data.overview.projects;
        let Some(project) = projects.iter_mut().find(|p| p.id == edit.project) else {
            return;
        };
        if name.is_empty() || name == project.name {
            return;
        }
        let before = project.clone();
        // The row shows the new name at once. A refusal reads the old one back.
        project.name.clone_from(&name);
        self.thread_task(move |s| {
            let root = before.roots.first().map_or("", String::as_str);
            s.edit_project(&before, &name, root)?;
            Ok(Reply::Done)
        });
    }

    /// A blank thread outside every project.
    pub(super) fn new_scratch(&mut self, tx: &mut Tx) {
        let Some(store) = &self.store else { return };
        let made = store.scratch().and_then(|id| Ok((id, store.snapshot()?)));
        match made {
            Ok((id, now)) => {
                self.data.overview.projects = now.projects;
                self.select(Target::blank(id), tx);
            }
            Err(error) => self.note = Some(error.to_string()),
        }
    }
}
