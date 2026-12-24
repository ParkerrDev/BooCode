//! Waiting messages, drawn as the bubbles they will be.

use super::{Input, Queue, WITH_RECOVERY};
use crate::{
    Action, Pane, Studio,
    controls::{CAPTION, Icon, LABEL, button, tool},
    worker::Submission,
};
use rune::{El, col, el, row, text};

/// How many wait in sight before the rest fold away.
const SHOWN: usize = 3;

impl Studio {
    /// The messages in line, at the end of the conversation.
    pub fn queued_rows(&self, pane: &Pane) -> Vec<El> {
        let Some(id) = pane.target.thread else {
            return Vec::new();
        };
        let queue = &pane.queue;
        let all = self.queue_open == Some(id) || queue.len() <= SHOWN;
        let limit = if all { WITH_RECOVERY } else { SHOWN };
        let mut rows: Vec<El> = queue
            .items
            .iter()
            .take(limit)
            .enumerate()
            .map(|(at, input)| self.queued_bubble(id, queue, (at, input)))
            .collect();
        if !all {
            rows.push(self.show_queue(id, queue.len()));
        }
        rows
    }

    fn show_queue(&self, id: i64, total: usize) -> El {
        let c = self.data.colors;
        let label = format!("Show all {total} queued");
        row()
            .key(format!("queue-more-{id}"))
            .w_full()
            .max_w(self.column_width())
            .justify_end()
            .child(
                button(
                    format!("queue-all-{id}"),
                    label.clone(),
                    c,
                    Action::ShowQueue(id),
                )
                .h(26.)
                .child(text(label).font(CAPTION).color(c.muted)),
            )
    }

    fn queued_bubble(&self, id: i64, queue: &Queue, (at, input): (usize, &Submission)) -> El {
        let c = self.data.colors;
        let tag = input.tag;
        let line = col()
            .key(format!("queued-{tag}"))
            .hover_group()
            .w_full()
            .max_w(self.column_width())
            .gap(4.);
        if let Some(editor) = self.queued_editor(id, input) {
            return line.child(editor);
        }
        let mut body = col()
            .shrink()
            .min_w(0.)
            .max_w((self.column_width() * 0.8).min(900.))
            .px(12.)
            .py(10.)
            .gap(6.)
            .radius(c.round(16.))
            .border(1., c.text.alpha(0.16))
            .child(
                text(super::edit::preview(input))
                    .font(self.message_style())
                    .color(c.text.alpha(0.72))
                    .max_lines(4)
                    .wrap_anywhere(),
            );
        let files = input.files.len();
        if files > 0 {
            let label = if files == 1 {
                "1 file".to_owned()
            } else {
                format!("{files} files")
            };
            body = body.child(text(label).font(CAPTION).color(c.muted));
        }
        let doubt = input.doubt.as_ref().map(|doubt| {
            let (words, why) = self.doubt_words(id, doubt);
            let words = text(words)
                .key(format!("queued-{tag}-doubt"))
                .help(why)
                .font(CAPTION.lh(17.))
                .color(c.muted)
                .min_w(0.)
                .shrink()
                .wrap();
            row().w_full().justify_end().child(words)
        });
        line.child(row().w_full().justify_end().child(el().w(28.)).child(body))
            .children(doubt)
            .child(self.queued_tools(id, queue, (at, input)))
    }

    /// One of the two answers to whether it arrived, so it is a word like the
    /// other one.
    fn doubt_remove(&self, key: String, action: Action) -> El {
        let c = self.data.colors;
        button(key, "Remove", c, action)
            .h(24.)
            .px(8.)
            .radius(c.soft(8.))
            .help("Does not send it again")
            .child(text("Remove").font(LABEL).color(c.muted))
    }

    fn queued_tools(&self, id: i64, queue: &Queue, (at, input): (usize, &Submission)) -> El {
        let c = self.data.colors;
        let tag = input.tag;
        let op = |input| Action::Queue(id, tag, input);
        let key = |name: &str| format!("queued-{tag}-{name}");
        let sending = queue.urgent && at == 0;
        let mut quiet = row().center_y().gap(2.).group_opacity(0.35, 1.);
        if queue.len() > 1 {
            quiet = quiet
                .child(
                    tool(key("up"), "Move up", Icon::Up, c, op(Input::Earlier)).disabled(at == 0),
                )
                .child(
                    tool(key("down"), "Move down", Icon::Down, c, op(Input::Later))
                        .disabled(at.saturating_add(1) == queue.len()),
                );
        }
        // What may be there already is sent as it was, or not at all.
        let doubtful = input.doubt.is_some();
        let edit = tool(key("edit"), "Edit", Icon::Edit, c, op(Input::Edit));
        if !doubtful {
            quiet = quiet.child(edit).child(tool(
                key("remove"),
                "Remove",
                Icon::X,
                c,
                op(Input::Remove),
            ));
        }
        let leave = doubtful.then(|| self.doubt_remove(key("remove"), op(Input::Remove)));
        let state = if sending {
            "Sending"
        } else if doubtful {
            ""
        } else if queue.running {
            "Queued"
        } else {
            "Not sent"
        };
        let (label, help) = if doubtful {
            ("Send again", "Sends it a second time if it did arrive")
        } else {
            ("Send now", "Stops the agent and sends this instead")
        };
        let send = button(key("now"), label, c, op(Input::Now))
            .h(24.)
            .px(8.)
            .gap(5.)
            .radius(c.soft(8.))
            .help(help)
            .child(Icon::Up.draw(12., c.accent))
            .child(text(label).font(LABEL).color(c.accent));
        row()
            .center_y()
            .h(26.)
            .w_full()
            .gap(6.)
            .child(el().grow(1.))
            .child(quiet)
            .child(text(state).font(CAPTION).color(c.muted))
            .children(leave)
            .children((!sending).then_some(send))
    }
}
