use crate::{
    Action, Pane, PaneAction, Panel, Studio, Target, Thread,
    controls::{BODY, CAPTION, CODE, Icon, LABEL, TITLE, brand, button, named, small},
    theme::Colors,
};
use rune::{Cx, El, Key, ScrollSpec, TextStyle, col, el, row, text, text_input};

const SIDEBAR_WIDTH: f32 = 238.;
const TOOLBAR_HEIGHT: f32 = 54.;
const NOTICE_HEIGHT: f32 = 36.;

impl Studio {
    pub fn view(&self, cx: &mut Cx<Self>) -> El {
        let c = self.data.colors;
        let (width, height) = cx.window_size();
        let mut root = row().key("workspace").w_full().h_full().fill(c.background);
        if self.store.is_none() {
            return root.center().padding(32.).child(
                text(self.note.clone().unwrap_or_default())
                    .color(c.error)
                    .font(BODY)
                    .wrap(),
            );
        }
        let rail = self.sidebar && width >= 900.;
        if rail {
            root = root.child(self.sidebar());
        }
        let mut main = col().key("main").grow(1.).shrink().min_w(0.).h_full();
        if self.panel.is_none() {
            main = main.child(self.toolbar(width < 900.));
        }
        if let Some(note) = &self.note {
            main = main.child(
                row()
                    .key("notice")
                    .h(NOTICE_HEIGHT)
                    .center_y()
                    .gap(8.)
                    .px(14.)
                    .py(2.)
                    .fill(c.tint)
                    .child(
                        text(note.clone())
                            .font(LABEL)
                            .color(c.text)
                            .truncate()
                            .grow(1.)
                            .shrink()
                            .min_w(0.),
                    )
                    .child(small("clear", "Dismiss", Icon::X, c, Action::Clear)),
            );
        }
        let content = if let Some(panel) = self.panel {
            self.panel_view(panel)
        } else {
            self.grid(
                width - if rail { SIDEBAR_WIDTH } else { 0. },
                height
                    - TOOLBAR_HEIGHT
                    - if self.note.is_some() {
                        NOTICE_HEIGHT
                    } else {
                        0.
                    },
            )
        };
        root.child(main.child(content))
    }

    fn toolbar(&self, narrow: bool) -> El {
        let c = self.data.colors;
        let toggle = if narrow {
            Action::Show(Panel::Navigation)
        } else {
            Action::ToggleSidebar
        };
        let mut header = row()
            .key("toolbar")
            .h(TOOLBAR_HEIGHT)
            .center_y()
            .px(12.)
            .gap(6.)
            .child(small("sidebar", "Projects", Icon::Sidebar, c, toggle))
            .child(self.folder_button())
            .child(small(
                "changes",
                "Changes and worktrees",
                Icon::Branch,
                c,
                Action::Show(Panel::Changes),
            ))
            .child(small(
                "github",
                "GitHub",
                Icon::Pull,
                c,
                Action::Show(Panel::Github),
            ))
            .child(el().grow(1.));
        if narrow || !self.sidebar {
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
        if self.active.target.thread.is_some() && self.space() {
            header = header.child(named(
                "delegate",
                "Delegate",
                Icon::Branch,
                c,
                Action::Show(Panel::Delegate),
            ));
        }
        header = header.child(self.split_control());
        header.child(small(
            "reload",
            "Reload workspace",
            Icon::Refresh,
            c,
            Action::Refresh,
        ))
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
            .child(Icon::Folder.draw(17., c.muted))
            .child(
                text(name)
                    .font(TITLE)
                    .color(c.text)
                    .truncate()
                    .shrink()
                    .min_w(0.),
            )
    }

    fn sidebar(&self) -> El {
        let c = self.data.colors;
        let logo = row()
            .h(TOOLBAR_HEIGHT)
            .px(9.)
            .gap(9.)
            .center_y()
            .child(brand(21., c.accent))
            .child(text("pBrainCode").font(TITLE).color(c.text));
        let panel = col()
            .key("rail")
            .w(SIDEBAR_WIDTH)
            .h_full()
            .px(12.)
            .gap(3.)
            .fill(c.rail)
            .child(logo)
            .child(named("new", "New thread", Icon::New, c, Action::New))
            .child(named(
                "prompts",
                "Prompt catalog",
                Icon::Catalog,
                c,
                Action::Show(Panel::Catalog),
            ))
            .child(named(
                "models",
                "Model scores",
                Icon::Models,
                c,
                Action::Show(Panel::Models),
            ))
            .child(el().h(12.))
            .child(self.projects());
        self.footer(panel)
    }

    fn footer(&self, panel: El) -> El {
        let c = self.data.colors;
        self.quotas(panel)
            .child(named(
                "upstream",
                "Upstream reviews",
                Icon::Branch,
                c,
                Action::Show(Panel::Upstream),
            ))
            .child(named(
                "inbox",
                "Crash reports",
                Icon::Reports,
                c,
                Action::Show(Panel::Inbox),
            ))
            .child(named(
                "providers",
                "Providers",
                Icon::Terminal,
                c,
                Action::Show(Panel::Providers),
            ))
            .child(
                row()
                    .center_y()
                    .child(
                        named(
                            "settings",
                            "Settings",
                            Icon::Settings,
                            c,
                            Action::Show(Panel::Settings),
                        )
                        .grow(1.),
                    )
                    .child(
                        button("help", "Keyboard shortcuts", c, Action::Show(Panel::Help))
                            .help("Keyboard shortcuts")
                            .child(text("F1").font(CAPTION.mono()).color(c.muted)),
                    ),
            )
            .child(el().h(9.))
    }

    fn quotas(&self, mut panel: El) -> El {
        let c = self.data.colors;
        for provider in self
            .data
            .overview
            .providers
            .iter()
            .filter(|p| p.usage.is_some())
            .take(3)
        {
            let Some(peak) = provider.peak else {
                continue;
            };
            let usage = format!("{peak:.0}% used");
            let line = button(
                format!("quota-{}", provider.name),
                provider.name.clone(),
                c,
                Action::Show(Panel::Providers),
            )
            .h(25.)
            .help(provider.usage.clone().unwrap_or_default())
            .child(
                text(provider.name.clone())
                    .font(CAPTION)
                    .color(c.text)
                    .shrink()
                    .truncate(),
            )
            .child(el().grow(1.))
            .child(text(usage).color(c.muted).font(CAPTION).shrink().truncate());
            panel = panel.child(line);
        }
        panel
    }

    pub fn projects(&self) -> El {
        let c = self.data.colors;
        let head = row()
            .center_y()
            .gap(6.)
            .px(4.)
            .child(text("Projects").font(CAPTION).color(c.muted).grow(1.))
            .child(small(
                "find",
                "Find threads",
                Icon::Search,
                c,
                Action::Show(Panel::Find),
            ))
            .child(small(
                "project",
                "New project",
                Icon::Add,
                c,
                Action::Show(Panel::Project),
            ));
        let mut list = crate::controls::scroll("project-list").gap(2.);
        for project in self.data.overview.projects.iter().take(256) {
            let target = Target::blank(project.id);
            let mut item = button(
                format!("project-{}", project.id),
                project.name.clone(),
                c,
                Action::Select(target),
            )
            .child(Icon::Folder.draw(17., c.muted))
            .child(
                text(project.name.clone())
                    .color(c.text)
                    .font(LABEL)
                    .truncate()
                    .shrink()
                    .min_w(0.),
            );
            if target == self.active.target {
                item = item.fill(c.tint);
            }
            list = list.child(item);
            for thread in self
                .data
                .overview
                .threads
                .iter()
                .filter(|t| t.project == project.id)
                .take(256)
            {
                list = list.child(self.thread_item(thread));
            }
            list = list.child(el().h(8.));
        }
        col().grow(1.).min_h(0.).child(head).child(list)
    }

    pub fn thread_item(&self, t: &Thread) -> El {
        let c = self.data.colors;
        let target = Target {
            project: t.project,
            thread: Some(t.id),
            parent: None,
        };
        let slot = self.panes().find(|p| p.target == target).map(|p| p.number);
        let selected = self.active.target == target;
        let mut item = button(
            format!("thread-{}", t.id),
            t.title.clone(),
            c,
            Action::Select(target),
        )
        .h(32.)
        .child(el().w(if t.parent.is_some() { 16. } else { 6. }));
        if selected {
            item = item.fill(c.tint);
        }
        if t.parent.is_some() {
            item = item.child(Icon::Branch.draw(15., c.muted));
        }
        if t.status == "running" {
            item = item.child(el().w(6.).h(6.).radius(3.).fill(c.signal));
        }
        item = item.child(
            text(t.title.clone())
                .font(LABEL)
                .color(if slot.is_some() { c.text } else { c.muted })
                .shrink()
                .grow(1.)
                .min_w(0.)
                .truncate(),
        );
        if let Some(number) = slot {
            item = item.child(
                text(number.to_string())
                    .font(CAPTION.mono())
                    .color(if selected { c.signal } else { c.muted }),
            );
        }
        item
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
            body = body
                .radius(12.)
                .border(1., if active { c.accent.alpha(0.72) } else { c.line });
        }
        if multiple
            || !self.others.is_empty()
            || pane.target.thread.is_some()
            || pane.target.parent.is_some()
        {
            body = body.child(self.pane_header(pane));
        }
        let timeline = if let Some(id) = pane.target.thread {
            self.history(pane, id)
        } else {
            self.welcome(pane, multiple)
        };
        body.child(timeline).child(self.composer(pane, multiple))
    }

    fn pane_header(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let mut header = self.title_bar(pane);
        if pane.target.thread.is_some() {
            header = header.child(small(
                format!("tree-{n}"),
                "Conversation branches",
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
        let title = thread.map_or(fallback, |t| t.title.as_str());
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
                    .child(text(n.to_string()).font(CAPTION.mono()).color(
                        if n == self.active.number {
                            c.signal
                        } else {
                            c.muted
                        },
                    ))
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
        let mut content = col().grow(1.).min_h(0.).center().gap(16.);
        if multiple {
            return content.child(brand(27., c.muted));
        }
        let mut starters = row().gap(6.).center().flex_wrap();
        for (label, fill) in [
            (
                "Explore project",
                "Walk me through the main entry points and how the pieces fit together.",
            ),
            (
                "Review changes",
                "Review the working tree for regressions, with file and line references.",
            ),
            (
                "Run tests",
                "Run the relevant tests and explain any failures.",
            ),
        ] {
            starters = starters.child(
                button(
                    format!("start-{label}"),
                    label,
                    c,
                    Action::Fill(fill.into()),
                )
                .child(text(label).font(LABEL).color(c.muted)),
            );
        }
        let title = if pane.target.parent.is_some() {
            "What should this agent do?"
        } else {
            "What are we building?"
        };
        content = content
            .child(brand(36., c.accent))
            .child(text(title).font(TextStyle::new(26., 600.)).color(c.text));
        content.child(starters)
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
            .scroll(ScrollSpec::stick_bottom())
            .gap(18.)
            .px(18.)
            .py(12.)
            .center_y();
        let job = self.jobs.get(&id);
        let busy = job.is_some() || self.thread(id).is_some_and(|t| t.status == "running");
        for message in messages.iter().take(128) {
            stream = stream.child(self.bubble(pane, message, busy));
        }
        if !busy && batch.before.is_none() {
            stream = self.collect_button(id, messages.last(), stream);
        }
        if let Some(job) = job.filter(|_| batch.before.is_none()) {
            if messages
                .last()
                .is_none_or(|m| m.role != "user" || m.body != job.prompt)
            {
                stream = stream.child(prose(&job.prompt, c, false));
            }
            stream = stream.child(prose(job.live_text(), c, false));
            if let Some(request) = &job.permission
                && !job.stopping()
            {
                stream = stream.child(self.decisions(id, request));
            }
        }
        if let Some(report) = self.reports.get(&id).filter(|_| batch.before.is_none()) {
            stream = stream.child(self.knowledge_report(id, report));
        }
        let stream = reading.observe(id, stream);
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
        col()
            .key(format!("pbrain-{id}"))
            .max_w(820.)
            .w_full()
            .gap(4.)
            .child(text(title.to_owned()).font(LABEL).color(c.signal))
            .child(prose(body, c, false))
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
                        .color(if allow { c.accent } else { c.text }),
                ),
            );
        }
        col()
            .max_w(820.)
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
        let (name, color) = match message.role.as_str() {
            "user" => ("You", c.muted),
            "error" => ("Error", c.error),
            _ => (pane.provider.as_str(), c.signal),
        };
        let mut head = row()
            .center_y()
            .gap(4.)
            .h(26.)
            .child(text(name).font(LABEL).color(color))
            .child(el().grow(1.));
        if message.edited {
            head = head.child(text("Edited").font(CAPTION).color(c.muted));
            if !busy {
                head = head.child(small(
                    format!("undo-{id}"),
                    "Undo edit",
                    Icon::Back,
                    c,
                    Action::Undo(id, message.version),
                ));
            }
        }
        if !busy && message.can_redo {
            head = head.child(small(
                format!("redo-{id}"),
                "Redo edit",
                Icon::Refresh,
                c,
                Action::Redo(id, message.version),
            ));
        }
        head = head.child(small(
            format!("copy-{id}"),
            "Copy",
            Icon::Copy,
            c,
            Action::Copy(id),
        ));
        if !busy {
            head = head.child(small(
                format!("edit-{id}"),
                "Edit message",
                Icon::Edit,
                c,
                Action::InPane(
                    pane.number,
                    PaneAction::Show(Panel::Edit(id, message.version)),
                ),
            ));
        }
        col()
            .key(format!("message-{id}"))
            .max_w(820.)
            .w_full()
            .gap(4.)
            .child(head)
            .child(prose(&message.body, c, message.role == "error"))
    }

    fn prompt_editor(&self, pane: &Pane, multiple: bool) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let hint = if pane.target.thread.is_some() {
            "Follow up…"
        } else {
            "Describe a task…"
        };
        let prompt = text_input(&pane.draft, BODY)
            .key(pane.prompt())
            .label("Prompt")
            .placeholder(hint, c.muted)
            .color(c.text)
            .wrap_anywhere()
            .w_full()
            .on_edit_opt(move |s: &mut Self| s.pane_mut(n).map(|p| &mut p.draft))
            .on_input_key(move |s: &mut Self, ev, tx| {
                if ev.key == Key::Enter && !ev.mods.shift {
                    s.act(Action::InPane(n, PaneAction::Send), tx);
                    true
                } else {
                    false
                }
            });
        col()
            .min_h(30.)
            .max_h(if multiple { 84. } else { 160. })
            .key(format!("pane-{n}/input"))
            .scroll(ScrollSpec::default())
            .px(6.)
            .child(prompt)
    }

    fn prompt_tools(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        row()
            .center_y()
            .gap(4.)
            .child(
                button(
                    format!("pane-{n}/providers"),
                    "Choose provider",
                    c,
                    Action::InPane(n, PaneAction::Show(Panel::Providers)),
                )
                .child(
                    text(
                        pane.target
                            .thread
                            .and_then(|id| self.thread(id))
                            .and_then(|t| t.model.as_ref())
                            .map_or_else(
                                || pane.provider.clone(),
                                |m| format!("{} · {m}", pane.provider),
                            ),
                    )
                    .font(LABEL)
                    .color(c.text)
                    .truncate()
                    .shrink(),
                )
                .shrink()
                .min_w(0.)
                .child(Icon::Down.draw(14., c.muted)),
            )
            .child(small(
                format!("pane-{n}/prompts"),
                "Prompt catalog",
                Icon::Catalog,
                c,
                Action::InPane(n, PaneAction::Show(Panel::Catalog)),
            ))
            .child(el().grow(1.))
            .child(self.send_button(pane))
    }

    fn send_button(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        if pane
            .target
            .thread
            .is_some_and(|id| self.jobs.contains_key(&id))
        {
            small(
                format!("pane-{n}/stop"),
                "Stop",
                Icon::Stop,
                c,
                Action::InPane(n, PaneAction::Stop),
            )
            .fill(c.tint)
        } else {
            let enabled = !pane.draft.text.trim().is_empty();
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
            .help("Send")
            .child(Icon::Send.draw(19., if enabled { c.ink() } else { c.muted }))
        }
    }
    fn composer(&self, pane: &Pane, multiple: bool) -> El {
        let c = self.data.colors;
        let card = col()
            .max_w(840.)
            .w_full()
            .gap(6.)
            .padding(9.)
            .radius(12.)
            .fill(c.surface)
            .border(
                1.,
                if !multiple && pane.draft.focused {
                    c.accent.alpha(0.6)
                } else {
                    c.line
                },
            )
            .child(self.prompt_editor(pane, multiple))
            .child(self.prompt_tools(pane));
        col()
            .center_y()
            .padding(if multiple { 10. } else { 22. })
            .child(card)
    }
}

fn prose(source: &str, c: Colors, error: bool) -> El {
    let mut body = col().gap(7.).w_full().max_w(820.);
    for (part, block) in source.splitn(65, "```").enumerate() {
        if block.trim().is_empty() {
            continue;
        }
        if part % 2 == 1 {
            let code = block.split_once('\n').map_or(block, |(_, code)| code);
            body = body.child(
                col().fill(c.surface).radius(8.).padding(12.).child(
                    text(code.trim_end())
                        .font(CODE)
                        .color(c.text)
                        .wrap_anywhere()
                        .selectable(true),
                ),
            );
        } else {
            body = body.child(
                text(block.trim())
                    .font(BODY)
                    .color(if error { c.error } else { c.text })
                    .wrap_anywhere()
                    .selectable(true),
            );
        }
    }
    body
}
