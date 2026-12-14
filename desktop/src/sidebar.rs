use crate::{
    Action, Panel, Studio, Target, Thread,
    controls::{CAPTION, Icon, LABEL, TITLE, brand, button, scroll, small},
    frame::{Frame, HEIGHT},
    identity::monogram,
};
use rune::{El, col, el, row, text};

pub const WIDTH: f32 = 266.;

impl Studio {
    pub fn sidebar(&self, frame: Frame, width: f32) -> El {
        let c = self.data.colors;
        let header = frame
            .band(row())
            .key("rail-title")
            .h(HEIGHT)
            .gap(9.)
            .center_y()
            .pl(6. + frame.leading)
            .pr(6.)
            .child(brand(36., Some(c.text)))
            .child(el().grow(1.))
            .child(small(
                "sidebar",
                "Hide sidebar",
                Icon::Sidebar,
                c,
                Action::ToggleSidebar,
            ));
        let search = self.sidebar_search();
        let rail = col()
            .key("rail")
            .w(width - 5.)
            .h_full()
            .px(12.)
            .gap(5.)
            .fill(c.rail)
            .child(header)
            .child(search)
            .child(self.quick_actions())
            .child(
                crate::controls::named(
                    "actions",
                    "Actions",
                    Icon::Actions,
                    c,
                    Action::Page(Panel::Actions),
                )
                .fill(if self.panel == Some(Panel::Actions) {
                    c.tint
                } else {
                    c.rail
                }),
            )
            .child(el().h(6.))
            .child(self.projects());
        row()
            .h_full()
            .w(width)
            .child(self.footer(rail))
            .child(self.edge(false))
    }

    fn quick_actions(&self) -> El {
        let c = self.data.colors;
        row()
            .center_y()
            .gap(4.)
            .child(
                button("new", "New thread", c, Action::New)
                    .grow(1.)
                    .child(Icon::New.draw(17., c.text))
                    .child(text("New thread").font(LABEL).color(c.text)),
            )
            .child(small(
                "prompts",
                "Prompt catalog",
                Icon::Catalog,
                c,
                Action::Page(Panel::Catalog),
            ))
            .child(small(
                "models",
                "Model scores",
                Icon::Models,
                c,
                Action::Page(Panel::Models),
            ))
    }

    fn footer(&self, mut rail: El) -> El {
        let c = self.data.colors;
        for provider in self
            .data
            .overview
            .providers
            .iter()
            .filter(|p| p.peak.is_some())
            .take(3)
        {
            let Some(peak) = provider.peak else { continue };
            let usage = button(
                format!("quota-{}", provider.name),
                provider.name.clone(),
                c,
                Action::Show(Panel::Providers),
            )
            .h(25.)
            .help(provider.usage.clone().unwrap_or_default())
            .child(self.provider_mark(&provider.name, 14.))
            .child(
                text(provider.name.clone())
                    .font(CAPTION)
                    .color(c.text)
                    .min_w(0.)
                    .grow(1.)
                    .shrink()
                    .truncate(),
            )
            .child(
                text(format!("{peak:.0}% used"))
                    .font(CAPTION)
                    .color(c.muted),
            );
            rail = rail.child(usage);
        }
        let mut tools = row().center_y().gap(4.);
        for (key, label, symbol, panel) in [
            ("settings", "Settings", Icon::Settings, Panel::Settings),
            (
                "providers",
                "Providers and limits",
                Icon::People,
                Panel::Providers,
            ),
            ("upstream", "Upstream reviews", Icon::Pull, Panel::Upstream),
            ("inbox", "Crash reports", Icon::Reports, Panel::Inbox),
        ] {
            tools = tools.child(small(key, label, symbol, c, Action::Show(panel)));
        }
        rail.child(el().h(1.).fill(c.line.alpha(0.6)))
            .child(tools.child(el().grow(1.)).child(small(
                "help",
                "Keyboard shortcuts",
                Icon::Keyboard,
                c,
                Action::Show(Panel::Help),
            )))
            .child(el().h(6.))
    }

    pub fn fold_project(&mut self, id: i64) {
        if !self.collapsed.remove(&id) && self.collapsed.len() < 256 {
            self.collapsed.insert(id);
        }
    }

    pub fn projects(&self) -> El {
        let c = self.data.colors;
        let recent = self.display.recent;
        let head = self.order_buttons(recent);
        let mut list = scroll(if recent {
            "recent-list"
        } else {
            "project-list"
        })
        .gap(2.);
        if recent {
            for thread in self.data.overview.threads.iter().take(256) {
                list = list.child(self.thread_row(thread));
            }
            if self.data.overview.threads.is_empty() {
                list = list.child(
                    text("New conversations appear here.")
                        .color(c.muted)
                        .font(LABEL)
                        .wrap()
                        .padding(10.),
                );
            }
        } else {
            for project in self.data.overview.projects.iter().take(256) {
                list = list.child(self.project_row(project));
                if self.collapsed.contains(&project.id) {
                    continue;
                }
                list = self.grouped(list, project.id);
                list = list.child(el().key(format!("project-gap-{}", project.id)).h(7.));
            }
        }
        col().grow(1.).min_h(0.).gap(6.).child(head).child(list)
    }

    fn grouped(&self, mut list: El, project: i64) -> El {
        let mut by_group = std::collections::BTreeMap::new();
        for thread in self
            .data
            .overview
            .threads
            .iter()
            .filter(|t| t.project == project)
            .take(256)
        {
            let label = self.data.groups.get(&thread.id).map_or("", String::as_str);
            by_group.entry(label).or_insert_with(Vec::new).push(thread);
        }
        for (label, threads) in by_group {
            if !label.is_empty() {
                list = list.child(
                    text(label.to_owned())
                        .key(format!(
                            "group-{project}-{}",
                            label.replace('%', "%25").replace('/', "%2F")
                        ))
                        .font(CAPTION)
                        .color(self.data.colors.muted)
                        .px(12.)
                        .py(6.),
                );
            }
            for thread in threads {
                list = list.child(self.thread_row(thread));
            }
        }
        list
    }

    fn order_buttons(&self, recent: bool) -> El {
        let c = self.data.colors;
        let mut head = row().center_y().gap(2.);
        for (key, label, on) in [
            ("project-order", "Projects", !recent),
            ("recent-order", "Recent", recent),
        ] {
            let choice = crate::settings::Display {
                recent: key == "recent-order",
                ..self.display
            };
            head = head.child(
                button(key, label, c, Action::Display(choice))
                    .h(27.)
                    .px(7.)
                    .fill(if on {
                        c.text.alpha(0.07)
                    } else {
                        c.text.alpha(0.)
                    })
                    .child(
                        text(label)
                            .font(CAPTION)
                            .color(if on { c.text } else { c.muted }),
                    ),
            );
        }
        head = head
            .child(el().grow(1.))
            .child(small(
                "organize",
                "Organize threads",
                Icon::Organize,
                c,
                Action::Library(crate::library::Input::Draft),
            ))
            .child(small(
                "project",
                "New project",
                Icon::Add,
                c,
                Action::Show(Panel::Project),
            ));
        head
    }

    fn project_row(&self, project: &omarchycode::Project) -> El {
        let c = self.data.colors;
        let target = Target::blank(project.id);
        let hidden = self.collapsed.contains(&project.id);
        let mut item = button(
            format!("project-{}", project.id),
            project.name.clone(),
            c,
            Action::Select(target),
        )
        .grow(1.)
        .min_w(0.)
        .shrink()
        .help("Start a thread in this project")
        .child(monogram(&project.name, 20., c))
        .child(
            text(project.name.clone())
                .color(c.text)
                .font(TITLE)
                .truncate()
                .shrink()
                .min_w(0.),
        );
        if target == self.active.target {
            item = item.fill(c.tint);
        }
        let id = project.id;
        let item = item.on_secondary_press(move |s: &mut Self, _, tx| {
            s.act(Action::Library(crate::library::Input::Project(id)), tx);
        });
        row()
            .key(format!("project-row-{id}"))
            .hover_group()
            .center_y()
            .child(item)
            .child(
                small(
                    format!("manage-{id}"),
                    "Edit project",
                    Icon::Edit,
                    c,
                    Action::Library(crate::library::Input::Project(id)),
                )
                .group_opacity(0., 1.),
            )
            .child(small(
                format!("fold-{}", project.id),
                if hidden {
                    "Show threads"
                } else {
                    "Collapse threads"
                },
                if hidden { Icon::Chevron } else { Icon::Down },
                c,
                Action::Fold(project.id),
            ))
    }

    /// A thread in the sidebar, with its menu behind a hover button and a right click. The
    /// row, not the thread's button, shows hover and selection, so they span the menu button.
    fn thread_row(&self, t: &Thread) -> El {
        if self.data.workspace.is_none() {
            return self.thread_item(t);
        }
        let c = self.data.colors;
        let id = t.id;
        let open = self.references.menu == Some(id);
        let menu = crate::references::Input::Menu(Some(id));
        let item = self
            .thread_button(t, false)
            .hover(c.text.alpha(0.))
            .grow(1.)
            .min_w(0.)
            .shrink()
            .on_secondary_press(move |s: &mut Self, _, tx| {
                s.references.menu = None;
                s.act(Action::Reference(menu), tx);
            });
        let selected = self.active.target.thread == Some(id) && self.active.target.parent.is_none();
        row()
            .key(format!("thread-row-{id}"))
            .hover_group()
            .center_y()
            .radius(7.)
            .hover(c.text.alpha(0.07))
            .fill(c.text.alpha(if selected { 0.09 } else { 0. }))
            .child(item)
            .child(
                small(
                    format!("thread-more-{id}"),
                    "Thread actions",
                    Icon::More,
                    c,
                    Action::Reference(menu),
                )
                .label(format!("Thread actions for {}", self.display_title(t)))
                .group_opacity(if open { 1. } else { 0. }, 1.),
            )
    }

    pub fn display_title<'a>(&self, t: &'a Thread) -> &'a str {
        if t.title == "New thread"
            && self
                .panes()
                .chain(&self.drafts)
                .any(|p| p.target.thread == Some(t.id) && p.organizing())
        {
            "Organize threads"
        } else {
            &t.title
        }
    }

    pub fn thread_item(&self, t: &Thread) -> El {
        self.thread_button(t, true)
    }

    /// A thread's button, shaded when it is the active thread and `shade` is set.
    fn thread_button(&self, t: &Thread, shade: bool) -> El {
        let c = self.data.colors;
        let target = Target {
            project: t.project,
            thread: Some(t.id),
            parent: None,
        };
        let slot = self.panes().find(|p| p.target == target).map(|p| p.number);
        let selected = self.active.target == target;
        let dense = self.display.compact;
        let title = self.display_title(t);
        let mut item = button(format!("thread-{}", t.id), title, c, Action::Select(target))
            .help(format!("{} · {title}", t.provider))
            .h(if dense { 34. } else { 54. });
        if selected && shade {
            item = item.fill(c.text.alpha(0.09));
        }
        if t.parent.is_some() {
            item = item.child(Icon::Branch.draw(14., c.muted));
        }
        let title = text(title)
            .font(LABEL)
            .color(c.text)
            .min_w(0.)
            .shrink()
            .truncate();
        if dense {
            item = item
                .child(self.provider_mark(&t.provider, 15.))
                .child(title.grow(1.));
        } else {
            let detail = row()
                .w_full()
                .center_y()
                .gap(6.)
                .child(self.provider_mark(&t.provider, 13.))
                .child(
                    text(self.thread_detail(t))
                        .font(CAPTION)
                        .color(c.muted)
                        .truncate()
                        .min_w(0.)
                        .shrink(),
                );
            item = item.child(
                col()
                    .gap(4.)
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .child(title)
                    .child(detail),
            );
        }
        self.thread_status(t, item, slot, selected)
    }

    fn thread_status(&self, t: &Thread, mut item: El, slot: Option<u8>, selected: bool) -> El {
        let c = self.data.colors;
        let job = self.jobs.get(&t.id);
        let status = match job {
            Some(j) if j.stopping() => Some(("Stopping", c.muted)),
            Some(j) if j.permission.is_some() => Some(("Approve", c.signal)),
            Some(j) if !j.live.reply.is_empty() => Some(("Writing", c.signal)),
            Some(_) => Some(("Working", c.signal)),
            None => match t.status.as_str() {
                "running" => Some(("Working", c.signal)),
                "failed" => Some(("Failed", c.error)),
                "stopped" => Some(("Stopped", c.muted)),
                _ => None,
            },
        };
        if let Some((label, color)) = status {
            item = item.child(
                row()
                    .center_y()
                    .gap(5.)
                    .child(el().w(6.).h(6.).radius(3.).fill(color))
                    .child(text(label).font(CAPTION).color(color)),
            );
        } else if let Some(n) = slot {
            item = item.child(
                el().w(18.)
                    .h(18.)
                    .radius(5.)
                    .center()
                    .fill(c.text.alpha(0.06))
                    .child(text(n.to_string()).font(CAPTION.mono()).color(if selected {
                        c.signal
                    } else {
                        c.muted
                    })),
            );
        }
        item
    }

    fn thread_detail(&self, t: &Thread) -> String {
        if (self.display.recent || self.panel == Some(Panel::Find))
            && let Some(p) = self
                .data
                .overview
                .projects
                .iter()
                .find(|p| p.id == t.project)
        {
            return format!("{} · {}", p.name, t.provider);
        }
        let defaults = self.selector.defaults.get(&t.provider);
        let model = t
            .model
            .as_ref()
            .or_else(|| defaults.map(|p| &p.0).filter(|s| !s.is_empty()));
        let effort = t
            .effort
            .as_ref()
            .or_else(|| defaults.map(|p| &p.1).filter(|s| !s.is_empty()));
        match (model, effort) {
            (Some(m), Some(e)) => format!(
                "{} · {}",
                self.short_model(&t.provider, m),
                crate::picker::effort_label(e)
            ),
            (Some(m), None) => self.model_name(&t.provider, m),
            _ => format!("{} default", t.provider),
        }
    }

    fn sidebar_search(&self) -> El {
        let c = self.data.colors;
        button("find", "Find threads", c, Action::Show(Panel::Find))
            .help("Search projects, threads and messages")
            .child(Icon::Search.draw(16., c.muted))
            .child(text("Search").font(LABEL).color(c.muted).grow(1.))
            .child(
                text(if cfg!(target_os = "macos") {
                    "⇧⌘F"
                } else {
                    "Ctrl Shift F"
                })
                .font(CAPTION)
                .color(c.muted),
            )
            .fill(c.text.alpha(0.045))
            .border(1., c.text.alpha(0.06))
    }
}
