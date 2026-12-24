mod review;
use crate::{
    Action, Change, Event, Panel, Studio,
    controls::{BODY, CAPTION, Icon, LABEL, TITLE, button, named, primary, scroll},
};
use omarchycode::{Project, Source, Store, organize::Proposal};
use review::Review;
pub use review::Selection;
use rune::{El, TextEdit, Tx, el, row, text};
use std::path::PathBuf;

const SOURCES: [Source; 4] = [Source::T3, Source::Codex, Source::Claude, Source::OpenCode];

#[derive(Default)]
pub struct Library {
    available: Vec<Source>,
    selected: Vec<Source>,
    pub page_mode: bool,
    pub interactive: bool,
    busy: bool,
    info: String,
    preview: Review,
    project: Option<Project>,
}

#[derive(Clone, Copy)]
pub enum Input {
    Draft,
    Options,
    Review(i64, i64),
    Import,
    Toggle(Source),
    Preview(bool),
    Select(Selection),
    Apply,
    Undo,
    Project(i64),
    Save,
    Snapshot(Option<i64>),
    Devices,
}
pub enum Reply {
    Preview(Vec<Proposal>),
    Saved(String),
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_default(PathBuf::from)
}

fn act(input: Input) -> Action {
    Action::Library(input)
}

fn import(store: &Store, sources: &[Source]) -> Reply {
    let mut lines = Vec::new();
    for source in sources.iter().take(4) {
        let name = source.label();
        lines.push(match store.import_local(&home(), *source) {
            Ok(r) => format!("{name} · {} new messages, {} skipped", r.added, r.skipped),
            Err(err) => format!("{name} · {err}"),
        });
    }
    Reply::Saved(lines.join("\n"))
}

impl Studio {
    pub fn discover_imports(&mut self) {
        let home = home();
        let sources = SOURCES
            .into_iter()
            .filter(|s| s.detected(&home))
            .collect::<Vec<_>>();
        self.library_ui.selected.clone_from(&sources);
        self.library_ui.available = sources;
    }

    fn library_task(
        &mut self,
        op: impl FnOnce(&Store) -> omarchycode::Result<Reply> + Send + 'static,
    ) {
        let Some(worker) = &self.worker else { return };
        self.library_ui.info.clear();
        match worker.task(move |store| Event::Library(op(store).map_err(|e| e.to_string()))) {
            Ok(()) => self.library_ui.busy = true,
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    pub fn library_reply(&mut self, reply: Result<Reply, String>) {
        self.library_ui.busy = false;
        match reply {
            Ok(Reply::Preview(plan)) => {
                self.library_ui.info = if plan.is_empty() {
                    "No changes to review.".into()
                } else {
                    String::new()
                };
                self.library_ui.preview = Review::new(plan);
            }
            Ok(Reply::Saved(info)) => {
                self.library_ui.info.clone_from(&info);
                self.library_ui.preview = Review::default();
                if !matches!(self.panel, Some(Panel::Import | Panel::Organize)) {
                    self.note = Some(info);
                }
                self.refresh();
            }
            Err(e) => self.note = Some(e),
        }
    }

    pub fn library_input(&mut self, input: Input, tx: &mut Tx) {
        if self.library_ui.busy {
            return;
        }
        match input {
            Input::Draft => {
                self.notices.more = false;
                self.start_organizer();
            }
            Input::Options => {
                self.library_ui.preview = Review::default();
                self.library_ui.info.clear();
                self.show(Panel::Organize, tx);
            }
            Input::Review(thread, message) => self.review_organizer(thread, message, tx),
            Input::Toggle(source) => {
                let selected = &mut self.library_ui.selected;
                if selected.contains(&source) {
                    selected.retain(|v| *v != source);
                } else {
                    selected.push(source);
                }
            }
            Input::Import => {
                let sources = self.library_ui.selected.clone();
                self.library_task(move |s| Ok(import(s, &sources)));
            }
            Input::Preview(agent) => {
                self.library_ui.preview = Review::default();
                self.library_task(move |s| s.organize_preview(agent).map(Reply::Preview));
            }
            Input::Select(choice) => self.library_ui.preview.select(choice),
            Input::Apply => self.apply_organization(),
            Input::Undo => self.library_task(|s| {
                s.organize_undo()?;
                Ok(Reply::Saved("Restored previous titles and folders.".into()))
            }),
            Input::Project(id) => self.edit_project(id, tx),
            Input::Save => {
                if let Some(project) = self.library_ui.project.clone() {
                    self.write(Change::ProjectEdit(
                        project,
                        self.name.text.clone(),
                        self.field.text.clone(),
                    ));
                }
            }
            Input::Snapshot(other) => {
                if let Some(id) = self.active.target.thread {
                    self.write(Change::Snapshot(id, other));
                }
            }
            Input::Devices => {
                self.section = crate::settings::Page::Access;
                self.show(Panel::Settings, tx);
                self.connect_phone();
            }
        }
    }

    fn apply_organization(&mut self) {
        let plan = self.library_ui.preview.selected();
        if plan.is_empty() {
            return;
        }
        self.library_task(move |s| {
            s.organize_apply(&plan)?;
            Ok(Reply::Saved(match plan.len() {
                1 => "Organized one conversation.".into(),
                n => format!("Organized {n} conversations."),
            }))
        });
    }

    fn edit_project(&mut self, id: i64, tx: &mut Tx) {
        let Some(p) = self
            .data
            .overview
            .projects
            .iter()
            .find(|p| p.id == id)
            .cloned()
        else {
            return;
        };
        self.show(Panel::Manage, tx);
        if self.panel != Some(Panel::Manage) {
            return;
        }
        self.name = TextEdit::new(p.name.clone());
        self.field = TextEdit::new(p.roots.first().cloned().unwrap_or_default());
        self.library_ui.project = Some(p);
        tx.focus("field", false);
    }

    pub fn manage_project(&self) -> El {
        let c = self.data.colors;
        let fields = scroll("manage-project").gap(12.)
            .child(text("Primary checkout").font(TITLE).color(c.text))
            .child(row().child(self.field("Local folder",false)))
            .child(text("Choose an existing clone of the new repository. Future turns use this folder. Git remotes, files and linked pull requests stay unchanged.").font(BODY).color(c.muted).wrap());
        let alone = self.data.overview.projects.len() < 2;
        let remove = self.library_ui.project.as_ref().map(|p| {
            let ask = Action::Thread(crate::threads::Input::AskProject(p.id));
            button("remove-project", "Remove project", c, ask)
                .px(14.)
                .disabled(alone)
                .child(text("Remove project…").font(TITLE).color(c.error))
        });
        crate::panels::with_footer(
            fields,
            row()
                .gap(8.)
                .center_y()
                .children(remove)
                .child(el().grow(1.))
                .child(
                    primary("save-project", "Change folder", c, act(Input::Save))
                        .disabled(self.pending.write),
                ),
        )
    }

    fn operation_status(&self) -> El {
        let ui = &self.library_ui;
        let label = if ui.busy {
            "Working locally…"
        } else {
            &ui.info
        };
        text(label.to_owned())
            .font(LABEL)
            .color(self.data.colors.muted)
            .wrap()
    }

    pub fn imports(&self) -> El {
        let c = self.data.colors;
        let ui = &self.library_ui;
        let mut content=scroll("imports").gap(10.)
            .child(text("Choose what to bring over").font(TITLE).color(c.text))
            .child(text("Import local projects and conversations, including compatible T3 settings. Original files stay in place. Sign in separately.").font(BODY).color(c.muted).wrap());
        for source in SOURCES {
            let on = ui.selected.contains(&source);
            let available = ui.available.contains(&source);
            let state = if !available {
                "Not found"
            } else if on {
                "Selected"
            } else {
                "Skip"
            };
            content = content.child(
                button(
                    format!("import-{source:?}"),
                    source.label(),
                    c,
                    act(Input::Toggle(source)),
                )
                .disabled(!available || ui.busy)
                .h(48.)
                .fill(if on { c.tint } else { c.rail })
                .child(self.provider_mark(source.label(), 18.))
                .child(text(source.label()).grow(1.).color(c.text).font(TITLE))
                .child(
                    text(state)
                        .color(if on { c.signal } else { c.muted })
                        .font(LABEL),
                ),
            );
        }
        let actions = row()
            .gap(8.)
            .center_y()
            .flex_wrap()
            .child(row().grow(1.).child(named(
                "import-organize",
                "Organize conversations",
                Icon::Organize,
                c,
                act(Input::Draft),
            )))
            .child(named(
                "import-done",
                "Continue",
                Icon::Chevron,
                c,
                Action::Show(Panel::Welcome),
            ))
            .child(
                primary("import-now", "Import selected", c, act(Input::Import))
                    .disabled(ui.busy || ui.selected.is_empty()),
            );
        crate::panels::with_footer(content.child(self.operation_status()), actions)
    }

    pub fn organize_view(&self) -> El {
        let c = self.data.colors;
        let ui = &self.library_ui;
        if !ui.preview.is_empty() {
            return ui.preview.view(self, ui.busy);
        }
        scroll("organize-list").gap(10.)
            .child(text("Use local rules or the model on this device to preview titles and folders. Active conversations stay in place.").font(BODY).color(c.muted).wrap())
            .child(row().gap(8.).flex_wrap()
                .child(primary("auto-sort","Ask local agent",c,act(Input::Preview(true))).disabled(ui.busy))
                .child(named("sort-offline","Use rules",Icon::Folder,c,act(Input::Preview(false))).disabled(ui.busy))
                .child(named("undo-sort","Undo last sort",Icon::Refresh,c,act(Input::Undo)).disabled(ui.busy)))
            .child(self.operation_status())
    }

    pub fn combine_view(&self) -> El {
        let c = self.data.colors;
        let mut list=scroll("combine").gap(7.)
            .child(text("Create a new branch with both saved transcripts. Only threads in this working folder can be combined. The originals keep running.").color(c.muted).font(BODY).wrap());
        let Some(a) = self.active.target.thread.and_then(|id| self.thread(id)) else {
            return list;
        };
        for b in self
            .data
            .overview
            .threads
            .iter()
            .filter(|b| b.id != a.id && b.project == a.project && b.folder == a.folder)
            .take(256)
        {
            list = list.child(
                button(
                    format!("merge-{}", b.id),
                    b.title.clone(),
                    c,
                    act(Input::Snapshot(Some(b.id))),
                )
                .child(Icon::Branch.draw(16., c.muted))
                .child(text(b.title.clone()).color(c.text).font(LABEL).truncate()),
            );
        }
        list
    }
}

impl Studio {
    fn start_organizer(&mut self) {
        if self.form_open() {
            return;
        }
        if self.active.has_draft() && self.drafts.len() >= crate::layout::DRAFT_LIMIT {
            self.note = Some("Finish a draft before organizing threads.".into());
            return;
        }
        let provider = if self
            .data
            .overview
            .providers
            .iter()
            .any(|p| p.name == self.active.provider)
        {
            self.active.provider.clone()
        } else {
            self.data.default_provider()
        };
        if provider.is_empty() {
            self.note = Some("Enable a provider to organize threads.".into());
            return;
        }
        self.write(Change::Organizer(self.active.target, provider));
    }

    pub fn open_organizer(&mut self, thread: omarchycode::Thread, tx: &mut Tx) {
        let target = crate::Target {
            project: thread.project,
            thread: Some(thread.id),
            parent: None,
        };
        self.select(target, tx);
        if self.active.target != target {
            return;
        }
        self.active.provider = thread.provider;
        self.active.organizer = true;
        self.active.draft = TextEdit::new(omarchycode::organize::DRAFT);
        self.active.draft.set_caret(self.active.draft.text.len());
        self.focus_editor(tx);
        if let Err(e) = self.save_workspace() {
            self.note = Some(e.to_string());
        }
    }

    fn review_organizer(&mut self, thread: i64, message: i64, tx: &mut Tx) {
        self.show(Panel::Organize, tx);
        if self.panel == Some(Panel::Organize) {
            self.library_ui.preview = Review::default();
            self.library_task(move |s| s.organization_review(thread, message).map(Reply::Preview));
        }
    }

    pub fn organizer_scope(&self, pane: &crate::Pane) -> El {
        let c = self.data.colors;
        row()
            .w_full()
            .center_y()
            .gap(7.)
            .child(self.provider_mark(&pane.provider, 16.))
            .child(
                text(format!(
                    "On send, {} receives titles, folders and short opening excerpts from idle chats across projects.",
                    pane.provider
                ))
                .font(CAPTION)
                .color(c.muted)
                .wrap()
                .shrink()
                .min_w(0.)
                .grow(1.),
            )
    }

    pub fn organizer_options(&self) -> El {
        let c = self.data.colors;
        row().center_y().gap(3.).child(
            button(
                "organize-options",
                "Local tools and undo",
                c,
                act(Input::Options),
            )
            .help("Local tools and undo")
            .child(Icon::Sliders.draw(16., c.muted))
            .child(text("Options").font(LABEL).color(c.muted)),
        )
    }

    pub fn with_review_button(&self, line: El, pane: &crate::Pane, m: &omarchycode::Message) -> El {
        if let Some(thread) = pane.target.thread.filter(|_| m.organization) {
            line.child(row().child(named(
                format!("review-sort-{}", m.id),
                "Review changes",
                Icon::Organize,
                self.data.colors,
                act(Input::Review(thread, m.id)),
            )))
        } else {
            line
        }
    }
}
