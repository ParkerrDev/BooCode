use crate::{
    Action, Panel, Studio, Target, Thread,
    controls::{CAPTION, Icon, LABEL, TITLE, brand, button, scroll, small},
    identity::monogram,
};
use rune::{El, TextStyle, col, el, row, text};

pub const WIDTH: f32 = 266.;
pub const HEIGHT: f32 = 54.;

impl Studio {
    pub fn sidebar(&self) -> El {
        let c = self.data.colors;
        let header = row()
            .h(HEIGHT)
            .gap(9.)
            .center_y()
            .px(6.)
            .child(brand(20., c.accent))
            .child(
                text("pBrainCode")
                    .font(TextStyle::new(15., 610.))
                    .color(c.text),
            )
            .child(el().grow(1.))
            .child(small(
                "sidebar",
                "Hide sidebar",
                Icon::Sidebar,
                c,
                Action::ToggleSidebar,
            ));
        let search = button("find", "Find threads", c, Action::Show(Panel::Find))
            .help("Search projects, threads and messages")
            .child(Icon::Search.draw(16., c.muted))
            .child(text("Search").font(LABEL).color(c.muted).grow(1.))
            .child(
                text(if cfg!(target_os = "macos") {
                    "⌘ F"
                } else {
                    "Ctrl F"
                })
                .font(CAPTION)
                .color(c.muted),
            )
            .fill(c.text.alpha(0.045))
            .border(1., c.text.alpha(0.06));
        let rail = col()
            .key("rail")
            .w(WIDTH - 1.)
            .h_full()
            .px(12.)
            .gap(5.)
            .fill(c.rail)
            .child(header)
            .child(search)
            .child(self.quick_actions())
            .child(el().h(6.))
            .child(self.projects());
        row()
            .h_full()
            .w(WIDTH)
            .child(self.footer(rail))
            .child(el().w(1.).h_full().fill(c.line.alpha(0.5)))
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
                Action::Show(Panel::Catalog),
            ))
            .child(small(
                "models",
                "Model scores",
                Icon::Models,
                c,
                Action::Show(Panel::Models),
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
                list = list.child(self.thread_item(thread));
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
                list = list.child(el().h(7.));
            }
        }
        col().grow(1.).min_h(0.).gap(6.).child(head).child(list)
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
        head = head.child(el().grow(1.)).child(small(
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
        row().center_y().child(item).child(small(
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

    pub fn thread_item(&self, t: &Thread) -> El {
        let c = self.data.colors;
        let target = Target {
            project: t.project,
            thread: Some(t.id),
            parent: None,
        };
        let slot = self.panes().find(|p| p.target == target).map(|p| p.number);
        let selected = self.active.target == target;
        let dense = self.display.compact;
        let mut item = button(
            format!("thread-{}", t.id),
            t.title.clone(),
            c,
            Action::Select(target),
        )
        .help(format!("{} · {}", t.provider, t.title))
        .h(if dense { 34. } else { 54. });
        if selected {
            item = item.fill(c.text.alpha(0.09));
        }
        if t.parent.is_some() {
            item = item.child(Icon::Branch.draw(14., c.muted));
        }
        let title = text(t.title.clone())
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
        let status = match t.status.as_str() {
            "running" if self.jobs.get(&t.id).is_some_and(|j| j.permission.is_some()) => {
                Some(("Approve", c.signal))
            }
            "running" => Some(("Working", c.signal)),
            "failed" => Some(("Failed", c.error)),
            "stopped" => Some(("Stopped", c.muted)),
            _ => None,
        };
        if let Some((label, color)) = status {
            item = item.child(text(label).font(CAPTION).color(color));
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
        t.model
            .as_ref()
            .map_or_else(|| t.provider.clone(), |m| format!("{} · {m}", t.provider))
    }
}
