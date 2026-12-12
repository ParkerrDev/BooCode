mod branches;
mod check;
mod controls;
mod github;
mod grid;
mod identity;
mod inbox;
mod inspector;
mod layout;
mod meters;
mod models;
mod panels;
mod picker;
mod profiles;
mod reading;
mod samples;
mod session;
mod settings;
mod sidebar;
mod upstream;
use layout::{Pane, PaneAction};
#[cfg(test)]
mod tests;
mod theme;
mod view;
mod worker;

use omarchycode::{Project, Snapshot, Store, Thread};
use rune::{App, AppSpec, Chrome, Key, KeyEvent, TextEdit, Tx, Waker};
use std::collections::BTreeMap;
use worker::{Change, Data, Done, Event, Job, Worker};

use omarchycode::Target;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Panel {
    Catalog,
    Find,
    Providers,
    Picker,
    AddProfile,
    Settings,
    Navigation,
    Delegate,
    Project,
    Folder,
    Models,
    Changes,
    Github,
    Inbox,
    Upstream,
    Tree,
    Help,
    Edit(i64, i64),
    Quit,
    Discard,
}

#[derive(Clone)]
enum Action {
    Show(Panel),
    Github(github::Action),
    Inbox(inbox::Action),
    Dismiss,
    ToggleSidebar,
    Fold(i64),
    Section(settings::Page),
    Display(settings::Display),
    Inspector,
    New,
    ReadPage(i64, Option<i64>),
    Select(Target),
    Split,
    Focus(u8),
    Close(u8),
    InPane(u8, PaneAction),
    TaskOnly(bool),
    Collect(i64, i64, i64, i64),
    Choose(String),
    Fill(String),
    Reuse(usize),
    Submit,
    Undo(i64, i64),
    Redo(i64, i64),
    Fork(bool),
    TreePage(i64),
    History(u32),
    Copy(i64),
    CopyModels,
    PickVariant(usize),
    SetModel,
    RecentModel(String),
    EditProfile(String),
    TestProfile,
    Enabled(String, bool),
    Inspect,
    Launch(worker::App),
    Scope(Option<String>),
    Clear,
    Decide(i64, String, bool),
    Quit,
    ConfirmQuit,
    Refresh,
    Preferences(omarchycode::Settings),
    Browse,
}

struct Studio {
    store: Option<Store>,
    worker: Option<Worker>,
    data: Data,
    active: Pane,
    others: BTreeMap<u8, Pane>,
    expanded: bool,
    session: Option<session::Session>,
    splits: grid::Splits,
    drafts: Vec<Pane>,
    tree: Vec<omarchycode::Branch>,
    editing: TextEdit,
    jobs: BTreeMap<i64, Job>,
    reports: BTreeMap<i64, String>,
    panel: Option<Panel>,
    field: TextEdit,
    name: TextEdit,
    profile_form: profiles::Form,
    models: Option<omarchycode::Comparison>,
    variant: Option<usize>,
    review: Option<String>,
    task_only: bool,
    github: github::Browser,
    inbox: inbox::Inbox,
    upstream: upstream::Browser,
    matches: Option<Vec<String>>,
    found: Option<Vec<i64>>,
    history: Option<omarchycode::Revision>,
    prior: Option<Panel>,
    note: Option<String>,
    sidebar: bool,
    reviewed: Option<(i64, Option<String>)>,
    display: settings::Display,
    collapsed: std::collections::BTreeSet<i64>,
    section: settings::Page,
    settings_filter: TextEdit,
    system_colors: theme::Colors,
    pending: Pending,
    reading: BTreeMap<i64, reading::Reading>,
}

#[derive(Default, PartialEq)]
enum RequestState {
    #[default]
    Idle,
    Active,
    Stale,
}

#[derive(Default)]
struct Pending {
    read: RequestState,
    layout: RequestState,
    write: bool,
    search: bool,
    history: RequestState,
    review: Option<i64>,
    quit: bool,
}

fn main() -> anyhow::Result<()> {
    omarchycode::incidents::watch_panics("desktop");
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-ui")) {
        return check::check_ui();
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-render")) {
        let destination = std::env::args_os().nth(2).map(std::path::PathBuf::from);
        return check::render(destination.as_deref());
    }
    rune::set_app_id("omarchycode");
    let spec = AppSpec {
        min_size: Some((540., 420.)),
        setup: Some(Studio::setup),
        poll: Some(Studio::poll),
        on_key: Some(Studio::key),
        families: ("Inter", "ui-monospace"),
        ..AppSpec::new("pBrainCode", (1220., 790.), Studio::init, Studio::view)
    };
    App::new(spec)
        .chrome(Chrome {
            full_size_content: false,
            ..Chrome::default()
        })
        .on_close_request(|s, tx| {
            s.quit(tx);
            rune::CloseResponse::Defer
        })
        .on_quit_request(|s, tx| {
            s.quit(tx);
            rune::QuitResponse::Defer
        })
        .on_close(Studio::shutdown)
        .on_quit(Studio::shutdown)
        .run();
    Ok(())
}

impl Studio {
    fn init() -> Self {
        let initial = std::env::var("OMARCHYCODE_DRAFT").unwrap_or_default();
        let store = Store::open();
        if let Ok(s) = &store {
            s.monitor_actions();
        }
        let mut app = Self::open(store, initial);
        if std::env::var_os("PBRAINCODE_UPSTREAM").is_some() {
            app.panel = Some(Panel::Upstream);
        } else if let Ok(id) = std::env::var("PBRAINCODE_INBOX") {
            app.panel = Some(Panel::Inbox);
            app.inbox.launch = id.parse().ok();
        }
        app
    }

    fn open(store: omarchycode::Result<Store>, initial: String) -> Self {
        let (store, data, note) = match store.and_then(|s| Ok((Data::read(&s, &[])?, s))) {
            Ok((data, store)) => (Some(store), data, None),
            Err(error) => (None, Self::fallback(), Some(error.to_string())),
        };

        let target = Target::blank(data.overview.projects.first().map_or(1, |p| p.id));
        let active = Pane::new(1, target, data.default_provider());
        let mut app = Self {
            store,
            data,
            worker: None,
            active,
            drafts: Vec::new(),
            others: BTreeMap::new(),
            expanded: false,
            session: None,
            splits: grid::Splits::default(),
            tree: Vec::new(),
            editing: TextEdit::default(),
            jobs: BTreeMap::new(),
            reports: BTreeMap::new(),
            panel: None,
            field: TextEdit::default(),
            name: TextEdit::default(),
            profile_form: profiles::Form::default(),
            models: None,
            variant: None,
            review: None,
            task_only: false,
            github: github::Browser::default(),
            inbox: inbox::Inbox::default(),
            upstream: upstream::Browser::default(),
            matches: None,
            found: None,
            history: None,
            prior: None,
            note,
            sidebar: true,
            reviewed: None,
            collapsed: std::collections::BTreeSet::new(),
            display: settings::Display::default(),
            section: settings::Page::default(),
            settings_filter: TextEdit::default(),
            system_colors: theme::Colors::current("system"),
            pending: Pending::default(),
            reading: BTreeMap::new(),
        };
        app.restore(initial);
        app
    }

    fn fallback() -> Data {
        Data {
            settings: omarchycode::Settings::default(),
            colors: theme::Colors::current("system"),
            profiles: vec![],
            overview: Snapshot {
                projects: Vec::new(),
                threads: Vec::new(),
                providers: Vec::new(),
                prompts: Vec::new(),
            },
            histories: BTreeMap::new(),
        }
    }

    fn setup(&mut self, wake: Waker) {
        self.worker = self.store.clone().map(|s| Worker::new(s, wake));
        if self.panel == Some(Panel::Upstream) {
            self.load_reviews(None);
        }
        if self.panel == Some(Panel::Inbox) {
            self.open_inbox();
        }
        if !self.ids().is_empty() {
            self.refresh();
        }
    }

    fn poll(&mut self, _: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        for _ in 0..64 {
            let Some(worker) = &self.worker else { break };
            let Ok(event) = worker.events.try_recv() else {
                break;
            };
            self.receive(event, tx);
            changed = true;
        }
        if self.display.inspector
            && self.panel.is_none()
            && !self.review_matches()
            && self.pending.review.is_none()
        {
            self.inspect();
        }
        self.expire_usage(tx) || changed
    }

    fn expire_usage(&mut self, tx: &mut Tx) -> bool {
        use std::time::{Duration, SystemTime, UNIX_EPOCH};
        let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
            return false;
        };
        let mut deadline = None;
        let mut due = false;
        for profile in &mut self.data.overview.providers {
            let Some(until) = profile.valid_until else {
                continue;
            };
            if until <= now.as_secs() {
                profile.usage_status = "Stale".into();
                profile.valid_until = None;
                profile.usage = None;
                profile.peak = None;
                profile.limits.clear();
                profile.reset = None;
                due = true;
            } else {
                deadline = Some(until.min(deadline.unwrap_or(until)));
            }
        }
        if let Some(at) = deadline {
            tx.wake_after(Duration::from_secs(at).saturating_sub(now));
        }
        if due {
            self.refresh();
        }
        due
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.resize_key(event, tx) {
            return true;
        }
        let action = match event.key {
            Key::Escape => Action::Dismiss,
            Key::Function(1) | Key::Command('?') => Action::Show(Panel::Help),
            Key::Command('n') => Action::New,
            Key::Command('t') => Action::Split,
            Key::Command('m') => Action::InPane(self.active.number, PaneAction::Zoom),
            Key::Command(n @ '1'..='4') => Action::Focus(
                u8::try_from(u32::from(n))
                    .unwrap_or(b'1')
                    .saturating_sub(b'0'),
            ),
            Key::Command('w') if self.panel.is_some() => Action::Dismiss,
            Key::Command('w') if !self.others.is_empty() => Action::Close(self.active.number),
            Key::Command('b') => Action::ToggleSidebar,
            Key::Command('i') => Action::Show(Panel::Upstream),
            Key::Command('u') => Action::Show(Panel::Inbox),
            Key::Command('j') => Action::Show(Panel::Github),
            Key::Command('g') => Action::Show(Panel::Changes),
            Key::Command('f') => Action::Show(Panel::Find),
            Key::Command('k') => Action::Show(Panel::Catalog),
            Key::Command('o') => Action::Show(Panel::Project),
            Key::Command('d') => Action::Show(Panel::Delegate),
            Key::Command('r') => Action::Refresh,
            Key::Command(',') => Action::Show(Panel::Settings),
            Key::Command('q' | 'w') => Action::Quit,
            _ => return false,
        };
        self.act(action, tx);
        true
    }

    fn project(&self) -> Option<&Project> {
        self.data
            .overview
            .projects
            .iter()
            .find(|p| p.id == self.active.target.project)
    }

    fn thread(&self, id: i64) -> Option<&Thread> {
        self.data.overview.threads.iter().find(|t| t.id == id)
    }

    fn folder(&self) -> Option<&str> {
        let target = self.active.target;
        self.thread(target.thread.or(target.parent)?)
            .and_then(|t| t.folder.as_deref())
    }

    fn working_folder(&self) -> Option<&str> {
        if let Some(root) = self.folder() {
            return Some(root);
        }
        let roots = &self.project()?.roots;
        match roots.as_slice() {
            [path] => Some(path),
            _ => None,
        }
    }

    fn busy(&self) -> bool {
        self.active.target.thread.is_some_and(|id| {
            self.jobs.contains_key(&id) || self.thread(id).is_some_and(|t| t.status == "running")
        })
    }

    fn copy_message(&mut self, id: i64, tx: &mut Tx) {
        if let Some(message) = self.message_by_id(id) {
            tx.copy(message.body.clone());
            self.note = Some("Copied to clipboard".into());
        }
    }

    fn act(&mut self, action: Action, tx: &mut Tx) {
        if self.pending.write || self.pending.quit {
            return;
        }
        match action {
            Action::ToggleSidebar => self.sidebar = !self.sidebar,
            Action::Fold(id) => self.fold_project(id),
            Action::Section(section) => self.set_section(section),
            Action::Display(options) => self.display = options,
            Action::Inspector => self.toggle_inspector(),
            Action::New => self.select(Target::blank(self.active.target.project), tx),
            Action::Select(target) => self.select(target, tx),
            Action::ReadPage(id, before) => self.read_page(id, before),
            Action::Split => self.split(None, self.data.default_provider(), tx),
            Action::Focus(number) => self.focus_pane(number, tx),
            Action::Close(number) => self.close_pane(number, tx),
            Action::InPane(slot, action) => self.pane_action(slot, action, tx),
            Action::TaskOnly(choice) => self.task_only = choice,
            Action::Collect(parent, child, id, version) => {
                self.write(Change::Collect(parent, child, id, version));
            }
            Action::Choose(provider) => self.choose(provider, tx),
            Action::Inbox(action) => self.inbox_action(action, tx),
            Action::Github(action) => self.github_action(action, tx),
            Action::Show(panel) => self.show(panel, tx),
            Action::Dismiss => self.dismiss(tx),
            Action::Fill(value) => {
                self.active.draft.insert(&value);
                self.dismiss(tx);
            }
            Action::Reuse(index) => self.reuse(index, tx),
            Action::Submit => self.submit(),
            Action::Inspect => self.inspect(),
            Action::Launch(app) => self.launch(app),
            Action::Undo(id, version) => self.write(Change::Revise(id, version, None)),
            Action::Redo(id, version) => self.write(Change::Redo(id, version)),
            Action::Fork(resend) => self.fork(resend),
            Action::TreePage(after) => self.load_tree(after),
            Action::History(depth) => self.history_at(depth),
            Action::Copy(id) => self.copy_message(id, tx),
            Action::Scope(path) => self.write(Change::Scope(
                self.active.target,
                self.active.provider.clone(),
                path,
            )),
            Action::EditProfile(name) => self.edit_profile(&name, tx),
            Action::TestProfile => self.write(Change::Test(self.profile_from_form())),
            Action::Enabled(name, value) => self.write(Change::Enable(name, value)),
            Action::PickVariant(index) => self.pick_variant(index, tx),
            Action::SetModel => self.set_model(),
            Action::RecentModel(id) => self.use_model(id, tx),
            Action::CopyModels => self.copy_scores(tx),
            Action::Decide(id, ticket, allow) => self.write(Change::Decide(id, ticket, allow)),
            Action::Clear => self.note = None,
            Action::Preferences(settings) => self.write(Change::Settings(settings)),
            Action::Quit => self.quit(tx),
            Action::ConfirmQuit => self.finish_quit(tx),
            Action::Refresh => self.refresh(),
            Action::Browse => self.browse(tx),
        }
    }

    fn launch(&mut self, app: worker::App) {
        if let Some(root) = self.working_folder() {
            self.write(Change::Launch(
                app,
                self.active.target.project,
                root.to_owned(),
            ));
        } else {
            self.note = Some("Choose a working folder in Project folders.".into());
        }
    }

    fn reuse(&mut self, index: usize, tx: &mut Tx) {
        if let Some(value) = self
            .matches
            .as_ref()
            .unwrap_or(&self.data.overview.prompts)
            .get(index)
        {
            self.active.draft.insert(value);
            self.dismiss(tx);
        }
    }
    fn message_by_id(&self, id: i64) -> Option<&omarchycode::Message> {
        self.data
            .histories
            .values()
            .take(layout::SLOTS.len())
            .flat_map(|page| &page.messages)
            .find(|m| m.id == id)
    }

    fn quit(&mut self, tx: &mut Tx) {
        if self.pending.write {
            self.note = Some("Wait for the pending edit to finish before closing.".into());
            return;
        }
        if self.panel == Some(Panel::Discard) {
            return;
        }
        if self.jobs.is_empty() && !self.form_open() {
            self.finish_quit(tx);
        } else {
            if self.panel != Some(Panel::Quit) {
                self.prior = self.panel;
            }
            self.panel = Some(Panel::Quit);
        }
    }

    fn finish_quit(&mut self, tx: &mut Tx) {
        if self.panel != Some(Panel::Discard)
            && self.store.is_some()
            && let Err(error) = self.save_workspace()
        {
            self.note = Some(format!("Could not save desktop session. {error}"));
            if self.panel != Some(Panel::Quit) {
                self.prior = self.panel;
            }
            self.panel = Some(Panel::Discard);
            return;
        }
        self.pending.quit = true;
        if self.pending.layout == RequestState::Idle {
            tx.quit();
        }
    }
    fn shutdown(&mut self, _: &mut Tx) {
        self.pending.quit = true;
        for job in self.jobs.values().take(16) {
            job.stop();
        }
        self.worker = None;
        for (_, job) in std::mem::take(&mut self.jobs).into_iter().take(16) {
            if job.handle.join().is_err() {
                self.note = Some("An agent stopped unexpectedly.".into());
            }
        }
    }

    fn refresh(&mut self) {
        if self.pending.read != RequestState::Idle {
            self.pending.read = RequestState::Stale;
            return;
        }
        let Some(worker) = &self.worker else { return };
        match worker.refresh(self.windows()) {
            Ok(()) => self.pending.read = RequestState::Active,
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    fn write(&mut self, change: Change) {
        let Some(worker) = &self.worker else { return };
        self.note = None;
        match worker.write(change) {
            Ok(()) => self.pending.write = true,
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    fn append_output(&mut self, id: i64, text: &str) {
        if let Some(job) = self.jobs.get_mut(&id)
            && job.output.len() < 1_048_576
        {
            job.output.push_str(text);
        }
    }

    fn receive(&mut self, event: Event, tx: &mut Tx) {
        match event {
            Event::Inbox(response) => self.inbox_result(*response),
            Event::Github(response) => self.github_result(*response),
            Event::Review(id, folder, value) => self.update_review(id, folder, value),
            Event::Loaded(result) => self.loaded(result),
            Event::Changed(result) => {
                self.pending.write = false;
                match result {
                    Ok(done) => self.changed(done, tx),
                    Err(error) => self.note = Some(error),
                }
            }
            Event::Delta(id, text) => self.append_output(id, &text),
            Event::Permission(id, request) => {
                if let Some(job) = self.jobs.get_mut(&id) {
                    job.permission = request;
                }
            }
            Event::Report(id, report) => {
                self.reports
                    .retain(|key, _| self.data.histories.contains_key(key));
                self.reports.insert(id, report);
                self.finished(id, None, tx);
            }
            Event::Finished(id, error) => self.finished(id, error, tx),
            Event::History(id, version, result) => self.accept_history(id, version, result),
            Event::Found(result) => {
                self.pending.search = false;
                match result {
                    Ok(found) => self.found = Some(found),
                    Err(error) => self.note = Some(error),
                }
            }
            Event::Matches(result) => {
                self.pending.search = false;
                match result {
                    Ok(matches) => self.matches = Some(matches),
                    Err(error) => self.note = Some(error),
                }
            }
            Event::Results(target, provider, result) => {
                self.accept_models(target, &provider, result);
            }
            Event::Failed(error) => self.note = Some(error),
            Event::Sources => {
                if let Some(worker) = &mut self.worker {
                    worker.subscribe();
                }
                self.refresh();
            }
            Event::Refresh => self.refresh(),
            Event::Persisted(error) => self.persisted(error, tx),
        }
    }

    fn finished(&mut self, id: i64, error: Option<String>, tx: &mut Tx) {
        if let Some(job) = self.jobs.remove(&id)
            && let Some(error) = error
            && !job.stopping()
        {
            let retry = layout::SLOTS.into_iter().find(|n| {
                self.pane(*n)
                    .is_some_and(|p| p.target.thread == Some(id) && p.draft.text.is_empty())
            });
            if let Some(number) = retry
                && let Some(pane) = self.pane_mut(number)
            {
                pane.draft = TextEdit::new(job.prompt);
                self.note = Some(format!("Pane {number} has its draft ready to retry."));
                if self.active.number == number && self.panel.is_none() {
                    self.focus_editor(tx);
                }
            } else {
                self.note = Some(error);
            }
        }
        self.refresh();
    }

    fn loaded(&mut self, result: Result<Box<Data>, String>) {
        if std::mem::take(&mut self.pending.read) == RequestState::Stale {
            self.refresh();
            return;
        }
        match result {
            Ok(data) => {
                if data.default_provider() != self.data.default_provider()
                    && self.active.target.thread.is_none()
                    && self.active.target.parent.is_none()
                    && self.active.draft.text.is_empty()
                {
                    self.active.provider = data.default_provider();
                }
                self.data = *data;
            }
            Err(error) => self.note = Some(error),
        }
    }
    fn changed(&mut self, done: Done, tx: &mut Tx) {
        self.panel = None;
        match done {
            Done::Open(id) => {
                self.select(Target::blank(id), tx);
                return;
            }
            Done::Tree(rows) => {
                self.tree = rows;
                self.panel = Some(Panel::Tree);
                return;
            }
            Done::Branch(t, prompt) => self.open_branch(*t, prompt, tx),
            Done::Delegated(t) => self.open_child(*t, tx),
            Done::Collected(project, reply) => self.use_reply(project, &reply, tx),
            Done::Saved => (),
            Done::GithubLinks(rows) => self.show_github_links(rows),
            Done::Published(note) => self.note = Some(note),
            Done::Linked => {
                self.note = Some("Actions failures for this PR will go to this thread.".into());
            }
            Done::Configured(id) => {
                self.active.target.thread = Some(id);
                self.active.target.parent = None;
                self.persist();
            }
            Done::Tested(profile) => {
                self.panel = Some(Panel::AddProfile);
                self.note = Some(if self.profile_from_form() == profile {
                    format!("{} returned a reply. No settings were saved.", profile.name)
                } else {
                    "The form changed during the test. Run it again.".into()
                });
                return;
            }
            Done::Preferences => self.panel = Some(Panel::Settings),
            Done::Start(id, prompt) => {
                let Some(worker) = &self.worker else { return };
                let unchanged = self.active.draft.text == prompt;
                match worker.run(id, prompt) {
                    Ok(job) => {
                        self.reports.remove(&id);
                        self.jobs.insert(id, job);
                        if unchanged {
                            self.active.draft.clear();
                        }
                        self.active.target.thread = Some(id);
                        self.active.target.parent = None;
                        self.follow(id, tx);
                        self.persist();
                    }
                    Err(error) => self.note = Some(error.to_string()),
                }
            }
        }
        self.refresh();
        if self.panel.is_none() {
            self.focus_editor(tx);
        }
    }
}
