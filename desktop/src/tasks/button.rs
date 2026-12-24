//! The Tasks button at the top right of a thread, and its list in a popup.
use super::{ADD, Input, ROW, Stage, view::act};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, scroll, small},
    layout::Pane,
};
use rune::{Align, El, Side, col, el, row, text};

const WIDTH: f32 = 340.;
/// How tall the list gets before it scrolls.
const TALL: f32 = 340.;

impl Studio {
    /// One per thread, with how many of its tasks are done.
    pub fn tasks_button(&self, pane: &Pane) -> Option<El> {
        let thread = pane.target.thread?;
        if self.extend.hides("tasks") {
            return None;
        }
        let c = self.data.colors;
        let list = self.data.tasks.get(&thread).map_or(&[][..], Vec::as_slice);
        let done = list.iter().filter(|t| t.state == Stage::Done).count();
        let label = if list.is_empty() {
            "Tasks".to_owned()
        } else {
            format!("Tasks, {done} of {} done", list.len())
        };
        let mut face = button(
            format!("pane-{}/tasks-open", pane.number),
            label.clone(),
            c,
            act(Input::Popup(pane.number)),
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
        if self.tasks.popup == Some(pane.number) {
            face = face.fill(c.tint);
        }
        Some(face)
    }

    pub fn tasks_popup(&self) -> Option<El> {
        let number = self.tasks.popup?;
        if self.panel.is_some() || self.active.number != number {
            return None;
        }
        let c = self.data.colors;
        let thread = self.active.target.thread?;
        let tasks = self.data.tasks.get(&thread).map_or(&[][..], Vec::as_slice);
        let height: f32 = tasks.iter().map(|t| self.task_height(t)).sum();
        let list = tasks.iter().fold(scroll("tasks-popup-list"), |list, t| {
            list.child(self.task_row(t))
        });
        let head = row()
            .h(40.)
            .pl(8.)
            .center_y()
            .child(text("Tasks").font(TITLE).color(c.text))
            .child(el().grow(1.))
            .child(small(
                "tasks-popup-page",
                "This project's tasks",
                Icon::Out,
                c,
                act(Input::Page),
            ));
        let mut body = col().w_full().px(6.).pb(6.).child(head);
        if tasks.is_empty() {
            body = body.child(
                text("Nothing yet. The agent adds steps too.")
                    .font(LABEL)
                    .color(c.muted)
                    .px(8.)
                    .pb(6.),
            );
        } else {
            body = body.child(col().h(height.clamp(ROW, TALL)).child(list));
        }
        let add = Action::Task(Input::Add(thread));
        body = body.child(self.add_line(ADD, "Add a task", &self.tasks.new, add));
        Some(
            self.attach(
                c.popover(col().key("tasks-popup").w(WIDTH))
                    .role("dialog")
                    .label("Tasks")
                    .modal_tx(true, |s: &mut Self, _| {
                        s.close_tasks();
                    })
                    .child(body),
                format!("pane-{number}/tasks-open"),
                (Side::Bottom, Align::End, 6.),
            ),
        )
    }

    /// Saves what was being written in the popup and closes it.
    pub fn close_tasks(&mut self) -> bool {
        let open = self.tasks.popup.take().is_some();
        if open {
            self.keep_writing();
        }
        open
    }
}
