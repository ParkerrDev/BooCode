use crate::{
    Action, Pane, PaneAction, Panel, Studio,
    controls::{
        BODY, CAPTION, CODE, Icon, LABEL, TITLE, brand, button, named, small, tool, tool_frame,
    },
};
use omarchycode::thread_link::ThreadLink;
use rune::{Cx, El, Key, ScrollSpec, TextStyle, col, el, row, text, text_input};

use crate::find::{Marks, Row};
use crate::frame::{Frame, HEIGHT as TOOLBAR_HEIGHT};
const NOTICE_HEIGHT: f32 = 36.;

impl Studio {
    pub fn view(&self, cx: &mut Cx<Self>) -> El {
        let c = self.data.colors;
        let (width, height) = cx.window_size();
        let frame = Frame::read(cx);
        let layout = self.workspace(width, height - frame.top, frame);
        frame.finish(self.with_selection(layout, cx), c)
    }

    fn workspace(&self, width: f32, height: f32, frame: Frame) -> El {
        let c = self.data.colors;
        let mut root = row()
            .key("workspace")
            .w_full()
            .h_full()
            .pt(frame.top)
            .fill(c.background);
        if self.store.is_none() {
            return frame.band(root).center().padding(32.).child(
                text(self.note.clone().unwrap_or_default())
                    .color(c.error)
                    .font(BODY)
                    .wrap(),
            );
        }
        let settings = matches!(self.panel, Some(Panel::Settings | Panel::Welcome));
        let rail = !settings && self.sidebar && width >= 900.;
        if rail {
            root = root.child(
                self.animate_panel(
                    self.sidebar(frame, self.splits.rail())
                        .key("project-sidebar"),
                ),
            );
        }
        let page = self.panel.filter(|p| !self.popup(*p));
        let (main, content_frame) = self.window_header(width, rail, page, frame);
        let available = width - if rail { self.splits.rail() } else { 0. };
        let inspect =
            self.display.inspector && page.is_none() && available >= 655. + self.splits.inspector();
        let content = if let Some(panel) = page {
            self.panel_view(panel, available, content_frame)
        } else {
            self.grid(
                available - if inspect { self.splits.inspector() } else { 0. },
                height
                    - TOOLBAR_HEIGHT
                    - if self.window_notice().is_some() {
                        NOTICE_HEIGHT
                    } else {
                        0.
                    },
            )
        };
        let layout = root.child(main.child(content));
        let layout = if inspect {
            layout.child(self.animate_panel(self.inspector_view(frame).key("inspector-panel")))
        } else {
            layout
        };
        self.with_popup(layout, width, height)
            .children(self.source_popup())
            .children(self.thread_menu().filter(|_| rail))
    }

    fn window_notice(&self) -> Option<&str> {
        let overlay = self.panel.is_some_and(|p| {
            self.popup(p) && p != Panel::Picker && !(p == Panel::Actions && self.experiments.open)
        });
        if overlay { None } else { self.note.as_deref() }
    }

    fn window_header(
        &self,
        width: f32,
        rail: bool,
        page: Option<Panel>,
        frame: Frame,
    ) -> (El, Frame) {
        let mut main = col().key("main").grow(1.).shrink().min_w(0.).h_full();
        let mut content_frame = frame;
        if page.is_none() {
            main = main.child(self.toolbar(width, frame));
        } else if page == Some(Panel::Welcome) {
            main = main.child(self.welcome_header(frame));
        } else if frame.custom && !rail && (page != Some(Panel::Settings) || self.note.is_some()) {
            main = main.child(frame.page_bar(self.data.colors));
            content_frame.leading = 0.;
            content_frame.trailing = 0.;
        }
        if let Some(note) = self.window_notice() {
            let extra = if rail && page.is_some() {
                frame.trailing
            } else {
                0.
            };
            main = main.child(self.notice(note).pr(14. + extra));
            content_frame.trailing = 0.;
        }
        (main, content_frame)
    }

    pub(crate) fn notice(&self, note: &str) -> El {
        let c = self.data.colors;
        row()
            .key("notice")
            .h(NOTICE_HEIGHT)
            .center_y()
            .gap(8.)
            .px(14.)
            .py(2.)
            .fill(c.tint)
            .child(
                text(note.to_owned())
                    .font(LABEL)
                    .color(c.text)
                    .truncate()
                    .grow(1.)
                    .shrink()
                    .min_w(0.),
            )
            .child(small("clear", "Dismiss", Icon::X, c, Action::Clear))
    }

    fn toolbar(&self, width: f32, frame: Frame) -> El {
        let c = self.data.colors;
        let narrow = width < 900.;
        let rail = self.sidebar && !narrow;
        let inset = if rail { 0. } else { frame.leading };
        let mut header = frame
            .band(row())
            .key("toolbar")
            .h(TOOLBAR_HEIGHT)
            .center_y()
            .pl(14. + inset)
            .pr(14. + frame.trailing)
            .gap(4.);
        if !rail {
            let toggle = if narrow {
                Action::Show(Panel::Navigation)
            } else {
                Action::ToggleSidebar
            };
            header = header.child(small("sidebar", "Projects", Icon::Sidebar, c, toggle));
        }
        header = header.child(self.folder_button());
        if self.others.is_empty()
            && let Some(id) = self.active.target.thread
        {
            let title = self
                .thread(id)
                .map_or("Conversation", |t| self.display_title(t));
            header = header
                .child(text("/").font(LABEL).color(c.muted))
                .child(
                    text(title)
                        .font(TITLE)
                        .color(c.text)
                        .min_w(0.)
                        .shrink()
                        .truncate(),
                )
                .child(small(
                    format!("tree-{}", self.active.number),
                    "Branches and history",
                    Icon::Branch,
                    c,
                    Action::Show(Panel::Tree),
                ));
        }
        header = header.child(el().grow(1.));
        self.toolbar_actions(header, width, rail)
    }

    fn toolbar_actions(&self, mut header: El, width: f32, rail: bool) -> El {
        let c = self.data.colors;
        if !rail {
            header = header
                .child(small("new-bar", "New thread", Icon::New, c, Action::New))
                .child(small(
                    "settings-bar",
                    "Settings",
                    Icon::Settings,
                    c,
                    Action::Show(Panel::Settings),
                ));
        }
        header = self.thread_controls(header, width);
        header = header
            .child(small(
                "changes",
                "Changes and worktrees",
                Icon::Git,
                c,
                Action::Show(Panel::Changes),
            ))
            .child(if width >= 1120. {
                named(
                    "github",
                    "Pull requests",
                    Icon::Pull,
                    c,
                    Action::Show(Panel::Github),
                )
            } else {
                small(
                    "github",
                    "Pull requests and issues",
                    Icon::Pull,
                    c,
                    Action::Show(Panel::Github),
                )
            })
            .child(small(
                "reload",
                "Reload workspace",
                Icon::Refresh,
                c,
                Action::Refresh,
            ))
            .child(self.split_control());
        self.details_toggle(header, width - if rail { self.splits.rail() } else { 0. })
    }

    fn thread_controls(&self, mut header: El, width: f32) -> El {
        let c = self.data.colors;
        if self.active.target.thread.is_some() && !self.blank_draft(&self.active) && width >= 650. {
            header = header.child(small(
                "find-in-thread",
                "Find in thread",
                Icon::Search,
                c,
                Action::Find(crate::find::Input::Open),
            ));
        }
        if self.active.target.thread.is_some() && self.space() {
            header = header.child(small(
                "delegate",
                "Delegate to another agent",
                Icon::People,
                c,
                Action::Show(Panel::Delegate),
            ));
        }
        header
    }

    fn details_toggle(&self, mut header: El, available: f32) -> El {
        let c = self.data.colors;
        if available >= 655. + self.splits.inspector() {
            header = header.child(
                small(
                    "inspector",
                    "Workspace details",
                    Icon::Panel,
                    c,
                    Action::Inspector,
                )
                .fill(if self.display.inspector {
                    c.tint
                } else {
                    c.text.alpha(0.)
                }),
            );
        }
        header
    }

    fn split_control(&self) -> El {
        let c = self.data.colors;
        if self.space() {
            let key = if cfg!(target_os = "macos") {
                "Split pane (Cmd T)"
            } else {
                "Split pane (Ctrl T)"
            };
            named("split", "Split", Icon::Split, c, Action::Split)
                .help(key)
                .fill(c.surface)
                .border(1., c.line)
        } else {
            row()
                .key("split-full")
                .h(34.)
                .px(9.)
                .gap(8.)
                .center_y()
                .radius(7.)
                .border(1., c.line)
                .role("button")
                .label("Split")
                .disabled(true)
                .help("Close a pane to split again")
                .child(Icon::Split.draw(17., c.muted))
                .child(text("Split").font(LABEL).color(c.muted))
        }
    }

    fn folder_button(&self) -> El {
        let c = self.data.colors;
        let name = self.project().map_or("Project", |p| p.name.as_str());
        let name = self.folder().map_or_else(
            || name.to_owned(),
            |p| {
                let folder = std::path::Path::new(p)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(p);
                format!("{name} / {folder}")
            },
        );
        button("folder", "Project folders", c, Action::Show(Panel::Folder))
            .help(self.folder().unwrap_or("Project folders"))
            .shrink()
            .min_w(0.)
            .child(crate::identity::monogram(&name, 20., c))
            .child(
                text(name)
                    .font(TITLE)
                    .color(c.text)
                    .truncate()
                    .shrink()
                    .min_w(0.),
            )
    }

    pub fn blank_draft(&self, pane: &Pane) -> bool {
        let Some(id) = pane.target.thread else {
            return true;
        };
        self.thread(id)
            .is_some_and(|t| t.status == "idle" && t.parent.is_none() && t.title == "New thread")
            && self
                .data
                .histories
                .get(&id)
                .is_some_and(|h| h.messages.is_empty() && h.before.is_none())
            && !self.jobs.contains_key(&id)
            && !self.reports.contains_key(&id)
    }

    pub fn pane_view(&self, pane: &Pane, multiple: bool) -> El {
        let c = self.data.colors;
        let number = pane.number;
        let active = number == self.active.number;
        let mut body = col()
            .key(format!("pane-{number}"))
            .w(0.)
            .min_w(0.)
            .shrink()
            .h_full()
            .on_background_press(move |s: &mut Self, tx: &mut rune::Tx| s.focus_pane(number, tx))
            .on_any_press(move |s: &mut Self, _, p, _| {
                if p.x >= 0. && p.y >= 0. && p.x < p.w && p.y < p.h {
                    s.activate(number);
                }
            });
        if multiple {
            body = body.radius(15.).border(
                1.,
                if active {
                    c.signal.alpha(0.44)
                } else {
                    c.line.alpha(0.72)
                },
            );
        }
        if multiple || !self.others.is_empty() {
            body = body.child(self.pane_header(pane));
        }
        let blank = self.blank_draft(pane);
        let timeline = if let Some(id) = pane.target.thread.filter(|_| !blank) {
            self.history(pane, id)
        } else {
            self.welcome(pane, multiple).key("welcome")
        };
        if !multiple && blank {
            return body.child(
                col()
                    .key("draft")
                    .grow(1.)
                    .min_h(0.)
                    .center()
                    .gap(6.)
                    .child(timeline)
                    .child(self.composer(pane, false))
                    .child(if pane.organizing() {
                        text("Choose a model and send when ready. You can review every change before applying.")
                            .font(LABEL).color(c.muted).wrap()
                    } else { self.starters() }),
            );
        }
        if active && self.find.open_in(pane.target.thread) {
            body = body.child(self.thread_find_bar());
        }
        body.child(timeline).child(self.composer(pane, multiple))
    }

    fn pane_header(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let mut header = self.title_bar(pane);
        if pane.target.thread.is_some() {
            header = header.child(small(
                format!("tree-{n}"),
                "Branches and history",
                Icon::Branch,
                c,
                Action::InPane(n, PaneAction::Show(Panel::Tree)),
            ));
        }
        if !self.others.is_empty() {
            let (label, icon) = if self.expanded {
                ("Restore panes", Icon::Restore)
            } else {
                ("Maximize", Icon::Expand)
            };
            header = header
                .child(small(
                    format!("pane-{n}/maximize"),
                    label,
                    icon,
                    c,
                    Action::InPane(n, PaneAction::Zoom),
                ))
                .child(small(
                    format!("pane-{n}/close"),
                    "Close pane",
                    Icon::X,
                    c,
                    Action::Close(n),
                ));
        }
        header
    }

    fn title_bar(&self, pane: &Pane) -> El {
        let n = pane.number;
        let c = self.data.colors;
        let thread = pane.target.thread.and_then(|id| self.thread(id));
        let fallback = if pane.target.parent.is_some() {
            "New subagent"
        } else {
            "New thread"
        };
        let title = thread.map_or(fallback, |t| self.display_title(t));
        row()
            .key(format!("pane-{n}/head"))
            .px(8.)
            .h(44.)
            .center_y()
            .gap(3.)
            .child(
                button(format!("pane-{n}/title"), title, c, Action::Focus(n))
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .gap(6.)
                    .child(self.provider_mark(&pane.provider, 16.))
                    .child(
                        text(title)
                            .font(TITLE)
                            .color(c.text)
                            .shrink()
                            .min_w(0.)
                            .truncate(),
                    ),
            )
            .child(self.status(pane))
            .child(el().w(4.))
    }

    fn status(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let thread = pane.target.thread.and_then(|id| self.thread(id));
        let running = pane
            .target
            .thread
            .is_some_and(|id| self.jobs.contains_key(&id));
        let status = if running {
            "running"
        } else {
            thread.map_or("new", |t| t.status.as_str())
        };
        let (state, color) = match status {
            "running" => ("Working", c.signal),
            "failed" => ("Failed", c.error),
            "stopped" => ("Stopped", c.muted),
            "new" => ("Draft", c.muted),
            _ => ("Idle", c.muted),
        };
        text(state).font(CAPTION).color(color)
    }

    fn welcome(&self, pane: &Pane, multiple: bool) -> El {
        let c = self.data.colors;
        if multiple {
            return col()
                .grow(1.)
                .min_h(0.)
                .center()
                .child(self.provider_mark(&pane.provider, 30.));
        }
        if pane.organizing() {
            return col()
                .center()
                .gap(14.)
                .child(Icon::Organize.draw(40., c.signal))
                .child(
                    text("Organize threads")
                        .font(TextStyle::new(27., 560.))
                        .color(c.text),
                );
        }
        let title = if pane.target.parent.is_some() {
            "What should this agent do?"
        } else {
            "What are we building?"
        };
        col()
            .center()
            .gap(15.)
            .child(brand(46., None))
            .child(text(title).font(TextStyle::new(27., 560.)).color(c.text))
    }

    fn starters(&self) -> El {
        let c = self.data.colors;
        let mut row = row().center().gap(7.).flex_wrap();
        for (label, symbol, fill) in [
            (
                "Explore project",
                Icon::Folder,
                "Walk me through the main entry points and how the pieces fit together.",
            ),
            (
                "Review changes",
                Icon::Git,
                "Review the working tree for regressions, with file and line references.",
            ),
            (
                "Run tests",
                Icon::Flask,
                "Run the relevant tests and explain any failures.",
            ),
        ] {
            row = row.child(
                button(
                    format!("start-{label}"),
                    label,
                    c,
                    Action::Fill(fill.into()),
                )
                .child(symbol.draw(15., c.muted))
                .child(text(label).font(LABEL).color(c.muted)),
            );
        }
        row
    }

    pub fn choose_path(&self, tx: &mut rune::Tx) {
        let (n, target) = (self.active.number, self.active.target);
        tx.open_file(
            rune::FileDialogOptions::default(),
            move |s: &mut Self, result, tx| match result {
                Ok(Some(path)) => {
                    if s.active.number != n || s.active.target != target || s.panel.is_some() {
                        s.note = Some("Conversation changed. Choose the file again.".into());
                        return;
                    }
                    let path = s
                        .working_folder()
                        .and_then(|root| path.strip_prefix(root).ok())
                        .unwrap_or(&path);
                    let Some(path) = path.to_str().filter(|v| !v.chars().any(char::is_control))
                    else {
                        s.note = Some("This file path cannot be inserted as text.".into());
                        return;
                    };
                    s.active.draft.insert(&format!(" {path:?} "));
                    s.draft_changed(tx);
                    s.focus_editor(tx);
                }
                Ok(None) => (),
                Err(error) => s.note = Some(error.to_string()),
            },
        );
    }

    fn page_bar(&self, id: i64, older: Option<i64>, reading: &crate::reading::Reading) -> El {
        let c = self.data.colors;
        let link = |key: &str, label: &str, before| {
            button(
                format!("{key}-{id}"),
                label,
                c,
                Action::ReadPage(id, before),
            )
            .child(text(label.to_owned()).font(CAPTION).color(c.muted))
        };
        let mut bar = row().w_full().px(10.).h(34.).center_y().gap(4.);
        if older.is_some() {
            bar = bar.child(link("more", "Older", older));
        }
        if reading.before.is_some() {
            bar = bar.child(el().grow(1.));
            if let Some(cursor) = reading.newer.back() {
                bar = bar.child(link("newer", "Newer", Some(*cursor)));
            }
            bar = bar.child(link("latest", "Latest", None));
        }
        bar
    }

    fn history(&self, pane: &Pane, id: i64) -> El {
        let c = self.data.colors;
        let Some(batch) = self.data.histories.get(&id) else {
            return el().grow(1.);
        };
        let reading = self.reading.get(&id).cloned().unwrap_or_default();
        if reading.before != batch.before {
            return el()
                .grow(1.)
                .center()
                .child(text("Loading messages…").font(LABEL).color(c.muted));
        }
        let messages = &batch.messages;
        let mut stream = col()
            .h(0.)
            .grow(1.)
            .min_h(0.)
            .shrink()
            .gap(18.)
            .px(18.)
            .py(12.)
            .center_y();
        let job = self.jobs.get(&id);
        let busy = job.is_some() || self.thread(id).is_some_and(|t| t.status == "running");
        for message in messages.iter().take(128) {
            let bubble = self.bubble(pane, message, busy);
            stream = stream.child(Self::observe_message(id, message.id, bubble));
            if let Some(transfer) = batch.transfers.get(&message.id)
                && self.shows_handoff(transfer)
            {
                stream = stream.child(self.handoff_row(message.id, transfer));
            }
        }
        if !busy && batch.before.is_none() {
            stream = self.collect_button(id, messages.last(), stream);
        }
        if let Some(job) = job.filter(|_| batch.before.is_none()) {
            stream = self.live_messages(pane, job, messages.last(), stream);
        }
        if let Some(report) = self.reports.get(&id).filter(|_| batch.before.is_none()) {
            stream = stream.child(self.knowledge_report(id, report));
        }
        let stream = self.with_minimap(id, batch, reading.observe(id, stream));
        if batch.before.is_some() || batch.older.is_some() {
            col()
                .h(0.)
                .grow(1.)
                .w_full()
                .min_h(0.)
                .child(self.page_bar(id, batch.older, &reading))
                .child(stream)
        } else {
            stream
        }
    }

    fn live_messages(
        &self,
        pane: &Pane,
        job: &crate::Job,
        last: Option<&omarchycode::Message>,
        mut stream: El,
    ) -> El {
        let Some(id) = pane.target.thread else {
            return stream;
        };
        if let Some(saved) = last.and_then(|m| m.work.as_ref())
            && job.live.turn.as_ref() == Some(&saved.turn)
        {
            return stream;
        }
        let live = |row| {
            if self.find.open_in(Some(id)) {
                self.find.marks(row, 0)
            } else {
                Marks::default()
            }
        };
        if last.is_none_or(|m| m.role != "user" || m.body != job.input.prompt) {
            stream = stream.child(
                self.user_bubble(&job.input.prompt, live(Row::Prompt))
                    .key(format!("live-prompt-{id}")),
            );
        }
        if job.hold.is_some() {
            return stream;
        }
        let mut block = col()
            .w_full()
            .max_w(self.column_width())
            .gap(8.)
            .key(format!("running-{id}"))
            .child(self.working(id, job, pane));
        if !job.live.reply.is_empty() {
            let marks = self.live_marks(id, job);
            let body = self.prose(&job.live.reply, false, marks);
            block = block.child(Self::selectable_stream(body, pane, id, job));
        }
        stream = stream.child(block);
        if let Some(request) = &job.permission
            && !job.stopping()
        {
            stream = stream.child(self.decisions(id, request));
        }
        stream
    }

    fn collect_button(&self, id: i64, last: Option<&omarchycode::Message>, stream: El) -> El {
        if let Some(parent) = self.thread(id).and_then(|t| t.parent)
            && let Some(reply) = last.filter(|m| m.role == "assistant")
        {
            return stream.child(named(
                format!("collect-{id}"),
                "Add reply to parent draft",
                Icon::Back,
                self.data.colors,
                Action::Collect(parent, id, reply.id, reply.version),
            ));
        }
        stream
    }

    fn knowledge_report(&self, id: i64, report: &str) -> El {
        let c = self.data.colors;
        let (title, body) = report.split_once('\n').unwrap_or(("pbrain", report));
        let mut block = col()
            .key(format!("pbrain-{id}"))
            .max_w(self.column_width())
            .w_full()
            .gap(4.)
            .child(text(title.to_owned()).font(LABEL).color(c.signal));
        for (position, line) in body.lines().take(128).enumerate() {
            let answer = matches!(title, "pbrain · run" | "pbrain · pick")
                && position == 1
                && line.parse::<u64>().is_ok();
            let (font, color) = if answer {
                (TextStyle::new(24., 610.), c.text)
            } else if line.starts_with("Reused ") || line.starts_with("Review with /brain") {
                (CAPTION, c.muted)
            } else {
                (BODY, c.text)
            };
            block = block.child(
                text(line.to_owned())
                    .font(font)
                    .color(color)
                    .wrap_anywhere(),
            );
        }
        block
    }

    fn decisions(&self, id: i64, request: &omarchycode::Permission) -> El {
        let c = self.data.colors;
        let mut actions = row().gap(8.).flex_wrap();
        for (label, allow) in [("Deny", false), ("Allow once", true)] {
            let action = Action::Decide(id, request.ticket.clone(), allow);
            actions = actions.child(
                button(format!("decision-{id}-{allow}"), label, c, action).child(
                    text(label)
                        .font(LABEL)
                        .color(if allow { c.signal } else { c.text }),
                ),
            );
        }
        col()
            .max_w(self.column_width())
            .w_full()
            .gap(6.)
            .child(
                text(request.what.clone())
                    .font(CODE)
                    .color(c.text)
                    .wrap_anywhere(),
            )
            .child(actions)
    }

    fn bubble(&self, pane: &Pane, message: &omarchycode::Message, busy: bool) -> El {
        let c = self.data.colors;
        let id = message.id;
        let user = message.role == "user";
        let error = message.role == "error";
        let mut head = row().center_y().gap(4.).h(26.).w_full();
        if !user {
            let provider = pane
                .target
                .thread
                .and_then(|id| self.data.histories.get(&id))
                .and_then(|h| h.transfers.range(message.id..).next())
                .map_or(&pane.provider, |(_, t)| &t.sender);
            head = head.gap(6.).child(self.provider_mark(provider, 16.)).child(
                text(provider.clone())
                    .font(TITLE)
                    .truncate()
                    .shrink()
                    .min_w(0.)
                    .color(if error { c.error } else { c.text }),
            );
        }
        let mut actions = Some(self.turn_actions(pane, message, busy));
        if user && let Some(tools) = actions.take() {
            head = head.child(el().grow(1.)).child(tools);
            let note = pane
                .target
                .thread
                .and_then(|id| self.data.histories.get(&id))
                .and_then(|h| self.model_switch_note(h, message));
            if let Some(note) = note {
                head = head.gap(8.).child(note);
            }
        }
        let line = col()
            .key(format!("message-{id}"))
            .hover_group()
            .max_w(self.column_width())
            .w_full()
            .gap(6.);
        let line = if message.attachments.is_empty() {
            line
        } else {
            line.child(self.sent_files(pane.number, message))
        };
        if user {
            self.quoted_bubble(line, pane, message).child(head)
        } else {
            let body = self.prose(
                &message.body,
                error,
                self.response_marks(pane.target.thread, message),
            );
            let line = self
                .saved_work(line.child(head), pane.target.thread, message)
                .child(Self::selectable_reply(body, pane, message))
                .child(actions.unwrap_or_else(el));
            self.with_review_button(line, pane, message)
        }
    }

    fn turn_actions(&self, pane: &Pane, message: &omarchycode::Message, busy: bool) -> El {
        let mut actions = self.message_actions(pane, message, busy);
        if !busy
            && let Some(thread) = pane.target.thread
            && let Some(work) = &message.work
            && self.is_latest(pane, message.id)
        {
            actions = self.review_reply(actions, pane, message);
            actions = actions.child(
                tool(
                    format!("rewind-{thread}"),
                    "Rewind before the last prompt",
                    Icon::UndoEdit,
                    self.data.colors,
                    Action::Rewind(thread, work.turn.clone()),
                )
                .help("Continue before this turn. The original and file changes remain."),
            );
        }
        actions
    }

    /// T3 Code's row: ghost buttons 2 apart, revealed on hover, kept for the latest reply.
    fn message_actions(&self, pane: &Pane, message: &omarchycode::Message, busy: bool) -> El {
        let user = message.role == "user";
        let shown =
            message.edited || message.can_redo || (!user && self.is_latest(pane, message.id));
        let mut head = row()
            .center_y()
            .gap(2.)
            .group_opacity(if shown { 1. } else { 0. }, 1.);
        head = self.edit_history(head, message, busy);
        if user {
            head = self.edit_button(head, pane, message, busy);
            head = head.child(self.copy_button(message.id));
            self.fork_button(head, pane.number, message)
        } else {
            head = head.child(self.copy_button(message.id));
            head = self.fork_button(head, pane.number, message);
            head = self.response_tools(head, pane.number, message);
            head = self.context_caption(head, pane, message);
            self.edit_button(head, pane, message, busy)
        }
    }

    fn is_latest(&self, pane: &Pane, id: i64) -> bool {
        pane.target
            .thread
            .and_then(|thread| self.data.histories.get(&thread))
            .is_some_and(|page| {
                page.before.is_none() && page.messages.last().is_some_and(|m| m.id == id)
            })
    }

    fn edit_history(&self, mut head: El, message: &omarchycode::Message, busy: bool) -> El {
        let id = message.id;
        let c = self.data.colors;
        if message.edited {
            head = head.child(
                text("Edited")
                    .key(format!("edited-{id}"))
                    .font(CAPTION)
                    .color(c.muted),
            );
            if !busy {
                head = head.child(tool(
                    format!("undo-{id}"),
                    "Undo edit",
                    Icon::Back,
                    c,
                    Action::Undo(id, message.version),
                ));
            }
        }
        if !busy && message.can_redo {
            head = head.child(tool(
                format!("redo-{id}"),
                "Redo edit",
                Icon::Refresh,
                c,
                Action::Redo(id, message.version),
            ));
        }
        head
    }

    fn edit_button(&self, head: El, pane: &Pane, message: &omarchycode::Message, busy: bool) -> El {
        if busy {
            return head;
        }
        let id = message.id;
        head.child(tool(
            format!("edit-{id}"),
            "Edit from here",
            Icon::Edit,
            self.data.colors,
            Action::InPane(
                pane.number,
                PaneAction::Show(Panel::Edit(id, message.version)),
            ),
        ))
    }

    /// Copy turns into an accent check until the copy expires, as in T3 Code.
    fn copy_button(&self, id: i64) -> El {
        let c = self.data.colors;
        let key = format!("copy-{id}");
        if self.pending.copied.is_some_and(|(copy, _)| copy == id) {
            tool_frame(key, "Copied", c, Action::Copy(id)).child(Icon::Check.draw(12., c.accent))
        } else {
            tool(key, "Copy message", Icon::Copy, c, Action::Copy(id))
        }
    }

    fn fork_button(&self, head: El, number: u8, message: &omarchycode::Message) -> El {
        if message.role == "error" {
            return head;
        }
        let id = message.id;
        let title = if message.role == "user" {
            "Fork from this prompt"
        } else {
            "Fork from this response"
        };
        head.child(tool(
            format!("fork-{id}"),
            title,
            Icon::Branch,
            self.data.colors,
            Action::InPane(number, PaneAction::Fork(id, message.version)),
        ))
    }

    fn response_tools(&self, head: El, number: u8, message: &omarchycode::Message) -> El {
        if message.role != "assistant" || message.body.trim().is_empty() {
            return head;
        }
        let id = message.id;
        let head = head.child(tool(
            format!("reply-{id}"),
            "Quote this response",
            Icon::Reply,
            self.data.colors,
            Action::InPane(number, PaneAction::Reply(id, message.version)),
        ));
        if self.speech.enabled() {
            head.child(self.speech_button(number, message))
        } else {
            head
        }
    }

    pub fn user_bubble(&self, source: &str, marks: Marks<'_>) -> El {
        let c = self.data.colors;
        row()
            .w_full()
            .max_w(self.column_width())
            .justify_end()
            .child(el().w(28.))
            .child(
                col()
                    .shrink()
                    .min_w(0.)
                    .max_w(640.)
                    .px(16.)
                    .py(11.)
                    .radius(16.)
                    .fill(c.surface)
                    .child(
                        marks.plain(
                            text(source.to_owned())
                                .font(self.message_style())
                                .color(c.text)
                                .wrap_anywhere()
                                .selectable(true),
                            c.background.luminance() < 0.35,
                        ),
                    ),
            )
    }

    fn prose(&self, source: &str, error: bool, marks: Marks<'_>) -> El {
        use rune_kit_core::{Markdown, MarkdownStyle};
        let c = self.data.colors;
        let body = col().w_full().max_w(self.column_width());
        if !crate::find::formatted(source, self.display.chat.plain || error) {
            return body.child(
                marks.plain(
                    text(source.to_owned())
                        .font(self.message_style())
                        .color(if error { c.error } else { c.text })
                        .wrap_anywhere()
                        .selectable(true),
                    c.background.luminance() < 0.35,
                ),
            );
        }
        let style = MarkdownStyle::neutral(c.background.luminance() < 0.35)
            .text(c.text)
            .muted(c.muted)
            .link(c.signal)
            .body_font(self.message_style())
            .code_block_font(CODE)
            .code_block(c.surface, c.line)
            .inline_code_bg(c.surface)
            .inline_code_text(c.signal)
            .rule(c.line)
            .code_block_radius(10.);
        let document = Markdown::new(source)
            .selectable(true)
            .highlights(marks.markdown())
            .on_link_tx(|s: &mut Studio, url, tx| {
                if ThreadLink::parse(url).is_some() {
                    s.open_link(url, tx);
                    return;
                }
                tx.copy(url.to_owned());
                s.note = Some("Link copied".into());
            });
        body.child(document.render(&style))
    }

    fn prompt_editor(&self, pane: &Pane, multiple: bool) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let hint = if self.can_queue(pane) {
            "Queue a follow-up…"
        } else if self.blank_draft(pane) {
            "Ask anything or describe a change…"
        } else {
            "Follow up…"
        };
        let prompt = text_input(&pane.draft, self.message_style())
            .key(pane.prompt())
            .label("Prompt")
            .placeholder(hint, c.muted)
            .color(c.text)
            .wrap_anywhere()
            .w_full()
            .on_edit_opt(move |s: &mut Self| s.pane_mut(n).map(|p| &mut p.draft))
            .on_input_change(Self::draft_changed)
            .on_input_key(move |s: &mut Self, ev, tx| {
                if matches!(&ev.key, Key::Text(ch) if ch=="!")
                    && s.active.number == n
                    && s.active.draft.text.is_empty()
                {
                    s.show(Panel::Actions, tx);
                    return true;
                }
                if ev.key != Key::Enter {
                    return false;
                }
                if ev.mods.shift || (s.display.chat.command_send && !ev.mods.cmd) {
                    if let Some(pane) = s.pane_mut(n) {
                        pane.draft.insert("\n");
                        s.draft_changed(tx);
                    }
                } else {
                    s.act(Action::InPane(n, PaneAction::Send), tx);
                }
                true
            });
        let prompt = crate::references::thread_chips(prompt, n, c);
        col()
            .min_h(if multiple { 30. } else { 42. })
            .max_h(if multiple { 84. } else { 160. })
            .key(format!("pane-{n}/input"))
            .scroll(ScrollSpec::default())
            .px(6.)
            .child(prompt)
    }

    pub fn effective_selection<'a>(&'a self, pane: &'a Pane) -> (Option<&'a str>, Option<&'a str>) {
        let current = pane.target.thread.and_then(|id| self.thread(id));
        let defaults = self.selector.defaults.get(&pane.provider);
        let model = current
            .and_then(|t| t.model.as_deref())
            .or_else(|| defaults.map(|v| v.0.as_str()).filter(|v| !v.is_empty()));
        let level = current
            .and_then(|t| t.effort.as_deref())
            .or_else(|| defaults.map(|v| v.1.as_str()).filter(|v| !v.is_empty()))
            .or_else(|| {
                let id = model?;
                self.selector
                    .available
                    .get(&pane.provider)?
                    .iter()
                    .find(|c| c.id == id && c.levels.contains(&c.default))
                    .map(|c| c.default.as_str())
            });
        (model, level)
    }

    /// The model a pane will use and its effort, named as the composer shows them.
    pub fn model_label(&self, pane: &Pane) -> (String, Option<String>) {
        let (model, level) = self.effective_selection(pane);
        let Some(id) = model else {
            return (
                format!("{} default", pane.provider),
                level.map(crate::picker::effort_label),
            );
        };
        let (base, level) = self.selection_parts(&pane.provider, id, level);
        (
            self.short_model(&pane.provider, base),
            level.map(crate::picker::effort_label),
        )
    }

    fn model_trigger(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let preview = self.preview_stop(pane);
        let provider = preview.map_or(pane.provider.as_str(), |p| &p.provider);
        let (name, effort) = preview.map_or_else(
            || self.model_label(pane),
            |p| {
                let (base, level) = self.selection_parts(provider, &p.model, p.effort.as_deref());
                (
                    self.short_model(provider, base),
                    level.map(crate::picker::effort_label),
                )
            },
        );
        let model = preview
            .map(|p| p.model.as_str())
            .or_else(|| self.effective_selection(pane).0)
            .map_or_else(
                || "Provider default".to_owned(),
                |id| self.model_name(provider, id),
            );
        let mut trigger = button(
            format!("pane-{n}/providers"),
            "Choose a model or provider",
            c,
            Action::InPane(n, PaneAction::Show(Panel::Presets)),
        )
        .help(format!("{provider} · {model}"))
        .hover_group()
        .gap(6.)
        .shrink()
        .min_w(0.)
        .child(self.provider_mark(provider, 16.))
        .child(
            text(name)
                .font(LABEL)
                .color(c.text)
                .truncate()
                .min_w(0.)
                .shrink(),
        );
        if let Some(effort) = effort {
            trigger = trigger.child(text(effort).font(LABEL).color(c.muted).group_color(c.text));
        }
        if provider == pane.provider && self.fast_on(pane) {
            trigger = trigger.child(Icon::Bolt.draw(14., c.accent));
        }
        trigger.child(Icon::Down.draw(14., c.muted))
    }

    fn prompt_tools(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let trigger = self.model_trigger(pane);
        let tools = if pane.organizing() {
            self.organizer_options()
        } else {
            self.insert_tools(n).child(self.save_for_later(pane))
        };
        tools
            .key(format!("pane-{n}/tools"))
            .child(el().grow(1.))
            .child(small(
                format!("pane-{n}/model"),
                "Compare and select models",
                Icon::Models,
                c,
                Action::InPane(n, PaneAction::Show(Panel::Models)),
            ))
            .child(trigger)
            .child(self.send_button(pane))
    }

    fn send_button(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        if let Some(id) = pane.target.thread
            && let Some(job) = self.jobs.get(&id)
        {
            let worker = job.handle.thread().id();
            if job.hold.is_some() {
                return row().key(format!("undo-{worker:?}")).child(
                    small(
                        format!("pane-{n}/stop"),
                        "Undo send",
                        Icon::UndoEdit,
                        c,
                        Action::UndoSend(id, worker),
                    )
                    .fill(c.tint),
                );
            }
            let stop = row().key(format!("stop-{worker:?}")).child(
                small(
                    format!("pane-{n}/stop"),
                    "Stop",
                    Icon::Stop,
                    c,
                    Action::InPane(n, PaneAction::Stop(worker)),
                )
                .fill(c.tint),
            );
            if self.can_queue(pane) && pane.composing() {
                row().center_y().gap(4.).child(stop).child(
                    button(
                        format!("pane-{n}/queue"),
                        "Queue follow-up",
                        c,
                        Action::InPane(n, PaneAction::Send),
                    )
                    .help("Send after this turn")
                    .fill(c.accent)
                    .h(32.)
                    .child(text("Queue").font(LABEL).color(c.ink())),
                )
            } else {
                stop
            }
        } else {
            self.idle_send_button(pane)
        }
    }
    fn idle_send_button(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let enabled =
            !pane.draft.text.trim().is_empty() || !pane.files.is_empty() || !pane.quotes.is_empty();
        button(
            format!("pane-{n}/send"),
            "Send",
            c,
            Action::InPane(n, PaneAction::Send),
        )
        .w(32.)
        .h(32.)
        .center()
        .px(0.)
        .radius(16.)
        .fill(if enabled { c.accent } else { c.line })
        .disabled(!enabled)
        .help("Send")
        .child(Icon::Send.draw(19., if enabled { c.ink() } else { c.muted }))
    }
    fn composer(&self, pane: &Pane, multiple: bool) -> El {
        let c = self.data.colors;
        let card = col()
            .max_w(self.column_width())
            .w_full()
            .gap(if multiple { 6. } else { 16. })
            .padding(if multiple { 9. } else { 12. })
            .radius(if multiple { 13. } else { 18. })
            .fill(c.surface.mix(c.background, 0.3))
            .border(
                1.,
                if !multiple && pane.draft.focused {
                    c.signal.alpha(0.36)
                } else {
                    c.line
                },
            );
        let card = if pane.number == self.active.number {
            self.with_player(card, multiple)
        } else {
            card
        };
        let card = if pane.files.is_empty() {
            card
        } else {
            card.child(
                self.draft_files(pane)
                    .key(format!("pane-{}/attachments", pane.number)),
            )
        };
        let card = if pane.quotes.is_empty() {
            card
        } else {
            card.child(self.draft_quotes(pane))
        };
        let card = if pane.organizing() {
            card.child(
                self.organizer_scope(pane)
                    .key(format!("pane-{}/organizer", pane.number)),
            )
        } else {
            card
        };
        let card = self.action_hint(pane, self.queue_strip(pane, card));
        let card = self
            .send_strip(pane, card)
            .on_key_preview(Self::composer_escape)
            .child(self.prompt_editor(pane, multiple))
            .child(self.prompt_tools(pane));
        col()
            .center_y()
            .w_full()
            .px(if multiple { 10. } else { 18. })
            .py(if multiple { 10. } else { 16. })
            .child(card)
    }
}

impl Studio {
    pub fn popup(&self, panel: Panel) -> bool {
        !matches!(panel, Panel::Welcome | Panel::Settings | Panel::Navigation)
            && (!matches!(panel, Panel::Actions | Panel::Catalog | Panel::Models)
                || !self.library_ui.page_mode)
    }

    fn with_popup(&self, layout: El, width: f32, height: f32) -> El {
        if self.panel == Some(Panel::Settings)
            && let Some(dialog) = self.reset_dialog(width, height)
        {
            return layout
                .children(self.reset_scrim(width, height))
                .child(dialog);
        }
        if self.panel == Some(Panel::Actions) && self.experiments.open {
            return layout.child(self.animate_panel(self.experiment_panel(width, height)));
        }
        let Some(panel) = self.panel.filter(|p| self.popup(*p)) else {
            return layout;
        };
        if panel == Panel::Picker {
            return layout.child(self.animate_panel(self.picker(width, height)));
        }
        if panel == Panel::Presets {
            let shown = layout.child(self.animate_panel(self.preset_panel(width)));
            return match self.preset_menu() {
                Some(menu) => shown.child(menu),
                None => shown,
            };
        }
        let c = self.data.colors;
        let (anchor, mw, mh) = panel_size(panel);
        let w = (width - 24.).min(mw);
        let h = (height - if anchor.is_empty() { 60. } else { 106. }).min(mh);
        let mut overlay = col()
            .key("quick-panel")
            .w(w)
            .h(h)
            .fill(c.rail.mix(c.text, 0.009))
            .radius(14.)
            .border(1., c.text.alpha(0.14));
        overlay = if anchor.is_empty() {
            overlay.pin(Some((width - w) / 2.), Some((height - h) / 2.), None, None)
        } else {
            overlay.anchored_fit(
                format!("pane-{}/{anchor}", self.active.number),
                rune::Side::Top,
                rune::Align::End,
                8.,
            )
        };
        overlay = overlay.modal_tx(true, |s: &mut Self, tx| s.dismiss(tx));
        if let Some(note) = &self.note {
            overlay = overlay.child(self.notice(note));
        }
        layout.child(self.animate_panel(overlay.child(self.panel_view(panel, w, Frame::default()))))
    }
}

fn panel_size(panel: Panel) -> (&'static str, f32, f32) {
    match panel {
        Panel::Catalog => ("prompts", 490., 396.),
        Panel::Actions => ("actions", 650., 436.),
        Panel::Models => ("model", 712., 502.),
        Panel::Quit | Panel::Discard => ("", 400., 208.),
        Panel::Project => ("", 496., 452.),
        Panel::Folder => ("", 490., 330.),
        Panel::Find => ("", 514., 404.),
        Panel::Manage => ("", 540., 438.),
        Panel::Providers | Panel::Delegate => ("", 490., 396.),
        Panel::Help => ("", 530., 460.),
        Panel::Combine | Panel::Organize => ("", 590., 444.),
        Panel::Edit(..) | Panel::Queued(_) => ("", 590., 480.),
        Panel::AddProfile | Panel::Import => ("", 620., 540.),
        _ => ("", 728., 560.),
    }
}

impl Studio {
    fn insert_tools(&self, n: u8) -> El {
        let c = self.data.colors;
        row()
            .center_y()
            .gap(3.)
            .child(small(
                format!("pane-{n}/attach"),
                "Attach files",
                Icon::Clip,
                c,
                Action::InPane(n, PaneAction::File(crate::files::Input::Select)),
            ))
            .child(small(
                format!("pane-{n}/path"),
                "Insert file path",
                Icon::Folder,
                c,
                Action::InPane(n, PaneAction::InsertPath),
            ))
            .child(small(
                format!("pane-{n}/prompts"),
                "Prompt catalog",
                Icon::Catalog,
                c,
                Action::InPane(n, PaneAction::Show(Panel::Catalog)),
            ))
            .child(small(
                format!("pane-{n}/actions"),
                "Actions  !",
                Icon::Actions,
                c,
                Action::InPane(n, PaneAction::Show(Panel::Actions)),
            ))
            .children(self.dictation_button(n))
    }
}
