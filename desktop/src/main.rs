mod controls;
mod layout;
mod panels;
use layout::Pane;
#[cfg(test)]
mod tests;
mod theme;
mod view;
mod worker;

use omarchycode::{Project, Snapshot, Store, Thread};
use rune::{App, AppSpec, Chrome, Key, KeyEvent, TextEdit, Tx, Waker};
use std::collections::BTreeMap;
use worker::{Change, Data, Done, Event, Job, Worker};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Target {
    project: i64,
    thread: Option<i64>,
    parent: Option<i64>,
}

impl Target {
    fn blank(project: i64) -> Self {
        Self {
            project,
            thread: None,
            parent: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Panel {
    Catalog,
    Find,
    Providers,
    AddProfile,
    Settings,
    Navigation,
    Delegate,
    Project,
    Folder,
    Models,
    Changes,
    Help,
    Edit(i64),
    Quit,
}

#[derive(Clone)]
enum Action {
    Show(Panel),
    Dismiss,
    ToggleSidebar,
    New,
    Earlier(i64),
    Select(Target),
    Split,
    Focus(u8),
    Close(u8),
    Maximize,
    Choose(String),
    Fill(String),
    Reuse(usize),
    Submit,
    Undo(i64),
    Copy(i64),
    CopyModels,
    Inspect,
    Launch(worker::App),
    Clear,
    Quit,
    ConfirmQuit,
    Refresh,
    Stop,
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
    saving: bool,
    queued: Option<Vec<i64>>,
    drafts: BTreeMap<(Target, u8), (TextEdit, String)>,
    editing: TextEdit,
    jobs: BTreeMap<i64, Job>,
    panel: Option<Panel>,
    field: TextEdit,
    name: TextEdit,
    models: Option<String>,
    review: Option<String>,
    matches: Option<Vec<String>>,
    found: Option<Vec<i64>>,
    prior: Option<Panel>,
    note: Option<String>,
    sidebar: bool,
    pending: Pending,
    pages: BTreeMap<i64, usize>,
}

#[derive(Default, PartialEq)]
enum Read {
    #[default]
    Idle,
    Active,
    Stale,
}

#[derive(Default)]
struct Pending {
    read: Read,
    write: bool,
    search: bool,
    review: Option<i64>,
    quit: bool,
}

fn main() {
    rune::set_app_id("omarchycode");
    let spec = AppSpec {
        min_size: Some((540., 420.)),
        setup: Some(Studio::setup),
        poll: Some(Studio::poll),
        on_key: Some(Studio::key),
        families: ("Inter", "ui-monospace"),
        ..AppSpec::new("OmarchyCode", (1220., 790.), Studio::init, Studio::view)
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
}

impl Studio {
    fn init() -> Self {
        let initial = std::env::var("OMARCHYCODE_DRAFT").unwrap_or_default();
        Self::open(Store::open(), initial)
    }

    fn open(store: omarchycode::Result<Store>, initial: String) -> Self {
        let (store, data, note) = match store.and_then(|s| Ok((Data::read(&s, &[])?, s))) {
            Ok((data, store)) => (Some(store), data, None),
            Err(error) => (
                None,
                Data {
                    settings: omarchycode::Settings::default(),
                    colors: theme::Colors::current("system"),
                    overview: Snapshot {
                        projects: Vec::new(),
                        threads: Vec::new(),
                        providers: Vec::new(),
                        prompts: Vec::new(),
                    },
                    histories: BTreeMap::new(),
                },
                Some(error.to_string()),
            ),
        };
        let mut draft = TextEdit::new(initial);
        draft.focused = true;
        let active = Pane {
            number: 1,
            target: Target::blank(data.overview.projects.first().map_or(1, |p| p.id)),
            draft,
            provider: data.default_provider(),
        };
        let mut app = Self {
            store,
            data,
            worker: None,
            active,
            drafts: BTreeMap::new(),
            others: BTreeMap::new(),
            expanded: false,
            saving: false,
            queued: None,
            editing: TextEdit::default(),
            jobs: BTreeMap::new(),
            panel: None,
            field: TextEdit::default(),
            name: TextEdit::default(),
            models: None,
            review: None,
            matches: None,
            found: None,
            prior: None,
            note,
            sidebar: true,
            pending: Pending::default(),
            pages: BTreeMap::new(),
        };
        app.restore();
        app
    }

    fn setup(&mut self, wake: Waker) {
        self.worker = self.store.clone().map(|s| Worker::new(s, wake));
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
        changed
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let action = match event.key {
            Key::Escape => Action::Dismiss,
            Key::Function(1) | Key::Command('?') => Action::Show(Panel::Help),
            Key::Command('n') => Action::New,
            Key::Command('t') => Action::Split,
            Key::Command('m') => Action::Maximize,
            Key::Command(n @ '1'..='4') => Action::Focus(
                u8::try_from(u32::from(n))
                    .unwrap_or(b'1')
                    .saturating_sub(b'0'),
            ),
            Key::Command('w') if self.panel.is_some() => Action::Dismiss,
            Key::Command('w') if !self.others.is_empty() => Action::Close(self.active.number),
            Key::Command('b') => Action::ToggleSidebar,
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

    fn busy(&self) -> bool {
        self.active.target.thread.is_some_and(|id| {
            self.jobs.contains_key(&id) || self.thread(id).is_some_and(|t| t.status == "running")
        })
    }

    fn act(&mut self, action: Action, tx: &mut Tx) {
        if self.pending.write || self.pending.quit {
            return;
        }
        match action {
            Action::ToggleSidebar => self.sidebar = !self.sidebar,
            Action::New => self.select(Target::blank(self.active.target.project), tx),
            Action::Select(target) => self.select(target, tx),
            Action::Earlier(id) => {
                let count = self.pages.entry(id).or_insert(128);
                *count = count.saturating_add(128).min(4096);
            }
            Action::Split => self.split(None, self.data.default_provider(), tx),
            Action::Focus(number) => self.focus_pane(number, tx),
            Action::Close(number) => self.close_pane(number, tx),
            Action::Maximize => {
                self.expanded = !self.expanded;
                tx.focus(self.active.prompt(), false);
            }
            Action::Choose(provider) => self.choose(provider, tx),
            Action::Show(panel) => self.show(panel, tx),
            Action::Dismiss => self.dismiss(tx),
            Action::Fill(value) => {
                self.active.draft.insert(&value);
                self.dismiss(tx);
            }
            Action::Reuse(index) => self.reuse(index, tx),
            Action::Submit => self.submit(),
            Action::Inspect => self.inspect(),
            Action::Launch(app) => {
                if let Some(root) = self.project().and_then(|p| p.roots.first()) {
                    self.write(Change::Launch(app, root.clone()));
                }
            }
            Action::Undo(id) => self.write(Change::Undo(id)),
            Action::Copy(id) => {
                if let Some(message) = self.message_by_id(id) {
                    tx.copy(message.body.clone());
                    self.note = Some("Copied to clipboard".into());
                }
            }
            Action::CopyModels => {
                if let Some(result) = &self.models {
                    tx.copy(result.clone());
                }
            }
            Action::Clear => self.note = None,
            Action::Preferences(settings) => self.write(Change::Settings(settings)),
            Action::Quit => self.quit(tx),
            Action::ConfirmQuit => tx.quit(),
            Action::Refresh => self.refresh(),
            Action::Stop => {
                if let Some(job) = self.active.target.thread.and_then(|id| self.jobs.get(&id)) {
                    job.stop();
                }
            }
            Action::Browse => self.browse(tx),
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
            .take(4)
            .flatten()
            .find(|m| m.id == id)
    }

    fn quit(&mut self, tx: &mut Tx) {
        if self.jobs.is_empty()
            && self.drafts.is_empty()
            && self.active.draft.text.is_empty()
            && self.others.values().all(|p| p.draft.text.is_empty())
            && self.panel.is_none()
        {
            tx.quit();
        } else {
            if self.panel != Some(Panel::Quit) {
                self.prior = self.panel;
            }
            self.panel = Some(Panel::Quit);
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
        if self.pending.read != Read::Idle {
            self.pending.read = Read::Stale;
            return;
        }
        let Some(worker) = &self.worker else { return };
        match worker.refresh(self.ids()) {
            Ok(()) => self.pending.read = Read::Active,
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

    fn persisted(&mut self, error: Option<String>) {
        self.saving = false;
        if let Some(message) = error {
            self.note = Some(message);
        }
        if self.queued.take().is_some() {
            self.persist();
        }
    }

    fn receive(&mut self, event: Event, tx: &mut Tx) {
        match event {
            Event::Review(id, value) => {
                self.pending.review = None;
                if id == self.active.target.project {
                    self.review = Some(value);
                } else if self.panel == Some(Panel::Changes) {
                    self.inspect();
                }
            }
            Event::Loaded(result) => self.loaded(result),
            Event::Changed(result) => {
                self.pending.write = false;
                match result {
                    Ok(done) => self.changed(done, tx),
                    Err(error) => self.note = Some(error),
                }
            }
            Event::Delta(id, text) => {
                if let Some(job) = self.jobs.get_mut(&id)
                    && job.output.len() < 1_048_576
                {
                    job.output.push_str(&text);
                }
            }
            Event::Finished(id, error) => self.finished(id, error, tx),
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
            Event::Results(result) => {
                self.pending.search = false;
                self.models = Some(result.unwrap_or_else(|error| error));
            }
            Event::Failed(error) => self.note = Some(error),
            Event::Sources => {
                if let Some(worker) = &mut self.worker {
                    worker.subscribe();
                }
                self.refresh();
            }
            Event::Refresh => self.refresh(),
            Event::Persisted(error) => self.persisted(error),
        }
    }

    fn finished(&mut self, id: i64, error: Option<String>, tx: &mut Tx) {
        if let Some(job) = self.jobs.remove(&id)
            && let Some(error) = error
            && !job.stopping()
        {
            let retry = (1..=4).find(|n| {
                self.pane(*n)
                    .is_some_and(|p| p.target.thread == Some(id) && p.draft.text.is_empty())
            });
            if let Some(number) = retry
                && let Some(pane) = self.pane_mut(number)
            {
                pane.draft = TextEdit::new(job.prompt);
                self.note = Some(format!("Pane {number} has its draft ready to retry."));
                if self.active.number == number && self.panel.is_none() {
                    tx.focus(self.active.prompt(), false);
                }
            } else {
                self.note = Some(error);
            }
        }
        self.refresh();
    }

    fn loaded(&mut self, result: Result<Box<Data>, String>) {
        if std::mem::take(&mut self.pending.read) == Read::Stale {
            self.refresh();
            return;
        }
        match result {
            Ok(data) => {
                if data.settings.provider != self.data.settings.provider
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
            Done::Saved => (),
            Done::Preferences => self.panel = Some(Panel::Settings),
            Done::Start(id, prompt) => {
                let Some(worker) = &self.worker else { return };
                let unchanged = self.active.draft.text == prompt;
                match worker.run(id, prompt) {
                    Ok(job) => {
                        self.jobs.insert(id, job);
                        if unchanged {
                            self.active.draft.clear();
                        }
                        self.active.target.thread = Some(id);
                        self.active.target.parent = None;
                        self.persist();
                        tx.scroll_to_bottom_instant(format!(
                            "pane-{}/conversation",
                            self.active.number
                        ));
                    }
                    Err(error) => self.note = Some(error.to_string()),
                }
            }
        }
        self.refresh();
        if self.panel.is_none() {
            tx.focus(self.active.prompt(), false);
        }
    }
}
