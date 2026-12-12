use crate::{Target, theme};
use notify::{EventKind, RecursiveMode, Watcher};
use omarchycode::{Message, Snapshot, Store};
use rune::Waker;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Debug, Clone)]
pub struct Data {
    pub settings: omarchycode::Settings,
    pub colors: theme::Colors,
    pub overview: Snapshot,
    pub profiles: Vec<omarchycode::Profile>,
    pub histories: BTreeMap<i64, History>,
}

#[derive(Debug, Clone)]
pub struct History {
    pub before: Option<i64>,
    pub older: Option<i64>,
    pub messages: Vec<Message>,
}

impl Data {
    pub fn default_provider(&self) -> String {
        let available = &self.overview.providers;
        self.settings
            .provider
            .as_ref()
            .filter(|name| available.iter().any(|p| p.name == **name))
            .cloned()
            .or_else(|| available.first().map(|p| p.name.clone()))
            .unwrap_or_default()
    }

    pub fn read(store: &Store, windows: &[(i64, Option<i64>)]) -> omarchycode::Result<Self> {
        let mut histories = BTreeMap::new();
        for &(id, before) in windows.iter().take(crate::layout::SLOTS.len()) {
            let (messages, older) = store.desktop_page(id, before)?;
            histories.insert(
                id,
                History {
                    before,
                    older,
                    messages,
                },
            );
        }
        let settings = store.settings()?;
        Ok(Self {
            overview: store.snapshot()?,
            profiles: store.configured()?,
            colors: theme::Colors::current(&settings.theme),
            settings,
            histories,
        })
    }
}

#[derive(Debug, Clone)]
pub enum App {
    Terminal,
    T3,
}

impl App {
    fn launch(&self, root: &str) -> omarchycode::Result<()> {
        use std::process::Command;
        let mut command = match self {
            Self::Terminal if cfg!(target_os = "macos") => {
                let mut cmd = Command::new("open");
                cmd.args(["-a", "Terminal", root]);
                cmd
            }
            Self::Terminal => Command::new("xdg-terminal-exec"),
            Self::T3 => {
                let mut cmd = Command::new("t3");
                cmd.args(["app", root]);
                cmd
            }
        };
        let mut child = command.current_dir(root).spawn()?;
        std::thread::Builder::new().spawn(move || {
            let _status = child.wait();
        })?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub enum Change {
    Launch(App, i64, String),
    Checkout(i64, Option<String>, Box<omarchycode::github::Pull>),
    Delegate(i64, String, omarchycode::Delegation),
    Collect(i64, i64, i64, i64),
    LinkPull(i64, String, u64),
    Worktree(i64, String, Option<String>),
    Scope(Target, String, Option<String>),
    Project(String, Vec<String>),
    Profile(Box<crate::profiles::Update>),
    Test(omarchycode::Profile),
    Enable(String, bool),
    Decide(i64, String, bool),
    Settings(omarchycode::Settings),
    Folder(i64, String),
    Revise(i64, i64, Option<String>),
    Redo(i64, i64),
    Branch(i64, i64, String, bool),
    Tree(i64, i64),
    Start(Target, String, String),
    Model(Target, String, Option<String>),
    Link(Target, Box<omarchycode::ModelLink>, String),
}

#[derive(Debug, Clone)]
pub enum Done {
    Open(i64),
    Branch(Box<omarchycode::Thread>, Option<String>),
    Tree(Vec<omarchycode::Branch>),
    Saved,
    Linked,
    Delegated(Box<omarchycode::Thread>),
    Collected(i64, Box<omarchycode::ChildReply>),
    Published(String),
    GithubLinks(Vec<omarchycode::github::LinkedItem>),
    Preferences,
    Start(i64, String),
    Configured(i64),
    Tested(omarchycode::Profile),
}

fn scope(
    store: &Store,
    target: Target,
    provider: &str,
    folder: Option<&str>,
) -> omarchycode::Result<Done> {
    let thread = if let Some(id) = target.thread {
        store.set_folder(id, folder)?;
        id
    } else {
        store.thread_in_folder(target.project, provider, target.parent, folder)?
    };
    Ok(Done::Configured(thread))
}

fn set_model(
    store: &Store,
    target: Target,
    provider: &str,
    model: Option<&str>,
) -> omarchycode::Result<Done> {
    let id = if let Some(id) = target.thread {
        store.set_model(id, model)?;
        id
    } else {
        store.thread_with_model(target.project, provider, target.parent, model)?
    };
    Ok(Done::Configured(id))
}

impl Change {
    fn workspace(self, store: &Store) -> omarchycode::Result<Done> {
        match self {
            Self::Delegate(parent, provider, options) => {
                let id = store.delegate(parent, &provider, &options)?;
                return Ok(Done::Delegated(Box::new(store.thread_by_id(id)?)));
            }
            Self::Collect(parent, child, id, version) => {
                let reply = store.collect_child(parent, child, Some((id, version)))?;
                return Ok(Done::Collected(
                    store.thread_by_id(parent)?.project,
                    Box::new(reply),
                ));
            }
            Self::Checkout(project, folder, pull) => {
                return store
                    .github_worktree(project, folder.as_deref(), &pull)
                    .map(Done::Open);
            }
            Self::LinkPull(thread, repo, number) => {
                store.link_alert(thread, &repo, &format!("pr:{number}"))?;
                return Ok(Done::Linked);
            }
            Self::Launch(app, project, root) => {
                store.verify_directory(project, &root)?;
                app.launch(&root)?;
            }
            Self::Worktree(project, branch, folder) => {
                return store
                    .worktree_in(project, &branch, folder.as_deref())
                    .map(Done::Open);
            }
            _ => {
                return Err(omarchycode::Error::Invalid(
                    "Unknown workspace action".into(),
                ));
            }
        }
        Ok(Done::Saved)
    }
    fn apply(self, store: &Store) -> omarchycode::Result<Done> {
        match self {
            Self::Settings(settings) => {
                store.save_settings(&settings)?;
                return Ok(Done::Preferences);
            }
            action @ (Self::Checkout(..)
            | Self::LinkPull(..)
            | Self::Launch(..)
            | Self::Worktree(..)
            | Self::Delegate(..)
            | Self::Collect(..)) => return action.workspace(store),
            Self::Scope(target, provider, folder) => {
                return scope(store, target, &provider, folder.as_deref());
            }
            Self::Profile(update) => {
                store.save_profile(update.previous.as_ref(), update.next)?;
                return Ok(Done::Preferences);
            }
            Self::Test(profile) => {
                profile.test()?;
                return Ok(Done::Tested(profile));
            }
            Self::Decide(id, ticket, allow) => store.decide(id, &ticket, allow)?,
            Self::Enable(name, enabled) => {
                store.set_enabled(&name, enabled)?;
                return Ok(Done::Preferences);
            }
            Self::Project(name, roots) => return store.project(&name, &roots).map(Done::Open),
            Self::Folder(project, path) => store.add_root(project, &path)?,
            Self::Tree(id, after) => return store.branches(id, after).map(Done::Tree),
            Self::Redo(id, version) => store.redo(id, Some(version))?,
            Self::Branch(id, version, text, resend) => {
                let start = store.branch(id, Some(version), Some(&text), resend)?;
                return Ok(Done::Branch(
                    Box::new(store.thread_by_id(start.thread)?),
                    start.prompt,
                ));
            }
            Self::Revise(id, version, body) => {
                store.revise_if_unchanged(id, version, body.as_deref())?;
            }
            Self::Link(target, link, model) => {
                return store
                    .choose_model(&link, target, &model)
                    .map(Done::Configured);
            }
            Self::Model(t, p, m) => return set_model(store, t, &p, m.as_deref()),
            Self::Start(target, provider, prompt) => {
                return start(store, target, &provider, prompt);
            }
        }
        Ok(Done::Saved)
    }
}

pub enum Search {
    Threads,
    Prompts,
    Models(Target, String),
}

pub enum Event {
    Changed(Result<Done, String>),
    Loaded(Result<Box<Data>, String>),
    Github(Box<crate::github::Response>),
    Inbox(Box<Result<crate::inbox::Response, String>>),
    Review(i64, Option<String>, String),
    Delta(i64, String),
    Report(i64, String),
    Permission(i64, Option<omarchycode::Permission>),
    Finished(i64, Option<String>),
    Results(Target, String, Result<omarchycode::Comparison, String>),
    Found(Result<Vec<i64>, String>),
    Matches(Result<Vec<String>, String>),
    History(i64, i64, Result<omarchycode::Revision, String>),
    Refresh,
    Sources,
    Persisted(Option<String>),
    Failed(String),
}

#[derive(Clone)]
struct Inbox {
    sender: SyncSender<Event>,
    wake: Waker,
}

impl Inbox {
    fn send(&self, event: Event) -> bool {
        if self.sender.send(event).is_err() {
            return false;
        }
        (self.wake)();
        true
    }
}

pub struct Worker {
    store: Store,
    inbox: Inbox,
    pub events: Receiver<Event>,
    watcher: Option<notify::RecommendedWatcher>,
}

pub struct Job {
    cancel: Arc<AtomicBool>,
    pub prompt: String,
    pub output: String,
    pub permission: Option<omarchycode::Permission>,
    pub handle: std::thread::JoinHandle<()>,
}

impl Job {
    pub fn live_text(&self) -> &str {
        if !self.output.is_empty() {
            &self.output
        } else if self.stopping() {
            "Stopping…"
        } else {
            "Working…"
        }
    }
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Release);
    }
    pub fn stopping(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }
}

impl Worker {
    pub fn new(store: Store, wake: Waker) -> Self {
        let (sender, events) = mpsc::sync_channel(64);
        let inbox = Inbox { sender, wake };
        let mut worker = Self {
            store,
            inbox,
            events,
            watcher: None,
        };
        worker.subscribe();
        worker
    }

    pub fn subscribe(&mut self) {
        match subscribe(&self.store, self.inbox.clone()) {
            Ok(watcher) => self.watcher = Some(watcher),
            Err(error) => {
                if self
                    .inbox
                    .sender
                    .try_send(Event::Failed(format!("Live refresh unavailable. {error}")))
                    .is_ok()
                {
                    (self.inbox.wake)();
                }
            }
        }
    }

    pub fn task(&self, work: impl FnOnce(&Store) -> Event + Send + 'static) -> std::io::Result<()> {
        let store = self.store.clone();
        let inbox = self.inbox.clone();
        std::thread::Builder::new().spawn(move || {
            inbox.send(work(&store));
        })?;
        Ok(())
    }

    pub fn refresh(&self, windows: Vec<(i64, Option<i64>)>) -> std::io::Result<()> {
        self.task(move |store| {
            Event::Loaded(
                Data::read(store, &windows)
                    .map(Box::new)
                    .map_err(|e| e.to_string()),
            )
        })
    }

    pub fn review(&self, project: i64, folder: Option<String>) -> std::io::Result<()> {
        self.task(move |store| {
            let diff = store
                .review_folder(project, folder.as_deref())
                .unwrap_or_else(|e| e.to_string());
            Event::Review(project, folder, diff)
        })
    }

    pub fn layout(&self, ids: Vec<i64>) -> std::io::Result<()> {
        self.task(move |store| {
            Event::Persisted(store.save_layout(&ids).err().map(|e| e.to_string()))
        })
    }

    pub fn write(&self, change: Change) -> std::io::Result<()> {
        self.task(move |store| Event::Changed(change.apply(store).map_err(|e| e.to_string())))
    }

    pub fn history(&self, id: i64, version: i64, depth: u32) -> std::io::Result<()> {
        self.task(move |store| {
            Event::History(
                id,
                version,
                store
                    .revision(id, version, depth)
                    .map_err(|e| e.to_string()),
            )
        })
    }

    pub fn search(&self, query: String, mode: Search) -> std::io::Result<()> {
        self.task(move |store| match mode {
            Search::Models(target, provider) => {
                let result = store
                    .compare_models(&query)
                    .and_then(|list| store.model_choices(&provider, list));
                Event::Results(target, provider, result.map_err(|e| e.to_string()))
            }
            Search::Threads => Event::Found(store.find_threads(&query).map_err(|e| e.to_string())),
            Search::Prompts => Event::Matches(store.prompts(&query).map_err(|e| e.to_string())),
        })
    }

    pub fn run(&self, id: i64, prompt: String) -> std::io::Result<Job> {
        let store = self.store.clone();
        let inbox = self.inbox.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&cancel);
        let input = prompt.clone();
        let handle = std::thread::Builder::new()
            .name(format!("agent-{id}"))
            .spawn(move || {
                if let Some(report) = store.local_command(id, &input) {
                    inbox.send(Event::Report(id, report));
                    return;
                }
                let result = store.run_notified(
                    id,
                    &input,
                    &signal,
                    (
                        |_| {},
                        |chunk| {
                            let event = match chunk {
                                omarchycode::Output::Permission(request) => {
                                    Event::Permission(id, request.cloned())
                                }
                                _ => Event::Delta(id, chunk.display()),
                            };
                            if !inbox.send(event) {
                                signal.store(true, Ordering::Release);
                            }
                        },
                    ),
                );
                inbox.send(Event::Finished(id, result.err().map(|e| e.to_string())));
            })?;
        Ok(Job {
            cancel,
            prompt,
            output: String::new(),
            permission: None,
            handle,
        })
    }
}

fn subscribe(store: &Store, inbox: Inbox) -> notify::Result<notify::RecommendedWatcher> {
    let files = store.watched_files().unwrap_or_default();
    let mut dirs = std::collections::BTreeSet::new();
    dirs.insert(store.directory().to_owned());
    for dir in files
        .iter()
        .take(66)
        .filter_map(|path| path.parent())
        .filter(|dir| dir.is_dir())
    {
        dirs.insert(dir.to_owned());
    }
    if let Some(path) = theme::path() {
        for dir in path.ancestors().skip(1).take(3).filter(|dir| dir.is_dir()) {
            dirs.insert(dir.to_owned());
        }
    }
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        let update = match result {
            Ok(event) if matches!(event.kind, EventKind::Access(_)) => return,
            Ok(event) if event.paths.iter().take(32).any(|p| is_source(p)) => Event::Sources,
            Ok(event)
                if event.paths.iter().take(32).any(|path| {
                    matches!(
                        path.file_name().and_then(|s| s.to_str()),
                        Some("colors.toml" | "state.db")
                    ) || files.contains(path)
                }) =>
            {
                Event::Refresh
            }
            Ok(_) => return,
            Err(error) => Event::Failed(error.to_string()),
        };
        if inbox.sender.try_send(update).is_ok() {
            (inbox.wake)();
        }
    })?;
    for dir in dirs.iter().take(70) {
        watcher.watch(dir, RecursiveMode::NonRecursive)?;
    }
    Ok(watcher)
}

fn is_source(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|s| s.to_str()),
        Some("current" | "theme" | "providers.json" | "provider-change")
    )
}

fn start(
    store: &Store,
    target: Target,
    provider: &str,
    prompt: String,
) -> omarchycode::Result<Done> {
    let thread = match target.thread {
        Some(id) => id,
        None => store.thread(target.project, provider, target.parent)?,
    };
    Ok(Done::Start(thread, prompt))
}
