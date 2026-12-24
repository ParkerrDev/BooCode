use crate::{
    Action, Change, Panel, RequestState, Studio,
    controls::{BODY, CAPTION, CODE, Icon, LABEL, button, named, primary, scroll, small},
};
use rune::{El, Key, TextEdit, TextStyle, Tx, col, row, text, text_input};

/// Keeps a dialog's actions in view while its fields scroll above them.
pub fn with_footer(fields: El, actions: El) -> El {
    col()
        .grow(1.)
        .min_h(0.)
        .gap(12.)
        .child(fields)
        .child(actions)
}

impl Studio {
    pub fn form_open(&self) -> bool {
        self.github_composing()
            || matches!(
                self.panel,
                Some(
                    Panel::Edit(..)
                        | Panel::Queued(_)
                        | Panel::Inbox
                        | Panel::AddProfile
                        | Panel::Project
                        | Panel::Manage
                        | Panel::Folder
                        | Panel::Recovery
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
        // Only a workspace with no account to suggest from goes to the full list.
        let panel = if panel == Panel::Presets && self.presets().is_empty() {
            Panel::Picker
        } else {
            panel
        };
        if let Panel::Edit(id, version) = panel {
            let Some(message) = self.message_by_id(id).filter(|m| m.version == version) else {
                return;
            };
            self.editing = TextEdit::new(message.body.clone());
        } else if panel == Panel::AddProfile {
            self.profile_form = crate::profiles::Form::default();
            self.profile_form.from_settings = self.panel == Some(Panel::Settings);
            self.editing.clear();
        }
        if self.panel == Some(Panel::Refine) && panel != Panel::Refine {
            self.leave_refine();
        }
        self.close_menus();
        self.accounts.reset();
        self.task_only = false;
        self.source = crate::projects::Source::Local;
        self.remote_url.clear();
        self.field.clear();
        self.name.clear();
        self.reset_search();
        self.history = None;
        self.library_ui.page_mode = false;
        self.experiments.open = false;
        self.panel = Some(panel);
        self.prepare_panel(panel, tx);
        if panel == Panel::Models {
            self.selector.plans.hide();
            self.selector.sources.reset();
            self.selector.index.close();
            self.load_shown(tx);
        }
    }
    /// Settings reads what its open page shows, as choosing the page would.
    fn prepare_settings(&mut self) {
        self.read_page_data();
        if self.selector.available.is_empty() {
            self.read_catalog();
        }
        self.settings_filter.clear();
        self.system_colors = crate::theme::Colors::current("system");
    }

    fn prepare_panel(&mut self, panel: Panel, tx: &mut Tx) {
        if matches!(panel, Panel::Catalog | Panel::Stash) {
            self.draft_input(crate::drafts::Input::Load(0), tx);
            self.read_habits();
        }
        if panel == Panel::Import {
            self.discover_imports();
        }
        if panel == Panel::Project {
            self.prepare_project();
        }
        if panel == Panel::Picker {
            self.open_picker(tx);
        }
        if panel == Panel::Fallback {
            self.load_scores();
        }
        if panel == Panel::Presets {
            self.open_presets();
        }
        self.devices.confirm = None;
        self.devices.scan.code = None;
        if panel == Panel::Help {
            self.open_palette(tx);
        }
        if panel == Panel::Settings {
            self.prepare_settings();
        }
        if panel == Panel::AddProfile {
            self.settings_filter.clear();
            self.section = crate::settings::Page::Providers;
        }
        self.read_panel(panel);
        let id = match panel {
            Panel::Picker => "picker-filter",
            Panel::Help => "palette-filter",
            Panel::Presets => "preset-track",
            Panel::Edit(..) | Panel::Queued(_) => "edit",
            Panel::AddProfile => "name",
            Panel::Project => self.project_focus(),
            Panel::Tasks => "tasks-find",
            Panel::Talk => "talk-field",
            Panel::Market => "market-find",
            Panel::Typed => "typed-find",
            Panel::Refine => "refined",
            _ => "field",
        };
        tx.focus(id, false);
    }

    /// Starts what a panel reads from outside when it opens.
    fn read_panel(&mut self, panel: Panel) {
        if panel == Panel::Tree {
            self.tree = crate::branches::Tree::default();
            self.load_tree(0);
        }
        if panel == Panel::Actions {
            self.load_actions();
        }
        if panel == Panel::Skills {
            self.load_skills();
        }
        if panel == Panel::Inbox {
            self.open_inbox();
        }
        if panel == Panel::Github {
            self.open_github();
        }
        if panel == Panel::Pulls {
            self.open_forge(omarchycode::github::forge::Kind::Pull);
        }
        if panel == Panel::Issues {
            self.open_forge(omarchycode::github::forge::Kind::Issue);
        }
        match panel {
            Panel::Storage => self.open_storage(),
            Panel::Talk => self.open_talk(),
            Panel::Market => self.open_market(),
            Panel::Typed => self.open_typed(),
            _ => (),
        }
        if panel == Panel::Changes {
            self.review = None;
            self.inspect();
        }
    }

    pub fn dismiss(&mut self, tx: &mut Tx) {
        if self.close_menus() || self.shrink_first(tx) {
            return;
        }
        if matches!(self.panel, Some(Panel::Queued(_))) {
            self.editing.clear();
        }
        if matches!(self.panel, Some(Panel::Catalog | Panel::Stash)) && self.editing_draft() {
            return self.cancel_draft_edit(tx);
        }
        if self.back_out_of_presets(tx) || self.back_out_of_forge() || self.back_out_of_market() {
            return;
        }
        if self.panel == Some(Panel::Refine) {
            self.leave_refine();
        }
        if self.panel == Some(Panel::Skills) {
            self.leave_skills(tx);
            return;
        }
        if self.panel == Some(Panel::Actions) && self.experiments.open {
            self.experiments.open = false;
            tx.focus("experiments", false);
            return;
        }
        if self.panel == Some(Panel::Recovery) {
            return self.back_files(tx);
        }
        self.devices.scan.code = None;
        self.accounts.reset();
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
        if self.panel == Some(Panel::Welcome)
            && let Err(error) = self.save_workspace()
        {
            self.note = Some(format!("Could not save setup. {error}"));
        }
        self.panel = if matches!(
            self.panel,
            Some(Panel::Quit | Panel::Discard | Panel::Update)
        ) {
            self.prior.take()
        } else if self.panel == Some(Panel::AddProfile) && self.profile_form.from_settings {
            Some(Panel::Settings)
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
            Some(Panel::Github) => self.apply_view(),
            Some(Panel::Changes) => self.write(Change::Worktree(
                self.active.target.project,
                value,
                self.folder().map(str::to_owned),
            )),
            Some(Panel::Project) => self.submit_project(&value),
            Some(Panel::Folder) => self.write(Change::Folder(self.active.target.project, value)),
            Some(Panel::Edit(id, version)) => {
                self.write(Change::Revise(id, version, Some(self.editing.text.clone())));
            }
            Some(Panel::AddProfile) => self.save_profile(),
            Some(_) => (),
            None => {
                if !self.send_to_action() {
                    self.send();
                }
            }
        }
    }

    fn send(&mut self) {
        let mut prompt = match self.active.composed() {
            Ok(prompt) => prompt,
            Err(e) => {
                self.note = Some(e.to_string());
                return;
            }
        };
        if !self.active.files.is_empty() || !self.active.quotes.is_empty() {
            if self.active.organizing() || omarchycode::local_prompt(&self.active.draft.text) {
                self.note =
                    Some("Remove attachments and quotes before running this command.".into());
                return;
            }
            if prompt.trim().is_empty() {
                prompt = "Review the attached files.".into();
            }
        }
        if prompt.trim().is_empty() {
            return;
        }
        let mut input = crate::worker::Submission::new(&self.active, prompt);
        if !input.files.is_empty()
            && input.quotes.is_empty()
            && self.active.draft.text.trim().is_empty()
        {
            input.empty_draft = Some(self.active.draft.text.clone());
        }
        if let Err(error) = omarchycode::validate_body(&input.prompt) {
            self.note = Some(error.to_string());
        } else if self.busy() {
            self.queue_followup(input);
        } else if self.jobs.len() >= 16 {
            self.note = Some("Stop a running agent before starting another.".into());
        } else {
            self.write(self.send_change(input));
        }
    }

    pub fn panel_view(&self, panel: Panel, width: f32, frame: crate::frame::Frame) -> El {
        let (title, content) = match panel {
            Panel::Import => ("Import history", self.imports()),
            Panel::Manage => ("Change folder", self.manage_project()),
            Panel::Organize => ("Organize threads", self.organize_view()),
            Panel::Combine => ("Merge conversations", self.combine_view()),
            Panel::Welcome => return self.onboarding(),
            Panel::Actions | Panel::Skills => return self.actions_view(width, frame),
            Panel::Tree => ("Conversation history", self.tree_view()),
            Panel::Recovery => ("File history", self.recovery_view()),
            Panel::Tasks => {
                return self.titled(panel, &self.tasks_title(), self.tasks_page(), frame);
            }
            Panel::Storage => ("Storage", self.storage_page()),
            Panel::Talk => ("Agents' chat", self.talk_page()),
            Panel::Market => ("Marketplace", self.market_page()),
            Panel::Typed => return self.typed_view(),
            Panel::Refine => return self.refine_view(),
            Panel::Inbox => (self.inbox_title(), self.inbox_view()),
            Panel::Github => ("GitHub", self.github_view()),
            Panel::Pulls | Panel::Issues => return self.forge_view(width, frame),
            Panel::Changes => ("Project changes", self.changes()),
            Panel::Catalog | Panel::Stash if self.editing_draft() => {
                ("Edit saved prompt", self.draft_editor())
            }
            Panel::Stash => return self.stash_board(),
            Panel::Catalog if self.popup(panel) => return self.catalog_menu(),
            Panel::Catalog => ("Prompt catalog", self.catalog()),
            Panel::Picker | Panel::Presets | Panel::Fallback | Panel::Access => {
                return self.choice_panel(panel, (width, 420.));
            }
            Panel::Providers => ("Providers", self.providers(false)),
            Panel::Delegate => ("Delegate to", self.providers(true)),
            Panel::AddProfile => (self.profile_title(), self.provider_form()),
            Panel::Folder => ("Project folders", self.form(panel)),
            Panel::Project => ("New project", self.project_form()),
            Panel::Queued(edit) => ("Edit queued message", self.queued_editor(edit)),
            Panel::Edit(id, ..) => match &self.history {
                Some(prior) => ("Earlier versions", self.history_view(prior)),
                None => ("Edit message", self.edit_form(panel, id)),
            },
            Panel::Models => return self.scores_panel(frame),
            Panel::Help => return self.palette_view(),
            Panel::Quit => ("Close BooCode?", self.quit_view()),
            Panel::Update => ("Update ready to install", self.update_question()),
            Panel::Discard => ("Close without saving?", self.quit_view()),
            Panel::Settings => return self.settings_view(width, frame),
            Panel::Navigation => (
                "Projects",
                rune::col()
                    .grow(1.)
                    .min_h(0.)
                    .gap(8.)
                    .child(self.thread_search_box())
                    .child(self.projects()),
            ),
        };
        self.titled(panel, title, content, frame)
    }

    /// A panel under its name and the button that closes it.
    fn titled(&self, panel: Panel, title: &str, content: El, frame: crate::frame::Frame) -> El {
        let c = self.data.colors;
        let compact = self.popup(panel);
        let (size, weight) = if compact { (16., 550.) } else { (22., 600.) };
        let header = frame
            .band(row())
            .pr(frame.trailing)
            .center_y()
            .child(
                text(title.to_owned())
                    .font(TextStyle::new(size, weight))
                    .color(c.text)
                    .grow(1.),
            )
            .child(small("close-panel", "Close", Icon::X, c, Action::Dismiss));
        col().grow(1.).min_h(0.).center_y().child(
            col()
                .max_w(780.)
                .w_full()
                .padding(if compact { 16. } else { 26. })
                .gap(if compact { 12. } else { 22. })
                .grow(1.)
                .min_h(0.)
                .child(header)
                .child(content),
        )
    }

    /// A panel that opens from the composer's model controls.
    pub(crate) fn choice_panel(&self, panel: Panel, (width, height): (f32, f32)) -> El {
        match panel {
            Panel::Presets => self.preset_panel(width),
            Panel::Fallback => self.fallback_panel(width),
            Panel::Access => self.access_panel(width),
            _ => self.picker(width, height),
        }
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
                if name && s.panel == Some(Panel::Settings) {
                    s.create_account();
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
            .radius(c.round(8.))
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
        self.form_actions(fields, None, "Add folder")
    }

    /// Fields scroll; the actions stay in view below them. `more` holds
    /// secondary actions, placed left of Cancel and the primary action.
    fn form_actions(&self, fields: El, more: Option<El>, label: &'static str) -> El {
        let c = self.data.colors;
        let mut actions = row().center_y().gap(10.);
        actions = match more {
            Some(extra) => actions.child(extra.grow(1.).min_w(0.).shrink()),
            None => actions.justify_end(),
        };
        with_footer(
            fields,
            actions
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
        self.form_actions(fields, Some(self.branch_actions(id)), "Save edit")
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
            .label(placeholder)
            .w_full()
            .color(c.text)
            .placeholder(placeholder, c.muted)
            .wrap_anywhere()
            .on_edit(|s: &mut Self| &mut s.editing)
            .on_input_key(move |s: &mut Self, ev, tx| {
                if ev.key == Key::Enter && ev.mods.cmd {
                    if let Panel::Queued(edit) = panel {
                        s.save_queued_edit(edit, tx);
                    } else {
                        s.submit();
                    }
                    true
                } else {
                    false
                }
            });
        let height = if matches!(panel, Panel::AddProfile | Panel::Inbox) {
            105.
        } else {
            230.
        };
        scroll("editor")
            .h(height)
            .min_h(height)
            .grow(0.)
            .padding(12.)
            .fill(c.surface)
            .radius(c.soft(10.))
            .border(1., c.line)
            .child(edit)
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
            list = list
                .child(
                    text("This conversation uses a fixed provider.")
                        .font(BODY)
                        .color(c.muted)
                        .wrap(),
                )
                .child(named(
                    "pick-model",
                    "Change model",
                    Icon::Models,
                    c,
                    Action::Show(Panel::Models),
                ));
            if self.space() {
                list = list.child(named(
                    "delegate-provider",
                    "Delegate to another provider",
                    Icon::People,
                    c,
                    Action::Show(Panel::Delegate),
                ));
            }
        }
        for provider in self.data.overview.providers.iter().take(64) {
            let item = self.provider_choice(provider, active, delegate);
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

    fn provider_choice(
        &self,
        provider: &omarchycode::Provider,
        active: bool,
        delegate: bool,
    ) -> El {
        let c = self.data.colors;
        let name = provider.name.clone();
        let mut item = col()
            .padding(12.)
            .gap(6.)
            .radius(c.soft(8.))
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
        let selected = provider.name == self.active.provider && !delegate;
        item.child(self.provider_summary(provider, selected))
    }

    pub fn inspect(&mut self) {
        if self.pending.review.is_none()
            && let Some(worker) = &self.worker
        {
            match worker.review(
                self.active.target.project,
                self.folder().map(str::to_owned),
                self.options.now.hide_whitespace,
            ) {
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
            let line = text(line.to_owned())
                .font(self.code_style())
                .color(color)
                .selectable(true);
            diff = diff.child(if self.options.now.wrap {
                line.wrap_anywhere()
            } else {
                line
            });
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
                row().flex_wrap()
                    .gap(8.)
                    .center_y()
                    .child(self.history_link())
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

impl Studio {}
