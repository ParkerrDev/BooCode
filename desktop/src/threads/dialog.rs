//! The question before a thread or project is deleted.
use super::Input;
use crate::{
    Action, Studio,
    controls::{BODY, TITLE, button},
};
use omarchycode::threads::{ProjectRemoval, Removal};
use rune::{El, TextStyle, col, el, row, text};

fn counted(n: u32, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// A delete that waits for a yes: what it says, and what the yes does.
pub(super) struct Asked {
    pub(super) title: String,
    pub(super) lines: Vec<String>,
    pub(super) verb: &'static str,
    pub(super) confirm: Input,
}

impl Asked {
    pub(super) fn thread(id: i64, title: &str, removal: &Removal, queued: u32) -> Self {
        Self {
            title: format!("Delete thread \"{title}\"?"),
            lines: consequences(removal, queued),
            verb: "Delete",
            confirm: Input::Delete(id),
        }
    }

    pub(super) fn project(id: i64, name: &str, removal: ProjectRemoval) -> Self {
        let mut lines = Vec::new();
        if removal.threads > 0 {
            lines.push(format!(
                "This permanently clears {} in this project.",
                counted(removal.threads, "conversation", "conversations")
            ));
        }
        if removal.running > 0 {
            lines.push("Stop the agents working in it first.".into());
        }
        lines.push("The folder and its files stay as they are.".into());
        Self {
            title: format!("Remove project \"{name}\"?"),
            lines,
            verb: "Remove",
            confirm: Input::RemoveProject(id),
        }
    }

    pub(super) fn empty(count: usize) -> Self {
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        Self {
            title: format!(
                "Remove {}?",
                counted(count, "empty project", "empty projects")
            ),
            lines: vec![
                "Every project without a thread leaves the list. The open one stays.".into(),
                "The folders and their files stay as they are.".into(),
            ],
            verb: "Remove",
            confirm: Input::RemoveEmpty,
        }
    }
}

/// What deleting takes with it, in the words of T3 Code where it has them.
fn consequences(removal: &Removal, queued: u32) -> Vec<String> {
    let mut lines = vec![
        "This permanently clears conversation history for this thread.".to_owned(),
        "Your project files and worktrees stay as they are.".to_owned(),
    ];
    if removal.running {
        lines.push("The agent working in it is stopped first.".into());
    }
    if queued > 0 {
        lines.push(format!(
            "{} will not be sent.",
            counted(queued, "queued message", "queued messages")
        ));
    }
    if removal.side > 0 {
        lines.push(format!(
            "{} from it stay, on their own.",
            counted(removal.side, "side thread", "side threads")
        ));
    }
    if removal.changes > 0 {
        lines.push(format!(
            "{} can no longer be undone from here.",
            counted(removal.changes, "file change", "file changes")
        ));
    }
    lines
}

impl Studio {
    /// The open menu, when its row is on screen, and the question before a delete.
    pub fn thread_popups(&self, page: El, rows: bool, (width, height): (f32, f32)) -> El {
        let menu = self
            .thread_menu()
            .or_else(|| self.blank_menu())
            .or_else(|| self.project_menu());
        page.children(menu.filter(|_| rows || self.top.menu.is_some()))
            .children(self.delete_scrim(width, height))
            .children(self.delete_dialog(width, height))
    }

    fn delete_scrim(&self, width: f32, height: f32) -> Option<El> {
        self.threads.asked.as_ref()?;
        Some(
            self.animate_panel(
                el().key("thread-delete-scrim")
                    .w(width)
                    .h(height)
                    .pin(Some(0.), Some(0.), None, None)
                    .fill(self.data.colors.background.alpha(0.6)),
            ),
        )
    }

    fn delete_dialog(&self, width: f32, height: f32) -> Option<El> {
        let asked = self.threads.asked.as_ref()?;
        let c = self.data.colors;
        let act = Action::Thread;
        let title = asked.title.clone();
        let w = (width - 32.).min(448.);
        let mut body = col().gap(6.);
        for line in &asked.lines {
            body = body.child(text(line.clone()).font(BODY).color(c.muted).wrap());
        }
        let cancel = button("thread-delete-cancel", "Cancel", c, act(Input::Cancel))
            .px(14.)
            .border(1., c.line)
            .child(text("Cancel").font(TITLE).color(c.text));
        let delete = button("thread-delete-confirm", asked.verb, c, act(asked.confirm))
            .px(14.)
            .fill(c.error)
            .hover(c.error.mix(c.text, 0.12))
            .press(c.error.mix(c.background, 0.2))
            .child(text(asked.verb).font(TITLE).color(rune::Color::WHITE));
        Some(
            self.pop_centred(
                c.popover(col().key("thread-delete"))
                    .role("alertdialog")
                    .label(title.clone())
                    .w(w)
                    .padding(24.)
                    .gap(12.)
                    .pin(
                        Some((width - w) / 2.),
                        Some((height * 0.5 - 130.).max(16.)),
                        None,
                        None,
                    )
                    .modal_tx(true, |s: &mut Self, tx| {
                        s.thread_input(Input::Cancel, tx);
                    })
                    .child(
                        text(title)
                            .font(TextStyle::new(18., 610.))
                            .color(c.text)
                            .wrap(),
                    )
                    .child(body)
                    .child(el().h(4.))
                    .child(
                        row()
                            .gap(8.)
                            .child(el().grow(1.))
                            .child(cancel)
                            .child(delete),
                    ),
            ),
        )
    }
}
