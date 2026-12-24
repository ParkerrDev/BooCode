//! A project's tasks: what it aims for, what is open and what is done.
use super::{ADD_GOAL, Input, Stage, Task};
use crate::{
    Action, Studio,
    controls::{CAPTION, LABEL, TITLE, scroll},
    theme::Colors,
    threads::clock,
};
use rune::{El, col, el, row, text, text_input};

/// Finished tasks drawn at once. The search looks through all of them.
const DONE: usize = 300;

fn heading(c: Colors, words: impl Into<String>) -> El {
    text(words.into())
        .font(TITLE)
        .color(c.text)
        .pt(18.)
        .pb(4.)
        .px(6.)
}

impl Studio {
    /// The project whose tasks these are, by name.
    pub(crate) fn tasks_title(&self) -> String {
        let id = self.task_project();
        let project = self.data.overview.projects.iter().find(|p| p.id == id);
        project.map_or_else(|| "Tasks".into(), |p| format!("{} tasks", p.name))
    }

    pub fn tasks_page(&self) -> El {
        let c = self.data.colors;
        let project = self.task_project();
        let all = self
            .tasks
            .page
            .as_ref()
            .filter(|(id, _)| *id == project)
            .map(|(_, all)| all);
        let Some(all) = all else {
            return text("Reading tasks…").font(LABEL).color(c.muted);
        };
        let words = omarchycode::fuzzy::words(&self.tasks.find.text);
        let wanted = |t: &&Task| {
            omarchycode::fuzzy::distance(
                &words,
                &format!("{} {}", t.title, t.detail).to_lowercase(),
            )
            .is_some()
        };
        let mut list = scroll("project-tasks").child(heading(c, "Goals"));
        for goal in all.goals.iter().filter(wanted) {
            let own = || {
                all.open
                    .iter()
                    .chain(&all.done)
                    .filter(|t| t.goal == Some(goal.id))
            };
            let done = own().filter(|t| t.state == Stage::Done).count();
            list = list.child(self.goal_line(goal, done, own().count()));
        }
        let add = Action::Task(Input::AddGoal(project));
        list = list.child(self.add_line(ADD_GOAL, "Add a goal", &self.tasks.new_goal, add));
        let open: Vec<&Task> = all.open.iter().filter(wanted).collect();
        if !open.is_empty() {
            list = list.child(heading(c, "Open"));
            for task in open {
                list = list.child(self.placed_task(task));
            }
        }
        list = self.done_tasks(list, all.done.iter().filter(wanted));
        col()
            .grow(1.)
            .min_h(0.)
            .child(self.task_finder())
            .child(list)
    }

    fn task_finder(&self) -> El {
        let c = self.data.colors;
        let find = text_input(&self.tasks.find, LABEL)
            .key("tasks-find")
            .single_line()
            .label("Search tasks")
            .placeholder("Search tasks", c.muted)
            .color(c.text)
            .w_full()
            .on_edit(|s: &mut Self| &mut s.tasks.find);
        row()
            .h(34.)
            .px(10.)
            .gap(8.)
            .center_y()
            .radius(c.round(8.))
            .border(1., c.line)
            .child(crate::controls::Icon::Search.draw(14., c.muted))
            .child(find)
    }

    /// Finished tasks, newest first, under the day they were done.
    fn done_tasks<'a>(&self, mut list: El, done: impl Iterator<Item = &'a Task>) -> El {
        let c = self.data.colors;
        let mut day = String::new();
        for task in done.take(DONE) {
            let at = task.finished.unwrap_or_default();
            let when = clock::day(self.now(), at, self.data.sidebar.offset);
            if when != day {
                list = list.child(heading(c, when.clone()));
                day = when;
            }
            list = list.child(self.placed_task(task));
        }
        list
    }

    fn goal_line(&self, goal: &Task, done: usize, all: usize) -> El {
        let c = self.data.colors;
        let row = self.task_row(goal);
        if all == 0 || self.tasks.writing.as_ref().is_some_and(|w| w.id == goal.id) {
            return row;
        }
        row.child(self.task_meter(super::view::share(done, all)))
            .child(
                text(format!("{done}/{all}"))
                    .font(CAPTION)
                    .color(c.muted)
                    .pr(6.),
            )
    }

    /// A task with the thread it belongs to, which a press opens.
    fn placed_task(&self, task: &Task) -> El {
        let c = self.data.colors;
        let row = self.task_row(task);
        let Some(thread) = task.thread.and_then(|id| self.thread(id)) else {
            return row;
        };
        if self.tasks.writing.as_ref().is_some_and(|w| w.id == task.id) {
            return row;
        }
        let title = self.display_title(thread).to_owned();
        let target = omarchycode::Target {
            project: thread.project,
            thread: Some(thread.id),
            parent: None,
        };
        row.child(
            crate::controls::button(
                format!("task-thread-{}", task.id),
                format!("Open {title}"),
                c,
                Action::Select(target),
            )
            .h(22.)
            .px(6.)
            .max_w(180.)
            .shrink_by(0.)
            .child(
                text(title)
                    .font(CAPTION)
                    .color(c.muted)
                    .truncate()
                    .min_w(0.)
                    .shrink(),
            ),
        )
        .child(el().w(26.))
    }
}
