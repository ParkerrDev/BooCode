use crate::{
    Action, Pane, Panel, Studio, Target, Thread,
    controls::{BODY, CAPTION, CODE, Icon, LABEL, TITLE, brand, button, named, small},
    theme::Colors,
};
use rune::{Cx, El, Key, ScrollSpec, TextStyle, col, el, row, text, text_input};

impl Studio {
    pub fn view(&self, cx: &mut Cx<Self>) -> El {
        let c = self.data.colors;
        let [width, height] = cx.layout_size("workspace").unwrap_or([1220., 790.]);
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
            self.grid(width < 748., height < 632.)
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
            .h(54.)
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
        if self.active.target.thread.is_some() && self.others.len() < 3 {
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
        if self.others.len() < 3 {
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
        button("folder", "Project folders", c, Action::Show(Panel::Folder))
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
            .h(54.)
            .px(9.)
            .gap(9.)
            .center_y()
            .child(brand(21., c.accent))
            .child(text("OmarchyCode").font(TITLE).color(c.text));
        let panel = col()
            .key("rail")
            .w(238.)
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
            let usage = provider
                .usage
                .as_deref()
                .unwrap_or_default()
                .split('·')
                .next()
                .unwrap_or_default();
            let line = button(
                format!("quota-{}", provider.name),
                provider.name.clone(),
                c,
                Action::Show(Panel::Providers),
            )
            .h(25.)
            .child(
                text(provider.name.clone())
                    .font(CAPTION)
                    .color(c.text)
                    .shrink()
                    .truncate(),
            )
            .child(el().grow(1.))
            .child(
                text(usage.trim())
                    .color(c.muted)
                    .font(CAPTION)
                    .shrink()
                    .truncate(),
            );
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
        let slot = (1..=4).find(|n| self.pane(*n).is_some_and(|p| p.target == target));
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

    fn grid(&self, narrow: bool, short: bool) -> El {
        let tabs = narrow || short && self.others.len() > 1;
        let mut area = col()
            .key("tiles")
            .grow(1.)
            .shrink()
            .min_h(0.)
            .gap(8.)
            .px(10.)
            .child(el().h(0.));
        if tabs && !self.others.is_empty() {
            let c = self.data.colors;
            let mut strip = row().gap(6.);
            for pane in (1..=4).filter_map(|n| self.pane(n)) {
                let mut tab = button(
                    format!("tab-{}", pane.number),
                    pane.provider.clone(),
                    c,
                    Action::Focus(pane.number),
                )
                .child(
                    text(format!("{}  {}", pane.number, pane.provider))
                        .font(CAPTION)
                        .color(c.text)
                        .truncate()
                        .shrink(),
                )
                .shrink();
                if pane.number == self.active.number {
                    tab = tab.fill(c.tint);
                }
                strip = strip.child(tab);
            }
            area = area.child(strip);
        }
        let visible: Vec<&Pane> = (1..=4)
            .filter_map(|n| self.pane(n))
            .filter(|p| !(self.expanded || tabs) || p.number == self.active.number)
            .collect();
        for (index, pair) in visible.chunks(2).enumerate() {
            let mut line = row()
                .key(format!("row-{index}"))
                .gap(8.)
                .grow(1.)
                .h(0.)
                .min_h(0.)
                .shrink();
            for pane in pair {
                line = line.child(self.pane_view(pane, visible.len() > 1));
            }
            area = area.child(line);
        }
        area.child(el().h(2.))
    }

    fn pane_view(&self, pane: &Pane, multiple: bool) -> El {
        let c = self.data.colors;
        let number = pane.number;
        let active = number == self.active.number;
        let mut body = col()
            .key(format!("pane-{number}"))
            .grow(1.)
            .w(0.)
            .min_w(0.)
            .shrink()
            .h_full()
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
                    Action::Maximize,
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

    fn history(&self, pane: &Pane, id: i64) -> El {
        let c = self.data.colors;
        let count = self.pages.get(&id).copied().unwrap_or(128);
        let messages = self.data.histories.get(&id).map_or(&[][..], Vec::as_slice);
        let start = messages.len().saturating_sub(count);
        let mut stream = col()
            .key(format!("pane-{}/conversation", pane.number))
            .h(0.)
            .grow(1.)
            .min_h(0.)
            .shrink()
            .scroll(ScrollSpec::stick_bottom())
            .gap(18.)
            .px(18.)
            .py(12.)
            .center_y();
        if start > 0 && count < 4096 {
            stream = stream.child(
                button(
                    format!("more-{id}"),
                    "Earlier messages",
                    c,
                    Action::Earlier(id),
                )
                .child(text("Earlier messages").font(CAPTION).color(c.muted)),
            );
        }
        let job = self.jobs.get(&id);
        let busy = job.is_some() || self.thread(id).is_some_and(|t| t.status == "running");
        for message in messages.iter().skip(start).take(count) {
            stream = stream.child(self.bubble(pane, message, busy));
        }
        if let Some(job) = job {
            if messages
                .last()
                .is_none_or(|m| m.role != "user" || m.body != job.prompt)
            {
                stream = stream.child(prose(&job.prompt, c, false));
            }
            let hint = if job.stopping() {
                "Stopping…"
            } else {
                "Working…"
            };
            stream = stream.child(prose(
                if job.output.is_empty() {
                    hint
                } else {
                    &job.output
                },
                c,
                false,
            ));
        }
        stream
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
                    Action::Undo(id),
                ));
            }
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
                Action::Show(Panel::Edit(id)),
            ));
        }
        col().max_w(820.).w_full().gap(4.).child(head).child(prose(
            &message.body,
            c,
            message.role == "error",
        ))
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
                    s.activate(n);
                    s.act(Action::Submit, tx);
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
                    Action::Show(Panel::Providers),
                )
                .child(
                    text(pane.provider.clone())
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
                Action::Show(Panel::Catalog),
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
                Action::Stop,
            )
            .fill(c.tint)
        } else {
            let enabled = !pane.draft.text.trim().is_empty();
            button(format!("pane-{n}/send"), "Send", c, Action::Submit)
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
