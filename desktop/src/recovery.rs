use crate::{
    Action, Event, Panel, Studio, Target,
    controls::{BODY, CAPTION, CODE, Icon, LABEL, TITLE, button, named, primary, scroll, small},
    theme::Colors,
};
use omarchycode::{
    Store,
    recovery::{Entry, FileReview, Page, Side},
};
use rune::{El, Tx, col, row, text};
use std::sync::Arc;

#[derive(Default)]
pub struct History {
    origin: Option<Panel>,
    cursor: Option<i64>,
    pub page: Option<Page>,
    pub review: Option<FileReview>,
    pending: Option<Arc<()>>,
    pub error: Option<String>,
    notice: Option<&'static str>,
}

#[derive(Clone, Copy)]
pub enum Input {
    Open,
    Page(Option<i64>),
    Toggle(bool),
    Inspect(i64),
    Apply(i64, Side),
}

enum Content {
    Page(Page, Option<i64>),
    File(FileReview, Option<&'static str>),
}

pub struct Reply {
    token: Arc<()>,
    target: Target,
    result: Result<Content, String>,
}

fn load(store: &Store, target: Target, input: Input) -> omarchycode::Result<Content> {
    match input {
        Input::Inspect(id) => return Ok(Content::File(store.review_file(id)?, None)),
        Input::Apply(id, side) => {
            store.restore_file(id, side)?;
            let label = match side {
                Side::Before => "File change undone",
                Side::After => "File change redone",
            };
            return Ok(Content::File(store.review_file(id)?, Some(label)));
        }
        Input::Toggle(enabled) => store.enable_recovery(target.project, enabled)?,
        Input::Open | Input::Page(_) => (),
    }
    let cursor = if let Input::Page(value) = input {
        value
    } else {
        None
    };
    let page = match target.thread {
        Some(thread) => store.recovery(thread, cursor)?,
        None => store.project_recovery(target.project, cursor)?,
    };
    Ok(Content::Page(page, cursor))
}

impl Studio {
    pub fn history_link(&self) -> El {
        named(
            "file-history",
            "File history",
            Icon::History,
            self.data.colors,
            Action::Files(Input::Open),
        )
    }

    pub fn file_input(&mut self, input: Input) {
        let mut target = self.active.target;
        if matches!(input, Input::Open) && matches!(self.panel, Some(Panel::Changes | Panel::Tree))
        {
            self.files_history = History {
                origin: self.panel,
                ..History::default()
            };
            self.panel = Some(Panel::Recovery);
        }
        let history = &mut self.files_history;
        if self.panel != Some(Panel::Recovery) || history.pending.is_some() {
            return;
        }
        if history.origin == Some(Panel::Changes) {
            target.thread = None;
        }
        if let Input::Apply(id, side) = input
            && !history.review.as_ref().is_some_and(|r| {
                r.entry.id == id && r.action().is_some_and(|(next, _)| next == side)
            })
        {
            return;
        }
        let Some(worker) = &self.worker else {
            history.error = Some("File history needs a local workspace.".into());
            return;
        };
        let token = Arc::new(());
        history.pending = Some(token.clone());
        history.notice = None;
        history.error = None;
        let work = worker.task(move |store| {
            let result = load(store, target, input).map_err(|e| e.to_string());
            Event::Files(Box::new(Reply {
                token,
                target,
                result,
            }))
        });
        if let Err(e) = work {
            history.pending = None;
            history.error = Some(e.to_string());
        }
    }

    pub fn file_reply(&mut self, reply: Reply) {
        let history = &mut self.files_history;
        if self.panel != Some(Panel::Recovery)
            || !history
                .pending
                .as_ref()
                .is_some_and(|p| Arc::ptr_eq(&reply.token, p))
        {
            return;
        }
        history.pending = None;
        if self.active.target.project != reply.target.project
            || reply
                .target
                .thread
                .is_some_and(|id| Some(id) != self.active.target.thread)
        {
            self.panel = None;
            return;
        }
        match reply.result {
            Err(error) => history.error = Some(error),
            Ok(Content::Page(page, cursor)) => {
                history.page = Some(page);
                history.cursor = cursor;
                history.review = None;
            }
            Ok(Content::File(file, notice)) => {
                history.review = Some(file);
                history.notice = notice;
            }
        }
    }

    pub fn back_files(&mut self, tx: &mut Tx) {
        if self.files_history.review.is_some() {
            self.file_input(Input::Page(self.files_history.cursor));
        } else {
            self.panel = self.files_history.origin;
            self.files_history = History::default();
            if self.panel == Some(Panel::Changes) {
                self.inspect();
                tx.focus("field", false);
            }
        }
    }

    pub fn recovery_view(&self) -> El {
        let c = self.data.colors;
        let history = &self.files_history;
        let mut main = col().grow(1.).min_h(0.).gap(14.);
        if let Some(error) = &history.error {
            main = main.child(
                text(error.clone())
                    .font(BODY)
                    .color(c.error)
                    .wrap_anywhere(),
            );
        }
        if let Some(review) = &history.review {
            return main.child(history.detail(review, c));
        }
        let Some(page) = &history.page else {
            if history.pending.is_some() {
                return main.child(text("Reading file history…").font(LABEL).color(c.muted));
            }
            return main.child(named(
                "retry-history",
                "Try again",
                Icon::Refresh,
                c,
                Action::Files(Input::Page(None)),
            ));
        };
        let name = self.project().map_or("Project", |p| p.name.as_str());
        let header = history.header(name, page, c);
        let disclosure = "Save file versions on this device during agent turns. This can include private files and edits made by other people.";
        let summary = col()
            .gap(9.)
            .padding(16.)
            .radius(c.soft(12.))
            .fill(c.rail)
            .child(header)
            .child(text(disclosure).font(BODY).color(c.muted).wrap());
        let mut list = scroll(format!("files-{}", history.cursor.unwrap_or_default()))
            .gap(10.)
            .child(summary);
        if page.roots.len() != page.folders.len() {
            for path in page.folders.iter().take(32) {
                list = list.child(
                    text(path.clone())
                        .font(CAPTION)
                        .color(c.muted)
                        .wrap_anywhere(),
                );
            }
        }
        main.child(history.entries(list, page, c))
    }
}

impl History {
    fn header(&self, name: &str, page: &Page, c: Colors) -> El {
        let count = page.roots.len();
        let status = if count == 0 {
            "Off".into()
        } else if count == 1 && page.folders.len() == 1 {
            "On · 1 folder".into()
        } else {
            format!("On · {count} of {} folders", page.folders.len())
        };
        let label = if count == 0 { "Turn on" } else { "Turn off" };
        let toggle = Action::Files(Input::Toggle(count == 0));
        let mut header = row()
            .center_y()
            .gap(10.)
            .child(Icon::History.draw(19., c.muted))
            .child(
                col()
                    .min_w(0.)
                    .grow(1.)
                    .gap(4.)
                    .child(text(name.to_owned()).font(TITLE).color(c.text).truncate())
                    .child(text(status).font(CAPTION).color(c.muted)),
            );
        if self.pending.is_none() {
            header = header
                .child(small(
                    "history-refresh",
                    "Refresh",
                    Icon::Refresh,
                    c,
                    Action::Files(Input::Page(None)),
                ))
                .child(if count == 0 {
                    primary("capture", label, c, toggle)
                } else {
                    named("capture", label, Icon::Stop, c, toggle)
                });
        }
        header
    }

    fn entries(&self, mut list: El, page: &Page, c: Colors) -> El {
        for (id, warning) in page.warnings.iter().take(5) {
            list = list.child(
                text(format!("Turn {id} · {warning}"))
                    .font(LABEL)
                    .color(c.error)
                    .wrap(),
            );
        }
        let title = if self.origin == Some(Panel::Changes) {
            "All conversations"
        } else {
            "This conversation"
        };
        list = list.child(text(title).font(TITLE).color(c.text));
        if page.entries.is_empty() {
            list = list.child(
                text("No file changes recorded yet.")
                    .font(BODY)
                    .color(c.muted),
            );
        }
        let mut turn = None;
        for entry in page.entries.iter().take(50) {
            if turn != Some(entry.prompt) {
                let label = format!(
                    "Thread {}  /  Turn {}    ·    {}",
                    entry.thread,
                    entry.prompt,
                    crate::actions::when(Some(entry.created))
                );
                list = list.child(text(label).font(CAPTION).color(c.muted).wrap());
                turn = Some(entry.prompt);
            }
            list = list.child(file_row(entry, c));
        }
        if let Some(next) = page.next {
            list = list.child(named(
                "older-files",
                "Older files",
                Icon::Down,
                c,
                Action::Files(Input::Page(Some(next))),
            ));
        }
        if self.cursor.is_some() {
            list = list.child(named(
                "latest-files",
                "Latest files",
                Icon::Back,
                c,
                Action::Files(Input::Page(None)),
            ));
        }
        list
    }

    fn actions(&self, review: &FileReview, c: Colors) -> El {
        let item = &review.entry;
        let mut actions = row()
            .center_y()
            .flex_wrap()
            .gap(8.)
            .child(named(
                "back-files",
                "All files",
                Icon::Back,
                c,
                Action::Dismiss,
            ))
            .child(small(
                "recheck-file",
                "Check file again",
                Icon::Refresh,
                c,
                Action::Files(Input::Inspect(item.id)),
            ));
        if self.pending.is_some() {
            actions = actions.child(text("Working…").font(LABEL).color(c.muted));
        } else if self.error.is_none()
            && let Some((side, label)) = review.action()
        {
            actions = actions.child(primary(
                "restore-file",
                label,
                c,
                Action::Files(Input::Apply(item.id, side)),
            ));
        }
        actions
    }
    fn detail(&self, review: &FileReview, c: Colors) -> El {
        let actions = self.actions(review, c);
        let item = &review.entry;
        let mut list = scroll(format!("file-detail-{}", item.id))
            .gap(10.)
            .child(
                text(item.path.clone())
                    .font(TITLE)
                    .color(c.text)
                    .wrap_anywhere()
                    .selectable(true),
            )
            .child(
                text(item.root.clone())
                    .font(LABEL)
                    .color(c.muted)
                    .wrap_anywhere(),
            )
            .child(
                text(format!(
                    "{}  ·  Turn {}  ·  {}",
                    item.change,
                    item.prompt,
                    crate::actions::when(Some(item.created))
                ))
                .font(CAPTION)
                .color(c.muted)
                .wrap(),
            );
        if let Some(blocked) = &review.blocked {
            list = list.child(text(blocked.clone()).font(BODY).color(c.error).wrap());
        } else if let Some(side) = review.current {
            let status = self.notice.unwrap_or(match side {
                Side::Before => "Current file matches the earlier version",
                Side::After => "Current file matches the later version",
            });
            list = list.child(text(status).font(LABEL).color(c.signal).wrap());
        }
        let mut lines = col().fill(c.rail).radius(c.soft(10.)).padding(12.).gap(3.);
        for (side, body) in review.rows.iter().take(100) {
            let ink = match side {
                None => c.muted,
                Some(Side::Before) => c.error,
                Some(Side::After) => c.signal,
            };
            lines = lines.child(
                text(body.clone())
                    .font(CODE)
                    .color(ink)
                    .wrap_anywhere()
                    .selectable(true),
            );
        }
        let scope =
            "Restoring replaces this whole file. Messages and staged changes stay as they are.";
        col().grow(1.).min_h(0.).gap(14.).child(actions).child(
            list.child(lines)
                .child(text(scope).font(BODY).color(c.muted).wrap()),
        )
    }
}

fn file_row(entry: &Entry, c: Colors) -> El {
    let path = entry.path.clone();
    button(
        format!("file-version-{}", entry.id),
        path.clone(),
        c,
        Action::Files(Input::Inspect(entry.id)),
    )
    .h(52.)
    .child(Icon::SaveFile.draw(17., c.muted))
    .child(
        col()
            .min_w(0.)
            .grow(1.)
            .gap(4.)
            .child(text(path).font(LABEL).color(c.text).truncate())
            .child(
                text(entry.root.clone())
                    .font(CAPTION)
                    .color(c.muted)
                    .truncate(),
            ),
    )
    .child(text(entry.change.clone()).font(CAPTION).color(c.muted))
    .child(Icon::Chevron.draw(15., c.muted))
}
