//! A thread's tasks beside its conversation, where T3 Code keeps its card
//! about the thread, and the button at the top right that shows or hides
//! them. Panes too narrow for that have them on the prompt's shoulder.
use super::{ADD, Input, ROW, Stage, State, Task, view::act};
use crate::{
    Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, small, turning},
    layout::Pane,
};
use rune::{Edge, El, ScrollSpec, Transition, Tx, col, el, row, text};

const WIDTH: f32 = 280.;
const GAP: f32 = 10.;
/// The least a conversation keeps when the list takes room from it.
const LEAST: f32 = 460.;
/// Rows over the prompt before the list scrolls.
const SHOWN: f32 = 6.;

impl State {
    /// Remembers the room there is, which decides where the list goes.
    pub fn measure(&self, single: bool, size: [f32; 2]) {
        self.room.set((single, size));
    }

    fn beside(&self) -> bool {
        let (single, [width, _]) = self.room.get();
        single && width >= LEAST + WIDTH + GAP
    }
}

impl Studio {
    fn thread_tasks(&self, thread: i64) -> &[Task] {
        self.data.tasks.get(&thread).map_or(&[], Vec::as_slice)
    }

    /// Whether a thread's list is open: as chosen, or once it has a task and
    /// there is room for it.
    fn tasks_open(&self, thread: i64) -> bool {
        let chosen = self.tasks.open.get(&thread).copied();
        chosen.unwrap_or_else(|| self.tasks.beside() && !self.thread_tasks(thread).is_empty())
    }

    pub(super) fn toggle_tasks(&mut self, pane: u8, tx: &mut Tx) {
        self.close_menus();
        let Some(thread) = self.pane(pane).and_then(|p| p.target.thread) else {
            return;
        };
        let other = pane != self.active.number;
        self.activate(pane);
        self.keep_writing();
        // Only the pane in use has room for an open list.
        let open = (other && !self.tasks.beside()) || !self.tasks_open(thread);
        self.tasks.open.insert(thread, open);
        if open && self.thread_tasks(thread).is_empty() {
            tx.focus(ADD, true);
        }
        tx.animated();
    }

    /// "2/5", once there is a task.
    pub fn tasks_word(&self, thread: i64) -> Option<String> {
        let list = self.thread_tasks(thread);
        (!list.is_empty()).then(|| format!("{}/{}", done(list), list.len()))
    }

    /// One per thread, with how many of its tasks are done.
    pub fn tasks_button(&self, pane: &Pane) -> Option<El> {
        let thread = pane.target.thread?;
        if self.extend.hides("tasks") {
            return None;
        }
        let c = self.data.colors;
        let list = self.thread_tasks(thread);
        // Without a task it waits in the thread's details.
        if list.is_empty() && !self.tasks_open(thread) {
            return None;
        }
        let done = done(list);
        let label = format!("Tasks, {done} of {} done", list.len());
        let mut face = button(
            format!("pane-{}/tasks-open", pane.number),
            label.clone(),
            c,
            act(Input::Toggle(pane.number)),
        )
        .h(28.)
        .min_w(28.)
        .center()
        .gap(5.)
        .shrink_by(0.)
        .help(label)
        .child(Icon::Tasks.draw(17., c.muted));
        if list.is_empty() {
            face = face.px(0.);
        } else {
            let count = format!("{done}/{}", list.len());
            face = face
                .px(6.)
                .child(text(count).font(CAPTION).color(c.muted).shrink_by(0.));
        }
        if self.tasks_open(thread) && (self.tasks.beside() || pane.number == self.active.number) {
            face = face.fill(c.tint);
        }
        Some(face)
    }

    /// The conversation with its tasks at the top right. They float over the
    /// empty margin where it is wide enough, and otherwise get their own room.
    pub fn beside_tasks(&self, pane: &Pane, stage: El) -> El {
        let open = pane
            .target
            .thread
            .filter(|id| self.tasks.beside() && self.tasks_open(*id));
        let (_, [width, height]) = self.tasks.room.get();
        let floats = width - self.column_width() >= 2. * (WIDTH + GAP);
        let mut line = row()
            .key(format!("pane-{}/beside", pane.number))
            .grow(1.)
            .min_h(0.)
            .w_full()
            .child(stage.w(0.).min_w(0.).h_full());
        if let Some(thread) = open {
            if !floats {
                line = line.child(el().w(WIDTH + GAP).shrink_by(0.));
            }
            let card = self
                .side_card(pane, thread, height)
                .pin(None, Some(2.), Some(2.), None);
            line = line.child(self.paced(card, Transition::move_edge(Edge::Trailing)));
        }
        line
    }

    fn side_card(&self, pane: &Pane, thread: i64, height: f32) -> El {
        let c = self.data.colors;
        let tasks = self.thread_tasks(thread);
        let head = row()
            .h(30.)
            .pl(8.)
            .gap(6.)
            .center_y()
            .child(text("Tasks").font(TITLE).color(c.text))
            .child(el().grow(1.))
            .children(self.tasks_count(tasks))
            .children(self.tasks_ends(pane, thread, tasks));
        c.frost(col())
            .key(format!("pane-{}/tasks", pane.number))
            .role("region")
            .label("Tasks")
            .w(WIDTH)
            .padding(6.)
            .radius(c.round(16.))
            .border(1., c.text.alpha(if c.dark() { 0.07 } else { 0.1 }))
            .child(head)
            .child(self.task_lines(thread, tasks, (height * 0.6).max(ROW * 3.)))
            .child(self.add_task(thread))
    }

    /// The rows, which scroll once they are taller than there is room for.
    fn task_lines(&self, thread: i64, tasks: &[Task], tall: f32) -> El {
        tasks.iter().fold(
            col()
                .key(format!("tasks-{thread}"))
                .w_full()
                .scroll(ScrollSpec::default())
                .max_h(tall),
            |list, task| list.child(self.task_row(task)),
        )
    }

    fn add_task(&self, thread: i64) -> El {
        self.add_line(ADD, "Add a task", &self.tasks.new, act(Input::Add(thread)))
    }

    fn tasks_count(&self, tasks: &[Task]) -> Vec<El> {
        let c = self.data.colors;
        let (done, all) = (done(tasks), tasks.len());
        if all == 0 {
            return Vec::new();
        }
        let count = text(format!("{done}/{all}")).font(CAPTION).color(c.muted);
        vec![self.task_meter(super::view::share(done, all)), count]
    }

    /// The whole project's tasks, and a way to close the list: for good once
    /// all of it is done.
    fn tasks_ends(&self, pane: &Pane, thread: i64, tasks: &[Task]) -> [El; 2] {
        let c = self.data.colors;
        let finished = !tasks.is_empty() && done(tasks) == tasks.len();
        let (key, label, close) = if finished {
            ("tasks-away", "Put away", Input::Away(thread))
        } else {
            ("tasks-hide", "Hide", Input::Toggle(pane.number))
        };
        let end = |key: String, label, icon, input| small(key, label, icon, c, act(input)).w(26.);
        [
            end(
                format!("tasks-page-{thread}"),
                "This project's tasks",
                Icon::Out,
                Input::Page,
            ),
            end(format!("{key}-{thread}"), label, Icon::X, close),
        ]
    }

    /// The list on the prompt's shoulder, where nothing fits beside.
    pub fn task_strip(&self, pane: &Pane) -> Option<El> {
        let thread = pane.target.thread.filter(|_| !self.tasks.beside())?;
        let tasks = self.thread_tasks(thread);
        let open = pane.number == self.active.number && self.tasks_open(thread);
        if tasks.is_empty() && !open {
            return None;
        }
        let c = self.data.colors;
        let mut card = c
            .frost(col())
            .key(format!("pane-{}/tasks", pane.number))
            .w_full()
            .max_w(self.column_width())
            .px(4.)
            .py(3.)
            .radius(c.round(12.))
            .border(1., c.text.alpha(if c.dark() { 0.06 } else { 0.09 }))
            .child(self.strip_head(pane, thread, open));
        if open {
            card = card
                .child(self.task_lines(thread, tasks, ROW * SHOWN))
                .child(self.add_task(thread));
        }
        Some(card)
    }

    fn strip_head(&self, pane: &Pane, thread: i64, open: bool) -> El {
        let c = self.data.colors;
        let tasks = self.thread_tasks(thread);
        let (done, all) = (done(tasks), tasks.len());
        let current = tasks
            .iter()
            .find(|t| t.state == Stage::Doing)
            .or_else(|| tasks.iter().find(|t| t.state != Stage::Done));
        let words = match current {
            Some(task) if !open => task.title.clone(),
            None if all > 0 => "All done".into(),
            _ => "Tasks".into(),
        };
        let main = button(
            format!("tasks-fold-{thread}"),
            format!("Tasks, {done} of {all} done"),
            c,
            act(Input::Toggle(pane.number)),
        )
        .h(ROW)
        .px(6.)
        .grow(1.)
        .shrink()
        .min_w(0.)
        .child(turning(open, 13., c.muted))
        .child(
            text(words)
                .font(LABEL)
                .color(c.text)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
        .child(el().grow(1.))
        .children(self.tasks_count(tasks));
        let ends = self.tasks_ends(pane, thread, tasks);
        let keep = if done == all && all > 0 { 2 } else { 1 };
        row()
            .center_y()
            .gap(1.)
            .child(main)
            .children(ends.into_iter().take(keep))
    }
}

fn done(tasks: &[Task]) -> usize {
    tasks.iter().filter(|t| t.state == Stage::Done).count()
}
