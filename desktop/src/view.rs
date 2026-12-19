use crate::{
    Action, Pane, PaneAction, Panel, Studio,
    controls::{BODY, CAPTION, CODE, Icon, LABEL, TITLE, brand, button, named, small},
};
use rune::{Cx, El, Key, ScrollSpec, TextStyle, col, el, row, text, text_input};

use crate::sidebar::{HEIGHT as TOOLBAR_HEIGHT, WIDTH as SIDEBAR_WIDTH};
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
        let settings = self.panel == Some(Panel::Settings);
        let rail = !settings && self.sidebar && width >= 900.;
        if rail {
            root = root.child(self.sidebar());
        }
        let mut main = col().key("main").grow(1.).shrink().min_w(0.).h_full();
        let page = self.panel.filter(|p| *p != Panel::Picker);
        if page.is_none() {
            main = main.child(self.toolbar(width));
        }
        if let Some(note) = &self.note {
            main = main.child(self.notice(note));
        }
        let available = width - if rail { SIDEBAR_WIDTH } else { 0. };
        let inspect = self.display.inspector && page.is_none() && available >= 920.;
        let content = if let Some(panel) = page {
            self.panel_view(panel, width)
        } else {
            self.grid(
                available - if inspect { 265. } else { 0. },
                height
                    - TOOLBAR_HEIGHT
                    - if self.note.is_some() {
                        NOTICE_HEIGHT
                    } else {
                        0.
                    },
            )
        };
        let layout = root.child(main.child(content));
        let layout = if inspect {
            layout.child(self.inspector_view())
        } else {
            layout
        };
        if self.panel == Some(Panel::Picker) {
            layout.child(self.picker())
        } else {
            layout
        }
    }

    fn notice(&self, note: &str) -> El {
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

    fn toolbar(&self, width: f32) -> El {
        let c = self.data.colors;
        let narrow = width < 900.;
        let rail = self.sidebar && !narrow;
        let mut header = row()
            .key("toolbar")
            .h(TOOLBAR_HEIGHT)
            .center_y()
            .px(14.)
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
            let title = self.thread(id).map_or("Conversation", |t| t.title.as_str());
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
                    "Conversation branches",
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
        if self.active.target.thread.is_some() && self.space() {
            header = header.child(small(
                "delegate",
                "Delegate to another agent",
                Icon::People,
                c,
                Action::Show(Panel::Delegate),
            ));
        }
        header = header
            .child(small(
                "changes",
                "Changes and worktrees",
                Icon::Git,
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
            .child(small(
                "reload",
                "Reload workspace",
                Icon::Refresh,
                c,
                Action::Refresh,
            ))
            .child(self.split_control());
        self.details_toggle(header, width - if rail { SIDEBAR_WIDTH } else { 0. })
    }

    fn details_toggle(&self, mut header: El, available: f32) -> El {
        let c = self.data.colors;
        if available >= 920. {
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
                    c.accent.alpha(0.44)
                } else {
                    c.line.alpha(0.72)
                },
            );
        }
        if multiple || !self.others.is_empty() {
            body = body.child(self.pane_header(pane));
        }
        let timeline = if let Some(id) = pane.target.thread {
            self.history(pane, id)
        } else {
            self.welcome(pane, multiple)
        };
        if !multiple && pane.target.thread.is_none() {
            return body.child(
                col()
                    .grow(1.)
                    .min_h(0.)
                    .center()
                    .gap(6.)
                    .child(timeline)
                    .child(self.composer(pane, false))
                    .child(self.starters()),
            );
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
                    .child(self.provider_mark(&pane.provider, 17.))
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
        let title = if pane.target.parent.is_some() {
            "What should this agent do?"
        } else {
            "What are we building?"
        };
        col()
            .center()
            .gap(15.)
            .child(brand(40., c.accent))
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
                stream = stream.child(self.user_bubble(&job.prompt));
            }
            stream = stream.child(self.prose(job.live_text(), false));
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
        let (title, body) = report
            .split_once('\n')
            .unwrap_or(("actionshellengine", report));
        col()
            .key(format!("actionshellengine-{id}"))
            .max_w(self.column_width())
            .w_full()
            .gap(4.)
            .child(text(title.to_owned()).font(LABEL).color(c.signal))
            .child(self.prose(body, false))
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
            head = head
                .gap(7.)
                .child(self.provider_mark(&pane.provider, 17.))
                .child(
                    text(pane.provider.clone())
                        .font(TITLE)
                        .truncate()
                        .shrink()
                        .min_w(0.)
                        .color(if error { c.error } else { c.text }),
                );
        }
        let actions = self.message_actions(pane, message, busy);
        head = head.child(el().grow(1.)).child(actions);
        let line = col()
            .key(format!("message-{id}"))
            .hover_group()
            .max_w(self.column_width())
            .w_full()
            .gap(6.);
        if user {
            line.child(self.user_bubble(&message.body)).child(head)
        } else {
            line.child(head).child(self.prose(&message.body, error))
        }
    }

    fn message_actions(&self, pane: &Pane, message: &omarchycode::Message, busy: bool) -> El {
        let mut head = row().center_y().gap(3.).group_opacity(
            if message.edited || message.can_redo {
                1.
            } else {
                0.
            },
            1.,
        );
        let id = message.id;
        let c = self.data.colors;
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
        head
    }

    fn user_bubble(&self, source: &str) -> El {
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
                        text(source.to_owned())
                            .font(self.message_style())
                            .color(c.text)
                            .wrap_anywhere()
                            .selectable(true),
                    ),
            )
    }

    fn prose(&self, source: &str, error: bool) -> El {
        use rune_kit_core::{Markdown, MarkdownStyle};
        let c = self.data.colors;
        let body = col().w_full().max_w(self.column_width());
        if self.display.chat.plain
            || error
            || source.len() > 65_536
            || !source.contains(['*', '#', '`', '[', '_', '~', '>', '-', '|'])
        {
            return body.child(
                text(source.to_owned())
                    .font(self.message_style())
                    .color(if error { c.error } else { c.text })
                    .wrap_anywhere()
                    .selectable(true),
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
        let document = Markdown::new(source).on_link_tx(|s: &mut Studio, url, tx| {
            tx.copy(url.to_owned());
            s.note = Some("Link copied".into());
        });
        body.child(document.render(&style))
    }

    fn prompt_editor(&self, pane: &Pane, multiple: bool) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let hint = if pane.target.thread.is_some() {
            "Follow up…"
        } else {
            "Ask anything or describe a change…"
        };
        let prompt = text_input(&pane.draft, self.message_style())
            .key(pane.prompt())
            .label("Prompt")
            .placeholder(hint, c.muted)
            .color(c.text)
            .wrap_anywhere()
            .w_full()
            .on_edit_opt(move |s: &mut Self| s.pane_mut(n).map(|p| &mut p.draft))
            .on_input_key(move |s: &mut Self, ev, tx| {
                if ev.key != Key::Enter {
                    return false;
                }
                if ev.mods.shift || (s.display.chat.command_send && !ev.mods.cmd) {
                    if let Some(pane) = s.pane_mut(n) {
                        pane.draft.insert("\n");
                    }
                } else {
                    s.act(Action::InPane(n, PaneAction::Send), tx);
                }
                true
            });
        col()
            .min_h(if multiple { 30. } else { 42. })
            .max_h(if multiple { 84. } else { 160. })
            .key(format!("pane-{n}/input"))
            .scroll(ScrollSpec::default())
            .px(6.)
            .child(prompt)
    }

    fn prompt_tools(&self, pane: &Pane) -> El {
        let c = self.data.colors;
        let n = pane.number;
        let name = pane
            .target
            .thread
            .and_then(|id| self.thread(id))
            .and_then(|t| t.model.as_deref())
            .unwrap_or(&pane.provider);
        row()
            .center_y()
            .gap(3.)
            .child(small(
                format!("pane-{n}/path"),
                "Insert file path",
                Icon::Clip,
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
            .child(el().grow(1.))
            .child(small(
                format!("pane-{n}/model"),
                "Compare and select models",
                Icon::Models,
                c,
                Action::InPane(n, PaneAction::Show(Panel::Models)),
            ))
            .child(
                button(
                    format!("pane-{n}/providers"),
                    "Choose a model or provider",
                    c,
                    Action::InPane(n, PaneAction::Show(Panel::Picker)),
                )
                .help(format!("{} · Models and providers", pane.provider))
                .child(self.provider_mark(&pane.provider, 17.))
                .child(
                    text(name)
                        .font(LABEL)
                        .color(c.text)
                        .truncate()
                        .min_w(0.)
                        .shrink(),
                )
                .shrink()
                .min_w(0.)
                .child(Icon::Down.draw(13., c.muted)),
            )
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
            .disabled(!enabled)
            .help("Send")
            .child(Icon::Send.draw(19., if enabled { c.ink() } else { c.muted }))
        }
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
                    c.accent.alpha(0.36)
                } else {
                    c.line
                },
            )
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
