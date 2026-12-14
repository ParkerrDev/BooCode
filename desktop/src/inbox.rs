use crate::{
    Action as App, Event, Panel, Store, Studio,
    controls::{BODY, LABEL, TITLE, button, primary, scroll},
};
use omarchycode::incidents::{Destination, Incident, Preview};
use rune::{El, TextEdit, Tx, row, text};

#[derive(Default)]
pub struct Inbox {
    pub launch: Option<i64>,
    items: Vec<Incident>,
    selected: Option<Incident>,
    destination: Option<Destination>,
    preview: Option<Preview>,
    receipt: Option<String>,
}

#[derive(Clone, Copy)]
pub enum Action {
    Review(crate::upstream::Action),
    Select(i64),
    Repair,
    Close,
    Back,
    Compose(Destination),
    Search,
    Approve,
}

pub enum Response {
    Reviews(Vec<omarchycode::upstream::Review>),
    List(Vec<Incident>, Option<Incident>, Option<String>),
    Preview(Preview),
    /// The prompt to put in the composer, unsent.
    Draft(String),
}

impl Studio {
    pub fn inbox_task(
        &mut self,
        work: impl FnOnce(&Store) -> omarchycode::Result<Response> + Send + 'static,
    ) {
        let Some(worker) = &self.worker else { return };
        self.note = None;
        match worker
            .task(move |store| Event::Inbox(Box::new(work(store).map_err(|e| e.to_string()))))
        {
            Ok(()) => self.pending.write = true,
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    pub fn open_inbox(&mut self) {
        let id = self.inbox.launch.take().filter(|i| *i > 0);
        self.inbox = Inbox::default();
        self.inbox_task(move |s| {
            Ok(Response::List(
                s.incidents(false)?,
                id.map(|i| s.incident(i)).transpose()?,
                None,
            ))
        });
    }

    pub fn inbox_result(&mut self, response: Result<Response, String>, tx: &mut Tx) {
        self.pending.write = false;
        match response {
            Ok(Response::List(items, selected, receipt)) => {
                self.inbox = Inbox {
                    items,
                    selected,
                    receipt,
                    ..Inbox::default()
                }
            }
            Ok(Response::Reviews(items)) => self.upstream.set(items),
            Ok(Response::Preview(p)) => self.inbox.preview = Some(p),
            Ok(Response::Draft(prompt)) => {
                self.panel = None;
                self.launch_draft(prompt);
                self.focus_editor(tx);
            }
            Err(e) => self.note = Some(e),
        }
    }

    pub fn inbox_action(&mut self, action: Action, tx: &mut Tx) {
        if let Action::Review(act) = action {
            self.review_action(act, tx);
            return;
        }
        if self.panel != Some(Panel::Inbox) {
            return;
        }
        self.note = None;
        if let Action::Select(id) = action {
            self.inbox.selected = self.inbox.items.iter().find(|i| i.id == id).cloned();
            self.inbox.receipt = None;
            return;
        }
        let Some(item) = self.inbox.selected.clone() else {
            return;
        };
        match action {
            Action::Repair => self.repair(&item, tx),
            Action::Close => self.inbox_task(move |s| {
                s.dismiss_incident(item.id, item.occurrences)?;
                Ok(Response::List(s.incidents(false)?, None, None))
            }),
            Action::Compose(destination) => {
                self.inbox.destination = Some(destination);
                self.name = TextEdit::new(item.title());
                self.editing.clear();
                tx.focus("edit", false);
            }
            Action::Search => {
                let Some(target) = self.inbox.destination else {
                    return;
                };
                let title = self.name.text.clone();
                let evidence = self.editing.text.clone();
                self.inbox_task(move |_| {
                    item.preview(target, &title, &evidence)
                        .map(Response::Preview)
                });
            }
            Action::Approve => {
                let Some(preview) = self.inbox.preview.take() else {
                    return;
                };
                self.inbox_task(move |s| {
                    let url = preview.approve(s)?;
                    Ok(Response::List(s.incidents(false)?, None, Some(url)))
                });
            }
            Action::Back if self.inbox.preview.is_some() => self.inbox.preview = None,
            Action::Back if self.inbox.destination.is_some() => self.inbox.destination = None,
            Action::Back => self.open_inbox(),
            Action::Select(_) | Action::Review(_) => (),
        }
    }

    /// A crash gets Omarchy's diagnose prompt and its logs, as `OpenCode` or
    /// Claude Code would. Reading the core dump runs off the UI thread.
    fn repair(&mut self, item: &Incident, tx: &mut Tx) {
        if let Some(pid) = item.pid {
            let signal = item
                .symptom
                .strip_prefix("Process terminated by signal ")
                .map(str::to_owned);
            self.inbox_task(move |_| {
                let crash =
                    omarchycode::incidents::Crash::gather(pid, None, None, signal.as_deref());
                Ok(Response::Draft(crash.prompt()))
            });
        } else {
            self.panel = None;
            self.launch_draft(item.draft());
            self.focus_editor(tx);
        }
    }

    pub fn inbox_title(&self) -> &'static str {
        if self.inbox.preview.is_some() {
            "Review public issue"
        } else if self.inbox.destination.is_some() {
            "Prepare issue"
        } else {
            "Crash reports"
        }
    }

    fn report_button(&self, key: &str, label: &str, action: Action) -> El {
        let c = self.data.colors;
        button(key, label, c, App::Inbox(action)).child(text(label).font(LABEL).color(c.text))
    }

    pub fn inbox_view(&self) -> El {
        let c = self.data.colors;
        if self.pending.write {
            return text("Working…").font(BODY).color(c.muted);
        }
        if let Some(p) = &self.inbox.preview {
            let draft = scroll("report-preview")
                .gap(16.)
                .child(self.report_button("report-back", "Back to edit", Action::Back))
                .child(
                    text(p.display())
                        .font(BODY)
                        .wrap_anywhere()
                        .selectable(true)
                        .color(c.text),
                );
            let approve = row()
                .gap(12.)
                .center_y()
                .child(
                    text("Publish only if you verified the cause and found no duplicate.")
                        .font(LABEL)
                        .color(c.muted)
                        .wrap()
                        .grow(1.)
                        .min_w(0.)
                        .shrink(),
                )
                .child(primary(
                    "issue-approve",
                    "Approve and publish",
                    c,
                    App::Inbox(Action::Approve),
                ));
            return crate::panels::with_footer(draft, approve);
        }
        if let Some(item) = &self.inbox.selected {
            return self.report_detail(item);
        }
        self.report_list()
    }
    fn report_list(&self) -> El {
        let c = self.data.colors;
        let mut list = scroll("reports").gap(8.);
        if let Some(url) = &self.inbox.receipt {
            list = list.child(
                text(format!("Published · {url}"))
                    .font(BODY)
                    .color(c.signal)
                    .selectable(true)
                    .wrap_anywhere(),
            );
        }
        if self.inbox.items.is_empty() {
            return list.child(
                text("No open reports on this device.")
                    .font(BODY)
                    .color(c.muted),
            );
        }
        for item in &self.inbox.items {
            list = list.child(
                self.report_button(
                    &format!("report-{}", item.id),
                    &item.title(),
                    Action::Select(item.id),
                )
                .child(
                    text(format!("{} · ×{}", item.source, item.occurrences))
                        .font(LABEL)
                        .color(c.muted),
                ),
            );
        }
        list
    }

    fn report_detail(&self, item: &Incident) -> El {
        let c = self.data.colors;
        if let Some(dest) = self.inbox.destination {
            return scroll("report-compose").gap(14.)
                .child(self.report_button("report-back","Back to report",Action::Back))
                .child(text(dest.repo()).font(TITLE).color(c.text))
                .child(self.field("Issue title",true).grow(0.))
                .child(self.editor(Panel::Inbox))
                .child(text(format!("Search sends the component name “{}” to GitHub. Remove private details before publishing.",item.component)).font(LABEL).color(c.muted).wrap())
                .child(primary("issue-search","Search and preview",c,App::Inbox(Action::Search)));
        }
        let context = item.pid.map_or_else(
            || {
                item.thread
                    .map_or_else(|| item.source.clone(), |id| format!("Thread {id}"))
            },
            |pid| format!("PID {pid}"),
        );
        let project = self.project().map_or("project", |p| p.name.as_str());
        let view = scroll("report-detail")
            .gap(14.)
            .child(self.report_button("report-back", "All reports", Action::Back))
            .child(text(item.title()).font(TITLE).color(c.text).wrap_anywhere())
            .child(
                text(format!(
                    "{context} · {} · Last seen {}",
                    item.frequency(),
                    item.seen()
                ))
                .font(LABEL)
                .color(c.muted)
                .wrap(),
            )
            .child(
                text(format!(
                    "Review an unsent task in {project} before contacting an agent."
                ))
                .font(BODY)
                .color(c.text)
                .wrap(),
            )
            .child(primary(
                "report-repair",
                "Diagnose with AI",
                c,
                App::Inbox(Action::Repair),
            ));
        self.report_options(view, item)
    }

    fn report_options(&self, mut view: El, item: &Incident) -> El {
        let c = self.data.colors;
        if item.status == "open" {
            view = view
                .child(
                    text("Verified the cause? Prepare a public issue for the responsible project.")
                        .font(LABEL)
                        .color(c.muted)
                        .wrap(),
                )
                .child(
                    row()
                        .gap(6.)
                        .flex_wrap()
                        .child(self.report_button(
                            "report-omarchy",
                            "Omarchy",
                            Action::Compose(Destination::Omarchy),
                        ))
                        .child(self.report_button(
                            "report-code",
                            "P3 Code",
                            Action::Compose(Destination::Code),
                        )),
                );
        } else {
            view = view.child(
                text(format!(
                    "Delivery status is {}. Check GitHub before taking further action.",
                    item.status
                ))
                .font(BODY)
                .color(c.muted)
                .wrap(),
            );
        }
        if matches!(item.status.as_str(), "open" | "unconfirmed") {
            view = view.child(self.report_button("report-close", "Dismiss locally", Action::Close));
        }
        view
    }
}
