//! The list over the prompt, and one task's row as every list draws it.
use super::{ADD, Input, ROW, Stage, TITLE, Task};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, button, over_row, scroll, small, turning},
    layout::Pane,
};
use num_traits::ToPrimitive;
use rune::{El, TextEdit, Transition, col, el, row, text, text_input};

/// Rows before the list scrolls.
const SHOWN: f32 = 6.;

pub(super) fn act(input: Input) -> Action {
    Action::Task(input)
}

pub(super) fn share(done: usize, all: usize) -> f32 {
    let part = |n: usize| n.to_f32().unwrap_or(0.);
    if all == 0 { 0. } else { part(done) / part(all) }
}

impl Studio {
    /// The thread's list, on the prompt's shoulder until it is put away.
    pub fn task_card(&self, pane: &Pane, multiple: bool) -> Option<El> {
        let thread = pane.target.thread?;
        let tasks = self.data.tasks.get(&thread).filter(|t| !t.is_empty())?;
        let c = self.data.colors;
        let n = pane.number;
        let done = tasks.iter().filter(|t| t.state == Stage::Done).count();
        let folded = multiple
            || n != self.active.number
            || self.tasks.folded.contains(&thread)
            || self.tasks.popup.is_some();
        let mut card = c
            .frost(col())
            .key(format!("pane-{n}/tasks"))
            .w_full()
            .max_w(self.column_width())
            .px(4.)
            .py(3.)
            .radius(c.round(12.))
            .border(1., c.text.alpha(if c.dark() { 0.06 } else { 0.09 }))
            .child(self.task_head(thread, tasks, done, folded));
        if !folded {
            let height = tasks.iter().fold(0., |sum, t| sum + self.task_height(t));
            let list = tasks
                .iter()
                .fold(scroll(format!("tasks-{thread}")), |list, t| {
                    list.child(self.task_row(t))
                });
            card = card
                .child(col().h(height.min(ROW * SHOWN + 96.)).child(list))
                .child(self.add_line(ADD, "Add a task", &self.tasks.new, act(Input::Add(thread))));
        }
        Some(card)
    }

    fn task_head(&self, thread: i64, tasks: &[Task], done: usize, folded: bool) -> El {
        let c = self.data.colors;
        let all = tasks.len();
        let current = tasks
            .iter()
            .find(|t| t.state == Stage::Doing)
            .or_else(|| tasks.iter().find(|t| t.state != Stage::Done));
        let words = match current {
            Some(task) if folded => task.title.clone(),
            Some(_) => "Tasks".into(),
            None => "All done".into(),
        };
        let main = button(
            format!("tasks-fold-{thread}"),
            format!("Tasks, {done} of {all} done"),
            c,
            act(Input::Fold(thread)),
        )
        .h(ROW)
        .px(6.)
        .grow(1.)
        .shrink()
        .min_w(0.)
        .child(turning(!folded, 13., c.muted))
        .child(
            text(words)
                .font(LABEL)
                .color(c.text)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
        .child(el().grow(1.))
        .child(self.task_meter(share(done, all)))
        .child(text(format!("{done}/{all}")).font(CAPTION).color(c.muted));
        let mut head = row().center_y().gap(1.).child(main).child(small(
            format!("tasks-page-{thread}"),
            "Open the full page",
            Icon::Out,
            c,
            act(Input::Page),
        ));
        if done == all {
            head = head.child(small(
                format!("tasks-away-{thread}"),
                "Put away",
                Icon::X,
                c,
                act(Input::Away(thread)),
            ));
        }
        head
    }

    /// How much of something is done.
    pub(super) fn task_meter(&self, share: f32) -> El {
        let c = self.data.colors;
        let fill = el()
            .pin_frac(Some(0.), Some(0.), Some(1. - share), Some(0.))
            .radius(2.)
            .fill(c.signal);
        el().w(44.)
            .h(4.)
            .radius(2.)
            .shrink_by(0.)
            .fill(c.text.alpha(0.12))
            .child(self.paced(fill, Transition::opacity()))
    }

    fn written_task(&self, id: i64) -> Option<&super::Writing> {
        self.tasks.writing.as_ref().filter(|w| w.id == id)
    }

    pub(super) fn task_height(&self, task: &Task) -> f32 {
        if self.written_task(task.id).is_some() {
            ROW + 66.
        } else {
            ROW
        }
    }

    /// A task on one line. Its details open under it.
    pub(super) fn task_row(&self, task: &Task) -> El {
        let c = self.data.colors;
        let id = task.id;
        let done = task.state == Stage::Done;
        let ink = if done { c.muted } else { c.text };
        let line = row()
            .hover_group()
            .h(ROW)
            .px(4.)
            .gap(3.)
            .center_y()
            .radius(c.round(6.))
            .child(self.task_mark(task));
        if let Some(w) = self.written_task(id) {
            return self.task_form(task, w, line);
        }
        let mut name = button(
            format!("task-open-{id}"),
            task.title.clone(),
            c,
            act(Input::Open(id)),
        )
        .h(ROW)
        .px(5.)
        .grow(1.)
        .shrink()
        .min_w(0.)
        .child(
            text(task.title.clone())
                .font(LABEL)
                .color(ink)
                .min_w(0.)
                .shrink()
                .truncate(),
        );
        if !task.detail.is_empty() {
            name = name
                .help(task.detail.clone())
                .child(Icon::More.draw(12., c.muted.alpha(0.8)));
        }
        let tools = row().child(self.task_tool("task-remove", task, "Remove", Icon::Trash));
        line.key(format!("task-{id}"))
            .child(name)
            .child(over_row(tools, false, c))
    }

    /// A task open for writing.
    fn task_form(&self, task: &Task, w: &super::Writing, line: El) -> El {
        let c = self.data.colors;
        let id = task.id;
        let title = field(TITLE, "Title", &w.title, c.text, c.muted)
            .single_line()
            .on_edit_opt(|s: &mut Self| s.tasks.writing.as_mut().map(|w| &mut w.title))
            .on_submit(|s: &mut Self, _| s.keep_writing());
        let detail = field("task-detail", "Details", &w.detail, c.muted, c.muted)
            .on_edit_opt(|s: &mut Self| s.tasks.writing.as_mut().map(|w| &mut w.detail));
        col()
            .key(format!("task-{id}"))
            .radius(c.round(8.))
            .fill(c.text.alpha(0.05))
            .child(
                line.child(row().grow(1.).min_w(0.).px(5.).child(title))
                    .child(self.task_tool("task-remove", task, "Remove", Icon::Trash))
                    .child(self.task_tool("task-close", task, "Done writing", Icon::Check)),
            )
            .child(
                col()
                    .h(62.)
                    .pl(36.)
                    .pr(8.)
                    .child(scroll(format!("task-detail-{id}")).child(detail)),
            )
    }

    fn task_tool(&self, key: &str, task: &Task, label: &'static str, icon: Icon) -> El {
        let input = if key == "task-remove" {
            Input::Remove(task.id)
        } else {
            Input::Open(task.id)
        };
        small(
            format!("{key}-{}", task.id),
            label,
            icon,
            self.data.colors,
            act(input),
        )
        .w(22.)
        .h(22.)
    }

    /// Where a task stands. A press finishes it or takes that back.
    fn task_mark(&self, task: &Task) -> El {
        let c = self.data.colors;
        let (label, next) = match task.state {
            Stage::Done => ("Done", Stage::Todo),
            Stage::Doing => ("Working on it", Stage::Done),
            Stage::Waiting => ("Waits for you", Stage::Todo),
            Stage::Todo => ("Not started", Stage::Done),
        };
        let mark = match task.state {
            Stage::Done => Icon::Settle.draw(15., c.signal),
            Stage::Doing => Icon::Working.draw(15., c.signal),
            Stage::Waiting => Icon::Ask.draw(15., c.error),
            Stage::Todo => el()
                .w(13.)
                .h(13.)
                .radius(6.5)
                .border(1.5, c.muted.alpha(0.7)),
        };
        button(
            format!("task-mark-{}", task.id),
            label,
            c,
            act(Input::Set(task.id, next)),
        )
        .w(24.)
        .h(24.)
        .px(0.)
        .center()
        .shrink_by(0.)
        .help(label)
        .child(mark)
    }

    /// A line to type a new one into. Enter adds it.
    pub(super) fn add_line(
        &self,
        key: &'static str,
        hint: &'static str,
        edit: &TextEdit,
        add: Action,
    ) -> El {
        let c = self.data.colors;
        let input = field(key, hint, edit, c.text, c.muted)
            .single_line()
            .on_edit(move |s: &mut Self| {
                if key == ADD {
                    &mut s.tasks.new
                } else {
                    &mut s.tasks.new_goal
                }
            })
            .on_submit(move |s: &mut Self, tx| s.act(add.clone(), tx));
        row()
            .h(ROW)
            .px(4.)
            .gap(3.)
            .center_y()
            .child(
                row()
                    .w(24.)
                    .center()
                    .shrink_by(0.)
                    .child(Icon::Add.draw(14., c.muted)),
            )
            .child(row().grow(1.).min_w(0.).px(5.).child(input))
    }

    /// The message that sends a thread on, as a mark in its conversation.
    pub fn task_mark_line(&self, message: &omarchycode::Message) -> Option<El> {
        if message.role != "user" || message.body != super::GO_ON {
            return None;
        }
        let c = self.data.colors;
        Some(
            row()
                .key(format!("message-{}", message.id))
                .max_w(self.column_width())
                .w_full()
                .h(26.)
                .gap(7.)
                .center_y()
                .child(Icon::Settle.draw(14., c.signal))
                .child(text("Went on with the tasks").font(LABEL).color(c.muted)),
        )
    }
}

fn field(
    key: &'static str,
    label: &'static str,
    edit: &TextEdit,
    ink: rune::Color,
    hint: rune::Color,
) -> El {
    text_input(edit, LABEL)
        .key(key)
        .label(label)
        .placeholder(label, hint)
        .color(ink)
        .w_full()
        .min_w(0.)
}
