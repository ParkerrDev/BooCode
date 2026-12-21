mod accounts;
mod actions;
mod branches;
mod check;
mod citations;
mod controls;
mod devices;
mod dictation;
mod drafts;
mod experiments;
mod files;
mod find;
mod frame;
mod github;
mod grid;
mod handoff;
mod harness;
mod identity;
mod inbox;
mod inspector;
mod layout;
mod library;
mod limits;
mod meters;
mod minimap;
mod models;
mod outbox;
mod panels;
mod picker;
mod presets;
mod profiles;
mod projects;
mod reading;
mod recovery;
mod references;
mod samples;
mod session;
mod settings;
mod sidebar;
mod speech;
mod statistics;
mod unsend;
mod update;
mod upstream;
use layout::{Pane, PaneAction};
#[cfg(test)]
mod tests;
mod theme;
mod typography;
mod view;
mod work;
mod worker;

use omarchycode::{Project, Snapshot, Store, Thread};
use rune::{App, AppSpec, Key, KeyEvent, TextEdit, Tx, Waker};
use std::collections::BTreeMap;
use worker::{Change, Data, Done, Event, Job, Worker};

use omarchycode::Target;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Panel {
    Import,
    Manage,
    Organize,
    Combine,
    Actions,
    Welcome,
    Catalog,
    Find,
    Providers,
    Picker,
    Presets,
    AddProfile,
    Settings,
    Navigation,
    Delegate,
    Project,
    Folder,
    Models,
    Changes,
    Recovery,
    Github,
    Inbox,
    Upstream,
    Tree,
    Help,
    Edit(i64, i64),
    Queued(outbox::Edit),
    Quit,
    Discard,
}

#[derive(Clone)]
enum Action {
    Queue(i64, u64, outbox::Input),
    SaveQueued(outbox::Edit),
    UndoSend(i64, std::thread::ThreadId),
    SendNow(i64, std::thread::ThreadId),
    Rewind(i64, String),
    Work(i64, Option<i64>),
    Speech(speech::Input),
    Dictate(dictation::Input),
    Limits(limits::Input),
    Statistics(statistics::Input),
    Harness(String, bool),
    Citation(citations::Input),
    Reference(references::Input),
    Find(find::Input),
    Update(bool),
    Experiment(experiments::Input),
    Use(actions::Use),
    Library(library::Input),
    Show(Panel),
    Page(Panel),
    Rank(omarchycode::Ranking),
    Github(github::Action),
    Inbox(inbox::Action),
    Evidence(u64),
    InspectRevision(String),
    ReloadActions,
    Account(accounts::Input),
    Drafts(drafts::Input),
    Device(devices::Input),
    Files(recovery::Input),
    Dismiss,
    ToggleSidebar,
    Fold(i64),
    Section(settings::Page),
    Display(settings::Display),
    Look(settings::Look),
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
    PastPage(i64),
    History(u32),
    Copy(i64),
    CopyModels,
    PickVariant(usize),
    SetModel,
    Pick(picker::Input),
    Preset(presets::Input),
    Template(usize),
    EditProfile(String),
    ProfileOptions,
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
    Source(projects::Source),
    Browse,
}

struct Studio {
    source: projects::Source,
    remote_url: TextEdit,
    work: work::State,
    speech: speech::State,
    citing: citations::State,
    references: references::State,
    update: update::State,
    accounts: accounts::Accounts,
    devices: devices::PanelState,
    selector: picker::Selector,
    prefs: picker::Preferences,
    presets: presets::State,
    experiments: experiments::State,
    library: actions::Library,
    store: Option<Store>,
    worker: Option<Worker>,
    data: Data,
    active: Pane,
    others: BTreeMap<u8, Pane>,
    expanded: bool,
    session: Option<session::Session>,
    splits: grid::Splits,
    library_ui: library::Library,
    ranking: omarchycode::Ranking,
    benchmark_request: u64,
    drafts: Vec<Pane>,
    shelf: drafts::Shelf,
    tree: branches::Tree,
    files_history: recovery::History,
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
    find: find::State,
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
    draft_save: omarchycode::DraftSave,
    read: RequestState,
    layout: RequestState,
    write: bool,
    search: bool,
    benchmark: Option<u64>,
    history: RequestState,
    review: Option<i64>,
    quit: bool,
    sending: Option<unsend::Stage>,
    copied: Option<(i64, std::time::Instant)>,
    /// The thread `p3code open LINK` named, opened once the window runs.
    open: Option<i64>,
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
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-voice")) {
        return speech::check_voice();
    }
    rune::set_app_id("omarchycode");
    let spec = AppSpec {
        min_size: Some((540., 420.)),
        setup: Some(Studio::setup),
        poll: Some(Studio::poll),
        on_key: Some(Studio::key),
        fonts: typography::FONTS,
        families: typography::FAMILIES,
        ..AppSpec::new("BooCode", (1220., 790.), Studio::init, Studio::view)
    };
    let app = App::new(spec)
        .font_smoothing(typography::SMOOTHING)
        .titlebar(frame::titlebar());
    app.on_close_request(|s, tx| {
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
        app.library_ui.interactive = true;
        app.pending.open = std::env::var("OMARCHYCODE_THREAD")
            .ok()
            .and_then(|id| id.parse().ok());
        if let Ok(provider) = std::env::var("TASTO_AGENTS") {
            app.launch_agent(provider);
        } else if std::env::var_os("PBRAINCODE_UPSTREAM").is_some() {
            app.panel = Some(Panel::Upstream);
        } else if let Ok(id) = std::env::var("PBRAINCODE_INBOX") {
            app.panel = Some(Panel::Inbox);
            app.inbox.launch = id.parse().ok();
        } else if app.data.overview.threads.is_empty()
            && !app.active.has_draft()
            && app.note.is_none()
            && app.session.as_ref().is_some_and(|s| s.primary)
            && app
                .store
                .as_ref()
                .is_some_and(|s| !s.directory().join("desktop-1.json").exists())
        {
            app.panel = Some(Panel::Welcome);
        }
        app
    }

    fn open(store: omarchycode::Result<Store>, initial: String) -> Self {
        let (store, data, note) = match store.and_then(|s| Ok((Data::read(&s, &[])?, s))) {
            Ok((data, store)) => (Some(store), data, None),
            Err(error) => (None, Self::fallback(), Some(error.to_string())),
        };

        let mut app = Self::new_workspace(store, data, note);
        app.restore(initial);
        app
    }

    fn new_workspace(store: Option<Store>, data: Data, note: Option<String>) -> Self {
        Self {
            source: projects::Source::default(),
            remote_url: TextEdit::default(),
            work: work::State::default(),
            speech: speech::State::default(),
            citing: citations::State::default(),
            references: references::State::default(),
            accounts: accounts::Accounts::default(),
            devices: devices::PanelState::default(),
            selector: picker::Selector::default(),
            prefs: picker::Preferences::default(),
            presets: presets::State::default(),
            experiments: experiments::State::default(),
            library: actions::Library::default(),
            store,
            active: Pane::new(1, data.blank_target(), data.default_provider()),
            data,
            worker: None,
            drafts: Vec::new(),
            shelf: drafts::Shelf::default(),
            others: BTreeMap::new(),
            expanded: false,
            session: None,
            splits: grid::Splits::default(),
            library_ui: library::Library::default(),
            update: update::State::default(),
            ranking: omarchycode::Ranking::default(),
            benchmark_request: 0,
            tree: branches::Tree::default(),
            files_history: recovery::History::default(),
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
            find: find::State::default(),
        }
    }

    fn fallback() -> Data {
        let settings = omarchycode::Settings::default();
        Data {
            groups: BTreeMap::new(),
            interface: Err("Workspace unavailable".into()),
            colors: theme::Colors::current(&settings.theme),
            settings,
            profiles: vec![],
            usage: Vec::new(),
            harness: BTreeMap::new(),
            overview: Snapshot {
                projects: Vec::new(),
                threads: Vec::new(),
                providers: Vec::new(),
                prompts: Vec::new(),
            },
            histories: BTreeMap::new(),
            workspace: None,
        }
    }

    fn setup(&mut self, wake: Waker) {
        self.speech.wake = Some(wake.clone());
        self.speech.dictation.discover();
        self.worker = self.store.clone().map(|s| Worker::new(s, wake));
        if self.speech.enabled() {
            self.discover_voices();
        }
        if self.library_ui.interactive {
            self.check_update(false);
        }
        self.read_catalog();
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
        let mut changed = self.expire_code(tx) | self.check_dictation();
        if self.pending.open.is_some() {
            self.open_requested(tx);
            changed = true;
        }
        if self
            .pending
            .copied
            .is_some_and(|(_, until)| until <= std::time::Instant::now())
        {
            self.pending.copied = None;
            changed = true;
        }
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
        self.refresh_limits(tx);
        self.refresh_plans(tx);
        self.refresh_source(tx);
        self.release_sends(tx)
            | self.poll_draft_save(tx)
            | self.tick_work(tx)
            | self.poll_speech()
            | self.poll_find(tx)
            | self.expire_usage(tx)
            | changed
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
            self.refresh_presets();
            self.refresh();
        }
        due
    }

    fn local_shortcut(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        self.citation_key(event, tx)
            || self.usage_shortcut(event, tx)
            || self.picker_shortcut(event, tx)
            || self.resize_key(event, tx)
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.local_shortcut(event, tx) {
            return true;
        }
        let action = match event.key {
            Key::Escape if self.panel.is_none() && self.find.open_in(self.active.target.thread) => {
                Action::Find(find::Input::Close)
            }
            Key::Escape if self.panel.is_none() && self.speech.dictation.recording() => {
                Action::Dictate(dictation::Input::Discard)
            }
            Key::Escape if self.panel.is_none() && self.escape_send(tx) => return true,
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
            Key::Command('l') => Action::Show(Panel::Picker),
            Key::Command('y') if self.panel.is_none() => Action::Show(Panel::Actions),
            Key::Command('u') => Action::Show(Panel::Inbox),
            Key::Command('j') => Action::Show(Panel::Github),
            Key::Command('g') => Action::Show(Panel::Changes),
            Key::Command('f')
                if !event.mods.shift
                    && self.panel.is_none()
                    && self.active.target.thread.is_some()
                    && !self.blank_draft(&self.active) =>
            {
                Action::Find(find::Input::Open)
            }
            Key::Command('f' | 'F') => Action::Show(Panel::Find),
            Key::Command('k') => Action::Show(Panel::Catalog),
            Key::Command('o') => Action::Show(Panel::Project),
            Key::Command('D') if self.dictation_offered() => {
                Action::Dictate(dictation::Input::Toggle(self.active.number))
            }
            Key::Command('d') => Action::Show(Panel::Delegate),
            Key::Command('C' | 'c') if event.mods.shift && !event.mods.alt => {
                let id = self.active.target.thread.filter(|_| self.panel.is_none());
                let Some(id) = id else { return false };
                Action::Reference(references::Input::Reference(id))
            }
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
        self.data
            .overview
            .threads
            .iter()
            .chain(self.tree.past.iter().filter_map(|item| item.link.as_ref()))
            .find(|t| t.id == id)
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
            let delay = std::time::Duration::from_millis(1500);
            self.pending.copied = std::time::Instant::now()
                .checked_add(delay)
                .map(|end| (id, end));
            tx.wake_after(delay);
        }
    }

    fn act(&mut self, action: Action, tx: &mut Tx) {
        if self.pending.quit || self.pending.write && !matches!(action, Action::UndoSend(..)) {
            return;
        }
        match action {
            Action::Update(install) => self.check_update(install),
            Action::Experiment(op) => self.experiment_input(op, tx),
            Action::Use(op) => self.use_action(&op, tx),
            Action::Library(input) => self.library_input(input, tx),
            Action::Drafts(input) => self.draft_input(input, tx),
            Action::Account(event) => self.account_input(event, tx),
            Action::Queue(id, version, input) => self.queue_input(id, version, input, tx),
            Action::SaveQueued(edit) => self.save_queued_edit(edit, tx),
            Action::UndoSend(id, worker) => self.undo_pressed(id, worker, tx),
            Action::SendNow(id, worker) => self.now_pressed(id, worker),
            Action::Rewind(id, turn) => self.rewind(id, turn, tx),
            Action::Evidence(rev) => self.inspect_evidence(rev),
            Action::InspectRevision(name) => self.library.selected = Some(name),
            Action::ReloadActions => self.load_actions(),
            Action::ToggleSidebar => self.sidebar = !self.sidebar,
            Action::Fold(id) => self.fold_project(id),
            Action::Section(section) => self.set_section(section),
            Action::Look(look) => self.apply_look(look),
            Action::Display(options) => {
                self.display = options;
                self.change_interface();
            }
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
            Action::Files(input) => self.file_input(input),
            Action::Device(input) => self.device_input(input, tx),
            Action::Inbox(action) => self.inbox_action(action, tx),
            Action::Github(action) => self.github_action(action, tx),
            Action::Find(input) => self.thread_find(input, tx),
            Action::Work(thread, reply) => self.toggle_work(thread, reply),
            Action::Speech(input) => self.voice_input(input, tx),
            Action::Citation(input) => self.citation_input(input, tx),
            Action::Reference(input) => self.reference_input(input, tx),
            Action::Show(panel) => self.show(panel, tx),
            Action::Dismiss => self.dismiss(tx),
            Action::Fill(value) => self.fill(&value, tx),
            Action::Reuse(index) => self.reuse(index, tx),
            Action::Submit => self.submit(),
            Action::Inspect => self.inspect(),
            Action::Launch(app) => self.launch(app),
            rest => self.edit_action(rest, tx),
        }
    }
    /// Puts a chosen value into the draft and closes the panel that offered it.
    fn fill(&mut self, value: &str, tx: &mut Tx) {
        self.active.draft.insert(value);
        self.draft_changed(tx);
        self.dismiss(tx);
    }

    fn edit_action(&mut self, action: Action, tx: &mut Tx) {
        match action {
            Action::Dictate(input) => self.dictate(input, tx),
            Action::Limits(input) => self.limits(input, tx),
            Action::Statistics(input) => self.statistics(input),
            Action::Harness(command, lean) => self.write(Change::Harness(command, lean)),
            Action::Undo(id, version) => self.write(Change::Revise(id, version, None)),
            Action::Redo(id, version) => self.write(Change::Redo(id, version)),
            Action::Fork(resend) => self.fork(resend),
            Action::TreePage(after) => self.load_tree(after),
            Action::PastPage(id) => self.load_past(id),
            Action::History(depth) => self.history_at(depth),
            Action::Copy(id) => self.copy_message(id, tx),
            Action::Scope(path) => self.write(Change::Scope(
                self.active.target,
                self.active.provider.clone(),
                path,
            )),
            Action::Template(index) => self.provider_template(index, tx),
            Action::EditProfile(name) => self.edit_profile(&name, tx),
            Action::ProfileOptions => {
                self.profile_form.more = !self.profile_form.more;
                if self.profile_form.more {
                    tx.scroll_to_bottom("profile-form");
                }
            }
            Action::TestProfile => self.write(Change::Test(self.profile_from_form())),
            Action::Enabled(name, value) => self.write(Change::Enable(name, value)),
            Action::PickVariant(index) => self.pick_variant(index, tx),
            Action::SetModel => self.set_model(),
            Action::Pick(event) => self.handle_pick(event, tx),
            Action::Preset(event) => self.handle_preset(event, tx),
            Action::Page(panel) => {
                self.show(panel, tx);
                self.library_ui.page_mode = self.panel == Some(panel);
            }
            Action::Rank(rank) if self.pending.benchmark.is_none() => {
                self.ranking = rank;
                self.submit();
            }
            Action::CopyModels => self.copy_scores(tx),
            Action::Decide(id, ticket, allow) => self.write(Change::Decide(id, ticket, allow)),
            Action::Clear => self.note = None,
            Action::Preferences(settings) => self.write(Change::Settings(settings)),
            Action::Quit => self.quit(tx),
            Action::ConfirmQuit => self.finish_quit(tx),
            Action::Refresh => self.refresh(),
            Action::Source(mode) => self.project_mode(mode, tx),
            Action::Browse => self.browse(tx),
            _ => (),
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
            self.draft_changed(tx);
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
        for slot in layout::SLOTS {
            self.restore_held(slot);
        }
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
        self.speech = speech::State::default();
        self.accounts.stop();
        self.pending.quit = true;
        for job in self.jobs.values_mut().take(16) {
            job.hold = None;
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
        let start = matches!(&change, Change::Start(..));
        match worker.write(change) {
            Ok(()) => {
                self.pending.write = true;
                if start {
                    self.pending.sending = Some(unsend::Stage::Preparing);
                }
            }
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    fn sources_changed(&mut self) {
        if let Some(worker) = &mut self.worker {
            worker.subscribe();
        }
        self.refresh();
    }

    fn accept_write(&mut self, result: Result<Done, String>, tx: &mut Tx) {
        self.pending.write = false;
        let cancelled = matches!(self.pending.sending.take(), Some(unsend::Stage::Cancelled));
        if cancelled && let Ok(Done::Start(id, _)) = &result {
            self.configured(*id);
            self.refresh();
            self.focus_editor(tx);
            return;
        }
        self.presets.thumb = None;
        self.presets.fast = None;
        match result {
            Ok(done) => self.changed(done, tx),
            Err(error) => self.note = Some(error),
        }
    }

    fn receive(&mut self, event: Event, tx: &mut Tx) {
        match event {
            Event::Voices(result) => self.speech.voices(result),
            Event::Dictated(pane, text) => {
                self.accept_dictation(pane, text);
                self.focus_editor(tx);
            }
            Event::Update(state) => self.update = state,
            Event::Library(reply) => self.library_reply(reply),
            Event::Files(reply) => self.file_reply(*reply),
            Event::Devices(response) => self.device_result(*response),
            Event::Scores(result) => self.accept_scores(result),
            Event::Discovery(profile, models) => self.discovery_result(&profile, models),
            Event::Challenge(flag, event) => self.handle_challenge(&flag, event, tx),
            Event::Drafts(reply) => self.draft_reply(reply, tx),
            Event::Account(flag, response) => self.account_result(&flag, *response),
            Event::Catalog(profiles, available, defaults) => {
                self.accept_catalog(&profiles, available, defaults);
            }
            Event::Experiment(reply) => self.experiments.receive(*reply),
            Event::Actions(response) => self.action_result(*response),
            Event::Skills(response) => self.skills_loaded(*response, tx),
            Event::Inbox(response) => self.inbox_result(*response, tx),
            Event::Github(response) => self.github_result(*response),
            Event::GithubViews(reply) => self.view_reply(*reply),
            Event::Review(id, folder, value) => self.update_review(id, folder, value),
            Event::Loaded(result) => self.loaded(result),
            Event::ThreadMatches(result) => self.thread_matches(result, tx),
            Event::Changed(result) => self.accept_write(result, tx),
            Event::Stream(id, update) => self.stream_update(id, update),
            Event::Tools(id, items) => self.accept_tools(id, items),
            Event::QuoteLocation(seq, location) => self.quote_location(seq, location, tx),
            Event::Permission(id, request) => {
                if let Some(job) = self.jobs.get_mut(&id) {
                    job.permission = request;
                }
            }
            Event::Report(id, report) => self.report(id, report, tx),
            Event::Finished(id, error) => self.finished(id, error, tx),
            Event::Preview(id, anchor, preview) => self.accept_preview(id, anchor, preview),
            Event::History(id, version, result) => self.accept_history(id, version, result),
            Event::Found(result) => {
                accept_search(&mut self.pending, &mut self.found, result, &mut self.note);
            }
            Event::Matches(result) => {
                accept_search(&mut self.pending, &mut self.matches, result, &mut self.note);
            }
            Event::Results(target, provider, request, result) => {
                self.accept_models(target, &provider, request, result);
            }
            Event::Failed(error) => self.note = Some(error),
            Event::Usage => self.received_usage(),
            Event::Reset(reply) => self.reset_reply(reply),
            Event::Statistics(range, report) => self.statistics_loaded(range, *report),
            Event::Sources => self.sources_changed(),
            Event::Refresh => self.refresh(),
            Event::Persisted(error) => self.persisted(error, tx),
        }
    }

    fn report(&mut self, id: i64, report: String, tx: &mut Tx) {
        self.reports
            .retain(|key, _| self.data.histories.contains_key(key));
        self.reports.insert(id, report);
        self.finished(id, None, tx);
    }

    fn finished(&mut self, id: i64, error: Option<String>, tx: &mut Tx) {
        self.follow_work(id);
        let Some(job) = self.jobs.remove(&id) else {
            return;
        };
        let success = !job.stopping() && error.is_none() && job.live.turn.is_some();
        self.advance_queue(id, success, tx);
        let unsent = job.live.turn.is_none() && !job.input.local();
        let workspace = self.data.workspace;
        if let Some(error) = error
            && (!job.stopping() || unsent)
        {
            let retry = layout::SLOTS.into_iter().find(|n| {
                self.pane(*n)
                    .is_some_and(|p| p.target.thread == Some(id) && !p.composing())
            });
            if unsent && (job.input.delivery.is_some() || retry.is_none()) {
                self.return_to_queue(id, job.input, error);
            } else if let Some(number) = retry
                && let Some(pane) = self.pane_mut(number)
            {
                let reviewed = job.input.reviewed.is_some();
                pane.recover_input(job.input, workspace);
                self.note = Some(if reviewed || unsent {
                    format!("{error} Draft restored in pane {number}.")
                } else {
                    format!("Pane {number} has its draft ready to retry.")
                });
                if unsent && let Err(e) = self.save_workspace() {
                    self.note = Some(format!("{error} Draft is only in this window. {e}"));
                }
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
            Ok(mut data) => {
                if data.default_provider() != self.data.default_provider()
                    && self.active.target.thread.is_none()
                    && self.active.target.parent.is_none()
                    && !self.active.has_draft()
                {
                    self.active.provider = data.default_provider();
                }
                if self.data.profiles != data.profiles {
                    self.selector.available.clear();
                    self.accounts.reset();
                    self.accounts.known.clear();
                }
                let revision = |d: &Data| d.interface.as_ref().ok().map(|p| p.revision);
                let updated = revision(&data) > revision(&self.data);
                if !updated {
                    std::mem::swap(&mut data.interface, &mut self.data.interface);
                }
                self.display.look.apply(&mut data.colors);
                if let Some(id) = self.active.target.thread {
                    self.find.invalidate(id);
                }
                self.data = *data;
                self.check_reading_source();
                self.resume_quote(true);
                self.reconcile_live_source();
                self.restore_work();
                if updated {
                    self.restore_interface();
                }
                self.refresh_presets();
            }
            Err(error) => self.note = Some(error),
        }
    }
    fn configured(&mut self, id: i64) {
        self.active.target.thread = Some(id);
        self.active.target.parent = None;
        self.persist();
    }
    fn changed(&mut self, done: Done, tx: &mut Tx) {
        let sliding = self.panel == Some(Panel::Presets) && matches!(done, Done::Picked(..));
        if !sliding && !matches!(done, Done::Tree(_) | Done::GithubLinks(..)) {
            self.panel = None;
        }
        match done {
            Done::Open(id) => {
                self.select(Target::blank(id), tx);
                return;
            }
            Done::Tree(rows) => {
                if self.panel == Some(Panel::Tree) && self.active.target.thread == Some(rows.thread)
                {
                    self.tree = rows;
                }
                return;
            }
            Done::Files(applied) => self.files_applied(applied),
            Done::Rewound(thread) => self.open_rewind(*thread, tx),
            Done::Branch(t, start) => self.open_branch(*t, start, tx),
            Done::Delegated(t) => self.open_child(*t, tx),
            Done::Organizer(t) => self.open_organizer(*t, tx),
            Done::Collected(project, reply) => self.use_reply(project, &reply, tx),
            Done::Saved => (),
            Done::GithubLinks(thread, rows) => {
                if self.panel == Some(Panel::Github) && self.active.target.thread == Some(thread) {
                    self.show_github_links(rows);
                }
                return;
            }
            Done::Published(note) => self.note = Some(note),
            Done::Linked => {
                self.note = Some("Actions failures for this PR will go to this thread.".into());
            }
            Done::Picked(id, provider) => {
                self.active.provider = provider;
                self.configured(id);
            }
            Done::Configured(id) => self.configured(id),
            Done::Tested(profile) => return self.tested_profile(&profile),
            Done::Preferences => self.panel = Some(Panel::Settings),
            Done::Imported(names) => self.linked_accounts(&names),
            Done::Account(profile) => self.created_account(profile),
            Done::Start(id, prompt) => self.launch_turn(id, prompt, tx),
        }
        self.refresh();
        if self.panel.is_none() {
            self.focus_editor(tx);
        }
    }
    fn launch_turn(&mut self, id: i64, submission: worker::Submission, tx: &mut Tx) {
        let Some(worker) = &self.worker else { return };
        if !submission.local() && self.active.queue.recovery_full() {
            self.note = Some("Queue full. Review a paused message before sending.".into());
            return;
        }
        let unchanged = self
            .active
            .composed()
            .is_ok_and(|text| text == submission.original_prompt());
        let same_quotes = self.active.citations() == submission.quotes;
        match worker.run(id, submission) {
            Ok(job) => {
                let attached = !self.active.files.is_empty()
                    || !self.active.quotes.is_empty()
                    || self.active.organizer;
                self.active.files.clear();
                if same_quotes {
                    self.active.quotes.clear();
                }
                self.active.organizer = false;
                self.reports.remove(&id);
                let held = job.hold.is_some();
                if held {
                    tx.wake_after(unsend::GRACE);
                }
                self.jobs.insert(id, job);
                self.find.invalidate(id);
                if unchanged {
                    self.active.draft.clear();
                }
                self.active.target.thread = Some(id);
                self.active.target.parent = None;
                self.follow(id, tx);
                self.persist();
                if held {
                    self.save_hold(id);
                } else if attached && let Err(error) = self.save_workspace() {
                    self.note = Some(error.to_string());
                }
            }
            Err(error) => self.note = Some(error.to_string()),
        }
    }
}

fn accept_search<T>(
    pending: &mut Pending,
    out: &mut Option<T>,
    result: Result<T, String>,
    note: &mut Option<String>,
) {
    pending.search = false;
    match result {
        Ok(found) => *out = Some(found),
        Err(e) => *note = Some(e),
    }
}
