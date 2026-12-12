use crate::{
    Action, Change, Panel, RequestState, Studio,
    controls::{BODY, CAPTION, CODE, Icon, LABEL, TITLE, button, named, primary, scroll, small},
};
use rune::{El, Key, TextEdit, TextStyle, Tx, col, el, row, text, text_input};
use std::path::Path;

impl Studio {
    pub fn form_open(&self) -> bool {
        self.github_composing()
            || matches!(
                self.panel,
                Some(
                    Panel::Edit(..)
                        | Panel::Inbox
                        | Panel::Upstream
                        | Panel::AddProfile
                        | Panel::Project
                        | Panel::Folder
                        | Panel::Changes
                        | Panel::Quit
                        | Panel::Discard
                )
            )
    }

    pub fn show(&mut self, panel: Panel, tx: &mut Tx) {
        if self.form_open() || panel == Panel::Delegate && self.active.target.thread.is_none() {
            return;
        }
        if let Panel::Edit(id, version) = panel {
            let Some(message) = self.message_by_id(id).filter(|m| m.version == version) else {
                return;
            };
            self.editing = TextEdit::new(message.body.clone());
        } else if panel == Panel::AddProfile {
            self.profile_form = crate::profiles::Form::default();
            self.editing.clear();
        }
        self.task_only = false;
        self.field.clear();
        self.name.clear();
        self.variant = None;
        self.models = None;
        if panel == Panel::Models {
            self.clear_variant();
        }
        self.matches = None;
        self.found = None;
        self.history = None;
        self.panel = Some(panel);
        if panel == Panel::Tree {
            self.tree.clear();
            self.load_tree(0);
        }
        if panel == Panel::Upstream {
            self.load_reviews(None);
        }
        if panel == Panel::Inbox {
            self.open_inbox();
        }
        if panel == Panel::Github {
            self.open_github();
        }
        if panel == Panel::Changes {
            self.review = None;
            self.inspect();
        }
        let id = match panel {
            Panel::Edit(..) => "edit",
            Panel::AddProfile | Panel::Project => "name",
            _ => "field",
        };
        tx.focus(id, false);
    }

    pub fn dismiss(&mut self, tx: &mut Tx) {
        if self.github_composing() {
            self.cancel_github();
            return;
        }
        if self.pending.history == RequestState::Active {
            self.pending.history = RequestState::Stale;
        }
        if matches!(self.panel, Some(Panel::Edit(..))) && self.history.take().is_some() {
            tx.focus("edit", false);
            return;
        }
        self.panel = if matches!(self.panel, Some(Panel::Quit | Panel::Discard)) {
            self.prior.take()
        } else {
            None
        };
        if self.panel.is_none() {
            self.focus_editor(tx);
        }
    }

    pub fn browse(&mut self, tx: &mut Tx) {
        let origin = self.panel;
        tx.open_folder(
            rune::FileDialogOptions::default(),
            move |s: &mut Self, result, _| {
                if s.panel != origin {
                    return;
                }
                match result {
                    Ok(Some(folder)) => s.field.replace_text(folder.to_string_lossy()),
                    Ok(None) => (),
                    Err(error) => s.note = Some(error.to_string()),
                }
            },
        );
    }

    pub fn submit(&mut self) {
        if self.pending.write || self.pending.quit || self.history.is_some() {
            return;
        }
        let value = self.field.text.trim().to_owned();
        match self.panel {
            Some(Panel::Changes) => self.write(Change::Worktree(
                self.active.target.project,
                value,
                self.folder().map(str::to_owned),
            )),
            Some(Panel::Project) => {
                let name = if self.name.text.trim().is_empty() {
                    Path::new(&value)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Project")
                } else {
                    &self.name.text
                };
                self.write(Change::Project(name.into(), vec![value]));
            }
            Some(Panel::Folder) => self.write(Change::Folder(self.active.target.project, value)),
            Some(Panel::Edit(id, version)) => {
                self.write(Change::Revise(id, version, Some(self.editing.text.clone())));
            }
            Some(Panel::AddProfile) => self.save_profile(),
            Some(panel @ (Panel::Catalog | Panel::Models | Panel::Find))
                if !self.pending.search =>
            {
                if panel == Panel::Models && self.variant.is_some() {
                    self.clear_variant();
                }
                if let Some(worker) = &self.worker {
                    use crate::worker::Search;
                    let mode = match panel {
                        Panel::Models => {
                            self.models = None;
                            Search::Models(self.active.target, self.active.provider.clone())
                        }
                        Panel::Find => Search::Threads,
                        _ => Search::Prompts,
                    };
                    match worker.search(value, mode) {
                        Ok(()) => self.pending.search = true,
                        Err(e) => self.note = Some(e.to_string()),
                    }
                }
            }
            Some(_) => (),
            None => self.send(),
        }
    }

    fn send(&mut self) {
        let prompt = &self.active.draft.text;
        if prompt.trim().is_empty() || self.busy() {
            return;
        }
        if self.jobs.len() >= 16 {
            self.note = Some("Stop a running agent before starting another.".into());
        } else if prompt.len() > 131_072 || prompt.contains('\0') {
            self.note = Some("Keep the prompt within 128 KiB and remove NUL characters.".into());
        } else {
            self.write(Change::Start(
                self.active.target,
                self.active.provider.clone(),
                prompt.clone(),
            ));
        }
    }

    pub fn panel_view(&self, panel: Panel) -> El {
        let c = self.data.colors;
        let (title, content) = match panel {
            Panel::Tree => ("Conversation branches", self.tree_view()),
            Panel::Upstream => ("Upstream reviews", self.upstream_view()),
            Panel::Inbox => (self.inbox_title(), self.inbox_view()),
            Panel::Github => ("GitHub", self.github_view()),
            Panel::Changes => ("Project changes", self.changes()),
            Panel::Find => ("Find threads", self.found_threads()),
            Panel::Catalog => ("Prompt catalog", self.catalog()),
            Panel::Providers => ("Providers", self.providers(false)),
            Panel::Delegate => ("Delegate to", self.providers(true)),
            Panel::AddProfile => (self.profile_title(), self.provider_form()),
            Panel::Folder => ("Project folders", self.form(panel)),
            Panel::Project => ("New project", self.form(panel)),
            Panel::Edit(id, ..) => match &self.history {
                Some(prior) => ("Earlier versions", self.history_view(prior)),
                None => ("Edit message", self.edit_form(panel, id)),
            },
            Panel::Models => ("Artificial Analysis", self.models()),
            Panel::Help => ("Keyboard shortcuts", self.help()),
            Panel::Quit => ("Close pBrainCode?", self.quit_view()),
            Panel::Discard => ("Close without saving?", self.quit_view()),
            Panel::Settings => ("Settings", self.preferences()),
            Panel::Navigation => ("Projects", self.projects()),
        };
        let header = row()
            .center_y()
            .child(
                text(title)
                    .font(TextStyle::new(22., 600.))
                    .color(c.text)
                    .grow(1.),
            )
            .child(small("close-panel", "Close", Icon::X, c, Action::Dismiss));
        col().grow(1.).min_h(0.).center_y().child(
            col()
                .max_w(780.)
                .w_full()
                .padding(26.)
                .gap(22.)
                .grow(1.)
                .min_h(0.)
                .child(header)
                .child(content),
        )
    }

    pub fn field(&self, hint: &str, name: bool) -> El {
        let c = self.data.colors;
        let edit = if name { &self.name } else { &self.field };
        let input = text_input(edit, BODY)
            .key(if name { "name" } else { "field" })
            .single_line()
            .label(hint)
            .placeholder(hint, c.muted)
            .color(c.text)
            .w_full()
            .on_edit(move |s: &mut Self| if name { &mut s.name } else { &mut s.field })
            .on_submit(move |s: &mut Self, tx| {
                if name && s.panel == Some(Panel::Models) {
                    s.act(Action::SetModel, tx);
                } else if name {
                    tx.focus("field", false);
                } else if s.panel == Some(Panel::AddProfile) {
                    tx.focus("edit", false);
                } else {
                    s.submit();
                }
            });
        row()
            .grow(1.)
            .min_w(0.)
            .shrink()
            .center_y()
            .px(14.)
            .h(44.)
            .radius(8.)
            .fill(c.surface)
            .border(1., if edit.focused { c.signal } else { c.line })
            .child(input)
    }

    fn folder_row(&self, key: &str, path: Option<&str>) -> El {
        let c = self.data.colors;
        let selected =
            self.folder() == path || (self.folder().is_none() && self.working_folder() == path);
        let label = path.unwrap_or("All project folders");
        let color = if selected { c.signal } else { c.muted };
        let mut item = button(key, label, c, Action::Scope(path.map(str::to_owned)))
            .h(42.)
            .help(label)
            .child(Icon::Folder.draw(17., color))
            .child(
                text(label)
                    .font(CODE)
                    .color(c.text)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            );
        if selected {
            item = item
                .fill(color.alpha(0.09))
                .child(text("In use").font(CAPTION).color(color));
        }
        item
    }

    fn form(&self, panel: Panel) -> El {
        let c = self.data.colors;
        let mut fields = scroll("form").gap(14.);
        if panel == Panel::Project {
            fields = fields.child(row().child(self.field("Name", true)));
        }
        if panel == Panel::Folder
            && let Some(project) = self.project()
        {
            if project.roots.len() > 1 {
                fields = fields.child(self.folder_row("scope-all", None));
            }
            for (i, path) in project.roots.iter().enumerate().take(32) {
                fields = fields.child(self.folder_row(&format!("scope-{i}"), Some(path)));
            }
        }
        fields = fields.child(
            row()
                .center_y()
                .gap(12.)
                .child(self.field("Path to an existing folder", false))
                .child(named("browse", "Browse", Icon::Folder, c, Action::Browse)),
        );
        let label = match panel {
            Panel::Project => "Create project",
            _ => "Add folder",
        };
        self.form_actions(fields, label)
    }

    fn form_actions(&self, fields: El, label: &'static str) -> El {
        let c = self.data.colors;
        fields.child(
            row()
                .justify_end()
                .gap(10.)
                .child(
                    button("cancel", "Cancel", c, Action::Dismiss)
                        .child(text("Cancel").font(LABEL).color(c.muted)),
                )
                .child(primary("save", label, c, Action::Submit)),
        )
    }

    fn edit_form(&self, panel: Panel, id: i64) -> El {
        let c = self.data.colors;
        let mut fields = scroll("form").gap(12.).child(self.editor(panel)).child(
            text("Save here to update future context. A branch keeps the original conversation and shares its files. Only resend or regenerate runs the agent.")
                .font(LABEL)
                .color(c.muted)
                .wrap_anywhere()
                .w_full(),
        );
        if self.message_by_id(id).is_some_and(|m| m.edited) {
            fields = fields.child(named(
                "history",
                "Earlier versions",
                Icon::Back,
                c,
                Action::History(1),
            ));
        }
        self.form_actions(fields.child(self.branch_actions(id)), "Save edit")
    }

    pub fn accept_history(
        &mut self,
        id: i64,
        version: i64,
        result: Result<omarchycode::Revision, String>,
    ) {
        if std::mem::take(&mut self.pending.history) == RequestState::Active
            && self.panel == Some(Panel::Edit(id, version))
        {
            match result {
                Ok(previous) => self.history = Some(previous),
                Err(error) => self.note = Some(error),
            }
        }
    }

    pub fn history_at(&mut self, depth: u32) {
        if self.pending.history == RequestState::Idle
            && let Some(Panel::Edit(id, version)) = self.panel
            && let Some(worker) = &self.worker
        {
            match worker.history(id, version, depth) {
                Ok(()) => self.pending.history = RequestState::Active,
                Err(error) => self.note = Some(error.to_string()),
            }
        }
    }

    fn history_view(&self, prior: &omarchycode::Revision) -> El {
        let c = self.data.colors;
        let depth = prior.depth;
        let number = prior.total.saturating_sub(depth).saturating_add(1);
        let mut bar = row().center_y().gap(8.).w_full().child(
            text(format!("Version {number} of {}", prior.total))
                .font(LABEL)
                .color(c.muted)
                .grow(1.),
        );
        if depth < prior.total {
            bar = bar.child(
                button(
                    "older",
                    "Older",
                    c,
                    Action::History(depth.saturating_add(1)),
                )
                .child(text("Older").font(LABEL).color(c.text)),
            );
        }
        if depth > 1 {
            bar = bar.child(
                button(
                    "newer",
                    "Newer",
                    c,
                    Action::History(depth.saturating_sub(1)),
                )
                .child(text("Newer").font(LABEL).color(c.text)),
            );
        }
        col()
            .grow(1.)
            .min_h(0.)
            .gap(12.)
            .child(bar)
            .child(
                scroll(format!("history-{depth}")).child(
                    text(prior.body.clone())
                        .font(BODY)
                        .color(c.text)
                        .wrap_anywhere()
                        .w_full(),
                ),
            )
            .child(row().justify_end().child(named(
                "return-edit",
                "Back to edit",
                Icon::Back,
                c,
                Action::Dismiss,
            )))
    }

    pub fn editor(&self, panel: Panel) -> El {
        let c = self.data.colors;
        let placeholder = if panel == Panel::Inbox {
            "Steps to reproduce, expected behavior and evidence of the cause"
        } else if panel == Panel::AddProfile {
            "One argument per line. Prompts arrive on standard input."
        } else {
            "Message"
        };
        let edit = text_input(&self.editing, BODY)
            .key("edit")
            .w_full()
            .color(c.text)
            .placeholder(placeholder, c.muted)
            .wrap_anywhere()
            .on_edit(|s: &mut Self| &mut s.editing)
            .on_input_key(|s: &mut Self, ev, _| {
                if ev.key == Key::Enter && ev.mods.cmd {
                    s.submit();
                    true
                } else {
                    false
                }
            });
        scroll("editor")
            .h(if matches!(panel, Panel::AddProfile | Panel::Inbox) {
                105.
            } else {
                230.
            })
            .grow(0.)
            .padding(12.)
            .fill(c.surface)
            .radius(10.)
            .border(1., c.line)
            .child(edit)
    }
    fn preferences(&self) -> El {
        let c = self.data.colors;
        let selected = &self.data.settings;
        let mut themes = row().gap(8.);
        for (value, label) in [
            ("system", "System"),
            ("dark", "Dark"),
            ("black", "Pure black"),
            ("light", "Light"),
        ] {
            let setting = omarchycode::Settings {
                theme: value.into(),
                ..selected.clone()
            };
            let mut choice = button(
                format!("theme-{value}"),
                label,
                c,
                Action::Preferences(setting),
            );
            if selected.theme == value {
                choice = choice.fill(c.tint);
            }
            themes = themes.child(choice.child(text(label).font(LABEL).color(c.text)));
        }
        let mut content = scroll("settings")
            .gap(10.)
            .child(text("Appearance").font(TITLE).color(c.text))
            .child(themes)
            .child(el().h(8.))
            .child(text("Default provider").font(TITLE).color(c.text));
        let current = self.data.default_provider();
        for provider in self.data.overview.providers.iter().take(64) {
            let name = provider.name.clone();
            let setting = omarchycode::Settings {
                provider: Some(name.clone()),
                ..selected.clone()
            };
            let mut choice = button(
                format!("default-{name}"),
                name.clone(),
                c,
                Action::Preferences(setting),
            )
            .h(40.);
            if name == current {
                choice = choice.fill(c.tint);
            }
            content = content.child(choice.child(text(name).font(LABEL).color(c.text)));
        }
        self.manage_profiles(content)
    }

    fn context_choice(&self) -> El {
        let c = self.data.colors;
        let mut choices = row().gap(8.);
        for (value, label) in [(false, "Recent context"), (true, "Task only")] {
            let item = button(
                format!("context-{value}"),
                label,
                c,
                Action::TaskOnly(value),
            );
            let item = if value == self.task_only {
                item.fill(c.tint)
            } else {
                item
            };
            choices = choices.child(item.child(text(label).font(LABEL).color(
                if value == self.task_only {
                    c.signal
                } else {
                    c.muted
                },
            )));
        }
        choices
    }

    fn providers(&self, delegate: bool) -> El {
        let c = self.data.colors;
        let mut list = scroll("providers").gap(9.);
        if delegate {
            list = list
                .child(self.context_choice())
                .child(self.field("New worktree branch, or leave empty to share files", false));
        }
        let active = self.active.target.thread.is_some() && !delegate;
        if active {
            list=list.child(text("This thread keeps its provider. Delegate to create a linked thread with another.").font(BODY).color(c.muted).wrap());
        }
        for provider in self.data.overview.providers.iter().take(64) {
            let name = provider.name.clone();
            let mut item = col()
                .padding(12.)
                .gap(6.)
                .radius(8.)
                .key(format!("choose-{name}"));
            if name == self.active.provider && !delegate {
                item = item.fill(c.tint);
            }
            if !active {
                item = item
                    .role("button")
                    .label(name.clone())
                    .focusable(true)
                    .hover(c.text.alpha(0.07))
                    .press(c.tint)
                    .on_press(move |s: &mut Self, tx: &mut Tx| {
                        s.act(Action::Choose(name.clone()), tx);
                    });
            }
            item = item
                .child(text(provider.name.clone()).font(TITLE).color(c.text))
                .child(
                    text(
                        provider
                            .usage
                            .clone()
                            .unwrap_or_else(|| provider.usage_status.clone()),
                    )
                    .font(LABEL)
                    .color(c.muted)
                    .wrap(),
                );
            if let Some(reset) = &provider.reset {
                item = item.child(text(reset.clone()).font(LABEL).color(c.muted).wrap());
            }
            list = list.child(item);
        }
        list.child(named(
            "add",
            "Add provider",
            Icon::Add,
            c,
            Action::Show(Panel::AddProfile),
        ))
    }

    pub(super) fn search(&self, hint: &str) -> El {
        let label = if self.pending.search {
            "Searching…"
        } else {
            "Search"
        };
        row()
            .center_y()
            .gap(10.)
            .child(self.field(hint, false))
            .child(primary("search", label, self.data.colors, Action::Submit))
    }

    fn found_threads(&self) -> El {
        let c = self.data.colors;
        let mut list = scroll("thread-results").gap(4.);
        if let Some(ids) = &self.found {
            if ids.is_empty() {
                list = list.child(
                    text("No matches. Try a shorter phrase.")
                        .font(BODY)
                        .color(c.muted),
                );
            }
            for id in ids.iter().take(500) {
                if let Some(t) = self.thread(*id) {
                    list = list.child(self.thread_item(t));
                }
            }
        } else {
            for t in self.data.overview.threads.iter().take(30) {
                list = list.child(self.thread_item(t));
            }
        }
        col()
            .grow(1.)
            .gap(14.)
            .min_h(0.)
            .child(self.search("Project, provider, title or message"))
            .child(list)
    }

    fn catalog(&self) -> El {
        let c = self.data.colors;
        let items = self.matches.as_ref().unwrap_or(&self.data.overview.prompts);
        let mut list = scroll("catalog").gap(5.);
        if items.is_empty() {
            let hint = if self.matches.is_some() {
                "No matches. Try a shorter phrase."
            } else {
                "Sent prompts appear here. Select one to insert it into a draft."
            };
            list = list.child(text(hint).font(BODY).color(c.muted).wrap());
        }
        for (index, prompt) in items.iter().take(500).enumerate() {
            let value: String = prompt.chars().take(150).collect();
            let item = button(
                format!("reuse-{index}"),
                value.clone(),
                c,
                Action::Reuse(index),
            )
            .h(44.)
            .child(Icon::Prompt.draw(17., c.muted))
            .child(text(value).font(LABEL).color(c.text).shrink().truncate());
            list = list.child(item);
        }
        col()
            .grow(1.)
            .gap(14.)
            .min_h(0.)
            .child(self.search("Search all prompts"))
            .child(list)
    }

    pub fn inspect(&mut self) {
        if self.pending.review.is_none()
            && let Some(worker) = &self.worker
        {
            match worker.review(self.active.target.project, self.folder().map(str::to_owned)) {
                Ok(()) => self.pending.review = Some(self.active.target.project),
                Err(e) => self.note = Some(e.to_string()),
            }
        }
    }

    fn patch(&self) -> El {
        let c = self.data.colors;
        let value = self.review.as_deref().unwrap_or("Reading changes…");
        let mut diff = scroll("git-diff").gap(1.);
        for line in value.lines().take(2000) {
            let color = match line.chars().next() {
                Some('+') => c.signal,
                Some('-') => c.error,
                Some('@') => c.muted,
                _ => c.text,
            };
            diff = diff.child(
                text(line.to_owned())
                    .font(CODE)
                    .color(color)
                    .wrap_anywhere()
                    .selectable(true),
            );
        }
        if value.lines().nth(2000).is_some() {
            diff = diff.child(
                text("Showing 2,000 lines. Open the terminal for more.")
                    .font(LABEL)
                    .color(c.muted),
            );
        }
        diff
    }

    fn changes(&self) -> El {
        use crate::worker::App;
        let c = self.data.colors;
        col()
            .grow(1.)
            .min_h(0.)
            .gap(12.)
            .child(
                row()
                    .gap(8.)
                    .center_y()
                    .child(small(
                        "inspect",
                        "Refresh changes",
                        Icon::Refresh,
                        c,
                        Action::Inspect,
                    ))
                    .child(named(
                        "term",
                        "Terminal",
                        Icon::Terminal,
                        c,
                        Action::Launch(App::Terminal),
                    ))
                    .child(named(
                        "t3",
                        "Open in T3",
                        Icon::Folder,
                        c,
                        Action::Launch(App::T3),
                    )),
            )
            .child(self.patch())
            .child(
                text(self.working_folder().map_or_else(||"Choose a working folder in Project folders to open a terminal or create a worktree.".into(),
                |path|format!("Create a worktree from HEAD in {path}")))
                    .color(c.muted)
                    .font(LABEL)
                    .wrap(),
            )
            .child(
                row()
                    .gap(8.)
                    .center_y()
                    .child(self.field("New branch", false))
                    .child(primary("checkout", "Create worktree", c, Action::Submit)),
            )
    }

    fn help(&self) -> El {
        let c = self.data.colors;
        let mut list = scroll("keys").gap(16.);
        for (label, key) in [
            ("New thread", "Ctrl N"),
            ("Split pane", "Ctrl T"),
            ("Focus pane", "Ctrl 1 to 4"),
            ("Maximize or restore", "Ctrl M"),
            ("Close pane", "Ctrl W"),
            ("Move column divider", "Ctrl [ or ]"),
            ("Move row divider", "Ctrl - or ="),
            ("Equalize panes", "Ctrl 0"),
            ("Changes and worktrees", "Ctrl G"),
            ("GitHub", "Ctrl J"),
            ("Crash reports", "Ctrl U"),
            ("Upstream reviews", "Ctrl I"),
            ("Find threads", "Ctrl F"),
            ("Prompt catalog", "Ctrl K"),
            ("Project knowledge", "/brain help"),
            ("New project", "Ctrl O"),
            ("Delegate current thread", "Ctrl D"),
            ("Toggle sidebar", "Ctrl B"),
            ("Settings", "Ctrl ,"),
            ("Reload workspace", "Ctrl R"),
            ("Send", "Enter"),
            ("New line", "Shift Enter"),
            ("Save edit", "Ctrl Enter"),
            ("Dismiss", "Esc"),
            ("Keyboard shortcuts", "F1"),
            ("Quit", "Ctrl Q"),
        ] {
            let key = if cfg!(target_os = "macos") {
                key.replace("Ctrl", "Cmd")
            } else {
                key.to_owned()
            };
            list = list.child(
                row()
                    .center_y()
                    .child(text(label).font(BODY).color(c.text).grow(1.))
                    .child(text(key).font(CAPTION.mono()).color(c.muted)),
            );
        }
        list
    }

    fn quit_view(&self) -> El {
        let warning = if self.panel == Some(Panel::Discard) {
            "Your drafts and layout could not be saved. Closing now loses the latest changes and stops agents in this window."
        } else {
            "Closing stops agents in this window and discards open form edits. Prompt drafts are saved locally."
        };
        let c = self.data.colors;
        col()
            .gap(20.)
            .child(text(warning).font(BODY).color(c.muted).wrap())
            .child(
                row()
                    .gap(12.)
                    .child(
                        button("cancel", "Keep working", c, Action::Dismiss)
                            .child(text("Keep working").font(LABEL).color(c.text)),
                    )
                    .child(primary("quit", "Close window", c, Action::ConfirmQuit)),
            )
    }
}
