use crate::{Target, theme};
use notify::{EventKind, RecursiveMode, Watcher};
use omarchycode::{Message, Snapshot, Store};
use rune::Waker;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Debug, Clone)]
pub struct Data {
    pub groups: BTreeMap<i64, String>,
    pub interface: Result<omarchycode::interface::Snapshot, String>,
    pub settings: omarchycode::Settings,
    pub colors: theme::Colors,
    pub overview: Snapshot,
    pub profiles: Vec<omarchycode::Profile>,
    /// The linked `ChatGPT` accounts.
    pub usage: Vec<omarchycode::UsageAccount>,
    /// The accounts of the other providers that can hold several.
    pub accounts: Vec<omarchycode::UsageAccount>,
    pub harness: BTreeMap<String, bool>,
    /// How far agents may go without asking.
    pub reach: omarchycode::Reach,
    pub goals: BTreeMap<i64, omarchycode::goal::Goal>,
    /// Threads that live on another computer, and their projects.
    pub copies: omarchycode::away::Copies,
    /// The task lists on screen, by thread.
    pub tasks: BTreeMap<i64, Vec<omarchycode::tasks::Task>>,
    pub task_rules: omarchycode::tasks::Rules,
    pub lab: omarchycode::lab::Lab,
    switches: BTreeMap<omarchycode::switches::Switch, i64>,
    /// The agents' rooms, each with its newest message.
    pub rooms: Vec<omarchycode::around::Said>,
    /// Threads whose next prompt goes without history.
    pub lab_alone: std::collections::BTreeSet<i64>,
    /// What may stop the next goal.
    pub goal_rules: omarchycode::goal::Rules,
    /// The `sudo` password is saved.
    pub password: bool,
    /// Whether agents may see and change this app.
    pub control: bool,
    pub notices: Vec<omarchycode::notices::Notice>,
    pub fallback: omarchycode::fallback::State,
    pub histories: BTreeMap<i64, History>,
    /// This workspace's identity, which thread links carry.
    pub workspace: Option<u128>,
    /// What the sidebar tells about each thread.
    pub sidebar: omarchycode::threads::Sidebar,
    /// Projects that stand for no project.
    pub loose: std::collections::BTreeSet<i64>,
    /// Threads on paired computers.
    pub elsewhere: Vec<omarchycode_remote::Elsewhere>,
    /// Whether new threads of T3 Code arrive here.
    pub follow: omarchycode::Follow,
    /// Servers and skills agents start without.
    pub tools_off: std::collections::BTreeSet<omarchycode::tools::Tool>,
}

impl Default for Data {
    /// What shows when the workspace cannot be read.
    fn default() -> Self {
        let settings = omarchycode::Settings::default();
        Self {
            groups: BTreeMap::new(),
            interface: Err("Workspace unavailable".into()),
            colors: crate::theme::Colors::current(&settings.theme),
            settings,
            profiles: vec![],
            usage: Vec::new(),
            accounts: Vec::new(),
            harness: BTreeMap::new(),
            reach: omarchycode::Reach::default(),
            password: false,
            goals: BTreeMap::new(),
            copies: omarchycode::away::Copies::default(),
            goal_rules: omarchycode::goal::Rules::default(),
            tasks: BTreeMap::new(),
            task_rules: omarchycode::tasks::Rules::default(),
            lab: omarchycode::lab::Lab::default(),
            switches: BTreeMap::new(),
            rooms: Vec::new(),
            lab_alone: std::collections::BTreeSet::new(),
            control: true,
            notices: Vec::new(),
            fallback: omarchycode::fallback::State::default(),
            overview: Snapshot {
                projects: Vec::new(),
                threads: Vec::new(),
                providers: Vec::new(),
                prompts: Vec::new(),
            },
            histories: BTreeMap::new(),
            workspace: None,
            sidebar: omarchycode::threads::Sidebar::default(),
            loose: std::collections::BTreeSet::new(),
            elsewhere: Vec::new(),
            follow: omarchycode::Follow::default(),
            tools_off: std::collections::BTreeSet::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct History {
    pub transfers: BTreeMap<i64, omarchycode::Transfer>,
    pub prompts: BTreeMap<i64, omarchycode::PromptModel>,
    pub before: Option<i64>,
    pub older: Option<i64>,
    pub messages: Vec<Message>,
    pub anchors: Vec<i64>,
    /// How far this thread's agents go.
    pub reach: omarchycode::Reach,
    pub firsts: BTreeMap<i64, omarchycode::FirstRequest>,
    pub metrics: omarchycode::meter::Metrics,
    pub story: Vec<omarchycode::story::Happened>,
    pub edits: BTreeMap<String, omarchycode::Edits>,
    pub times: BTreeMap<i64, i64>,
    /// What the thread switched to when an account ran out.
    pub switches: Vec<omarchycode::fallback::Note>,
}

impl History {
    pub fn read(store: &Store, id: i64, before: Option<i64>) -> omarchycode::Result<Self> {
        let (messages, older) = store.desktop_page(id, before)?;
        Ok(Self {
            transfers: store.transfers(id, before)?,
            prompts: store.prompt_models(id, before)?,
            before,
            older,
            reach: store.thread_reach(id)?,
            anchors: if before.is_some() || older.is_some() {
                store.turn_anchors(id)?
            } else {
                Vec::new()
            },
            firsts: store.first_requests(id)?,
            metrics: store.thread_metrics(id)?,
            story: store.story(id)?,
            edits: store.turn_edits(id)?,
            times: store.message_times(id)?,
            switches: store.fallback_notes(id)?,
            messages,
        })
    }
}

impl Data {
    pub fn switch(&self, switch: omarchycode::switches::Switch) -> i64 {
        let set = self.switches.get(&switch);
        set.copied().unwrap_or_else(|| switch.start())
    }

    /// A new thread in the first project, where the window starts.
    pub fn blank_target(&self) -> Target {
        Target::blank(self.overview.projects.first().map_or(1, |p| p.id))
    }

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
            // Another window may have deleted a thread this one still shows.
            if store.thread_by_id(id).is_ok() {
                histories.insert(id, History::read(store, id, before)?);
            }
        }
        let settings = store.settings()?;
        let mut overview = store.snapshot()?;
        for id in histories.keys().take(crate::layout::SLOTS.len()) {
            if !overview.threads.iter().any(|t| t.id == *id) {
                overview.threads.push(store.thread_by_id(*id)?);
            }
        }
        let copies = store.copies()?;
        let mut loose = store.loose_projects(&overview.projects);
        loose.extend(&copies.loose);
        Ok(Self {
            loose,
            copies,
            overview,
            groups: store.groups()?,
            interface: store.interface().map_err(|e| e.to_string()),
            profiles: store.configured()?,
            usage: store.codex_usage().unwrap_or_default(),
            accounts: store.other_usage().unwrap_or_default(),
            harness: store.harness_modes()?,
            reach: store.reach()?,
            password: omarchycode::access::password_saved(),
            goals: store.goals()?.into_iter().map(|g| (g.thread, g)).collect(),
            goal_rules: store.goal_rules()?,
            tasks: store.task_lists()?,
            task_rules: store.task_rules()?,
            lab: store.lab()?,
            switches: store.switches()?,
            rooms: store.rooms()?,
            lab_alone: store.lab_alone()?,
            control: store.agent_control()?,
            notices: store.notices()?,
            fallback: store.fallback_state()?,
            colors: theme::Colors::current(&settings.theme),
            settings,
            histories,
            workspace: store.workspace_id().ok(),
            sidebar: store.sidebar()?,
            elsewhere: omarchycode_remote::elsewhere(store).unwrap_or_default(),
            follow: store.following()?,
            tools_off: store.tools_off()?,
        })
    }
}

/// What the composer's menu read for the word at the caret.
pub enum Found {
    Files(String, Result<Vec<crate::suggest::Entry>, String>),
    Pulls(i64, Result<Vec<omarchycode::github::forge::Item>, String>),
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
    Handoff(i64, String, String, Option<String>, Option<String>),
    ImportCodex,
    Rewind(i64, String),
    Files(crate::files::Task),
    Launch(App, i64, String),
    Checkout(i64, Option<String>, Box<omarchycode::github::Pull>),
    Collect(i64, i64, i64, i64),
    LinkPull(i64, String, u64),
    Worktree(i64, String, Option<String>),
    Scope(Target, String, Option<String>),
    Project(String, Vec<String>),
    Repository(String, String, Option<String>),
    Profile(Box<crate::profiles::Update>),
    /// Another sign-in for a provider's command, under a name.
    NewAccount(&'static str, String),
    RemoveAccount(String),
    Test(omarchycode::Profile),
    Enable(String, bool),
    Harness(String, bool),
    Reach(omarchycode::Reach),
    /// One thread's access, or a blank pane's.
    Level(Target, String, omarchycode::Reach),
    Goal(crate::goals::Input),
    Task(crate::tasks::Op),
    Lab(crate::lab::Input),
    /// A send on the model Auto chose for it.
    Auto(Target, Box<omarchycode::interface::Preset>, Submission),
    /// Allow a command, and every later one in its thread.
    Trust(i64, String),
    Control(bool),
    Decide(i64, String, bool),
    Welcome(omarchycode::Settings),
    Settings(omarchycode::Settings),
    Folder(i64, String),
    Revise(i64, i64, Option<String>),
    Redo(i64, i64),
    Snapshot(i64, Option<i64>),
    ProjectEdit(omarchycode::Project, String, String),
    Branch(i64, i64, Option<String>, bool),
    Tree(i64, i64, Option<i64>),
    Organizer(Target, String),
    Start(Target, String, Submission),
    Pick(Target, String, Option<String>, Option<String>),
    Speed(Target, String, bool),
    /// A send that meets an account out of usage.
    Fallback(Box<crate::fallback::Plan>),
    FallbackOrder(omarchycode::fallback::Settings),
}

#[derive(Debug, Clone)]
pub enum Done {
    Imported(Vec<String>),
    Rewound(Box<omarchycode::Thread>),
    Files(crate::files::Applied),
    Open(i64),
    Branch(Box<omarchycode::Thread>, omarchycode::BranchStart),
    Tree(crate::branches::Tree),
    Saved,
    Collected(i64, Box<omarchycode::ChildReply>),
    Published(String),
    GithubLinks(i64, Vec<omarchycode::github::LinkedItem>),
    Preferences,
    Account(omarchycode::Profile),
    Organizer(Box<omarchycode::Thread>),
    Start(i64, Submission),
    /// A send that moved to another account first.
    Switched(i64, String, Submission),
    Configured(i64),
    Picked(i64, String),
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

impl Change {
    fn workspace(self, store: &Store) -> omarchycode::Result<Done> {
        match self {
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
                let words = "Actions failures for this PR will go to this thread.";
                return Ok(Done::Published(words.into()));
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
    fn profile_edit(self, store: &Store) -> omarchycode::Result<Done> {
        match self {
            Self::ImportCodex => store.import_codex().map(Done::Imported),
            Self::NewAccount(provider, name) => {
                store.create_account(provider, &name).map(Done::Account)
            }
            Self::RemoveAccount(name) => {
                store.remove_account(&name)?;
                Ok(Done::Preferences)
            }
            Self::Scope(t, p, root) => scope(store, t, &p, root.as_deref()),
            Self::Profile(update) => {
                store.save_profile(update.previous.as_ref(), update.next)?;
                Ok(Done::Preferences)
            }
            Self::Test(profile) => {
                profile.test()?;
                Ok(Done::Tested(profile))
            }
            _ => Err(omarchycode::Error::Invalid("Unknown profile change".into())),
        }
    }
    /// A switch or a list in Settings, which stays open.
    fn toggle(self, store: &Store) -> omarchycode::Result<Done> {
        match self {
            Self::Harness(command, lean) => store.set_harness_lean(&command, lean)?,
            Self::Reach(reach) => store.set_reach(reach)?,
            Self::Control(on) => store.set_agent_control(on)?,
            Self::Goal(input) => input.apply(store)?,
            Self::Task(op) => op.apply(store)?,
            Self::Lab(input) => input.apply(store)?,
            Self::Enable(name, enabled) => store.set_enabled(&name, enabled)?,
            Self::FallbackOrder(s) => store.save_fallback(&s)?,
            _ => return Err(omarchycode::Error::Invalid("Unknown setting".into())),
        }
        Ok(Done::Preferences)
    }
    fn apply(self, store: &Store) -> omarchycode::Result<Done> {
        match self {
            Self::Files(task) => return task.apply(store).map(Done::Files),
            Self::Rewind(id, turn) => {
                return store.rewind(id, &turn).map(Box::new).map(Done::Rewound);
            }
            Self::Welcome(settings) => store.save_settings(&settings)?,
            Self::Settings(settings) => {
                return store.save_settings(&settings).map(|()| Done::Preferences);
            }
            action @ (Self::Checkout(..)
            | Self::LinkPull(..)
            | Self::Launch(..)
            | Self::Worktree(..)
            | Self::Collect(..)) => return action.workspace(store),
            edit @ (Self::ImportCodex
            | Self::NewAccount(..)
            | Self::RemoveAccount(_)
            | Self::Scope(..)
            | Self::Profile(..)
            | Self::Test(..)) => return edit.profile_edit(store),
            Self::Decide(id, ticket, allow) => store.decide(id, &ticket, allow)?,
            Self::Trust(id, ticket) => {
                store.set_thread_reach(id, Some(omarchycode::Reach::Sudo))?;
                store.decide(id, &ticket, true)?;
            }
            switch @ (Self::Harness(..)
            | Self::Reach(_)
            | Self::Control(_)
            | Self::Goal(_)
            | Self::Task(_)
            | Self::Lab(_)
            | Self::Enable(..)
            | Self::FallbackOrder(_)) => return switch.toggle(store),
            Self::Repository(parent, name, remote) => {
                return store
                    .new_repository(&parent, &name, remote.as_deref())
                    .map(Done::Open);
            }
            Self::Project(name, roots) => return store.project(&name, &roots).map(Done::Open),
            Self::Folder(project, path) => store.add_root(project, &path)?,
            Self::Tree(id, after, before) => {
                return crate::branches::Tree::read(store, id, after, before).map(Done::Tree);
            }
            Self::Redo(id, version) => store.redo(id, Some(version))?,
            task @ (Self::Organizer(..)
            | Self::ProjectEdit(..)
            | Self::Snapshot(..)
            | Self::Branch(..)) => return task.organize(store),
            Self::Revise(id, version, body) => {
                store.revise_if_unchanged(id, version, body.as_deref())?;
            }
            choice @ (Self::Handoff(..) | Self::Pick(..) | Self::Speed(..) | Self::Level(..)) => {
                return choice.choose(store);
            }
            Self::Start(t, p, prompt) => return start(store, t, &p, prompt),
            Self::Fallback(plan) => return plan.apply(store),
            Self::Auto(target, stop, prompt) => return send_on(store, target, &stop, prompt),
        }
        Ok(Done::Saved)
    }
    /// Model, effort and speed choices for a thread.
    fn choose(self, store: &Store) -> omarchycode::Result<Done> {
        match self {
            Self::Handoff(id, original, p, m, e) => store
                .handoff(id, &original, &p, (m.as_deref(), e.as_deref()))
                .map(|id| Done::Picked(id, p)),
            Self::Pick(t, p, m, e) => store
                .configure_model(t, &p, m.as_deref(), e.as_deref())
                .map(|id| Done::Picked(id, p)),
            Self::Speed(t, p, fast) => store.set_speed(t, &p, fast).map(|id| Done::Picked(id, p)),
            Self::Level(t, p, reach) => {
                let id = store.choose_reach(t, &p, reach)?;
                Ok(if t.thread.is_some() {
                    Done::Preferences
                } else {
                    Done::Configured(id)
                })
            }
            _ => Err(omarchycode::Error::Invalid("Unknown model choice".into())),
        }
    }
}

pub enum Search {
    Threads,
    Prompts,
}

pub(crate) enum Event {
    Usage,
    Fallback(Box<crate::fallback::Reply>),
    Drafts(Result<crate::drafts::Reply, String>),
    Suggest(Found),
    Habits(Box<crate::habits::Counted>),
    Keep(crate::keep::Reply),
    Root(crate::access::Reply),
    Sync(crate::sync::Reply),
    Twofa(crate::twofa::Reply),
    Abilities(
        crate::abilities::Key,
        Box<omarchycode::abilities::Abilities>,
    ),
    Experiment(Box<crate::experiments::Reply>),
    Voices(Result<Vec<crate::speech::voice::Voice>, String>),
    /// A transcript for a pane, or why there is none.
    Dictated(u8, Result<String, String>),
    Reset(crate::limits::Reply),
    Statistics(
        omarchycode::statistics::Range,
        Box<Result<omarchycode::statistics::Statistics, String>>,
    ),
    ThreadMatches(Option<crate::find::Matches>),
    Preview(i64, i64, Option<omarchycode::TurnPreview>),
    Update(crate::update::Reply),
    Library(Result<crate::library::Reply, String>),
    Files(Box<crate::recovery::Reply>),
    Devices(Box<crate::devices::Response>),
    Discovery(
        Box<omarchycode::Profile>,
        Result<Vec<crate::picker::Choice>, String>,
    ),
    Challenge(Arc<AtomicBool>, omarchycode::Challenge),
    Account(Arc<AtomicBool>, Box<crate::accounts::Response>),
    /// Whether someone is signed in to an account that was checked quietly.
    Access(String, Option<omarchycode::AccountStatus>),
    Catalog(
        Vec<omarchycode::Profile>,
        crate::picker::Catalog,
        crate::picker::Defaults,
    ),
    Actions(Box<crate::actions::Response>),
    Skills(Box<crate::actions::skills::Loaded>),
    Changed(Result<Done, String>),
    Loaded(Result<Box<Data>, String>),
    Github(Box<crate::github::Response>),
    GithubViews(Box<crate::github::ViewReply>),
    Forge(Box<crate::forge::Reply>),
    Inbox(Box<Result<crate::inbox::Response, String>>),
    Review(i64, Option<String>, String),
    Stream(i64, crate::work::Update),
    Tools(i64, crate::work::Details),
    Outside(i64, crate::work::Running),
    Thread(crate::threads::Reply),
    QuoteLocation(u64, Result<Option<i64>, String>),
    Report(i64, String),
    Permission(i64, Option<omarchycode::Permission>),
    Finished(i64, Option<String>),
    Scores(crate::models::scores::Update),
    Lab(i64, omarchycode::lab::Preview),
    Tasks(i64, Box<omarchycode::tasks::Overview>),
    Found(Result<Vec<i64>, String>),
    Matches(Result<Vec<String>, String>),
    History(i64, i64, Result<omarchycode::Revision, String>),
    Refresh,
    Sources,
    Persisted(Option<String>),
    Failed(String),
    /// What a task leaves for the window to do, and whether it glides.
    Then(bool, Then),
}

pub type Then = Box<dyn FnOnce(&mut crate::Studio, &mut rune::Tx) + Send>;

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

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Submission {
    /// Names a queued message, so a press lands on the one that was shown.
    #[serde(skip)]
    pub tag: crate::outbox::Tag,
    // Only the originating worker can acknowledge a send before its turn id arrives.
    #[serde(skip)]
    pub awaiting: Option<std::thread::ThreadId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery: Option<omarchycode::DeliveryTarget>,
    // A first send restores as a draft, never as an authorized follow-up.
    #[serde(skip)]
    first_target: Option<Box<omarchycode::DeliveryTarget>>,
    #[serde(skip)]
    pub reviewed: Option<omarchycode::CountReview>,
    /// Only follows an agent that was started on another computer.
    #[serde(skip)]
    pub listens: bool,
    /// How far it got on its way to another computer.
    #[serde(skip)]
    pub way: omarchycode_remote::Way,
    /// It may have arrived there. Then only the person sends it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doubt: Option<crate::guests::Doubt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty_draft: Option<String>,
    pub prompt: String,
    pub files: Vec<omarchycode::DraftFile>,
    pub quotes: Vec<omarchycode::Citation>,
    pub organizer: bool,
}

impl From<&Submission> for omarchycode::seat::Waiting {
    fn from(item: &Submission) -> Self {
        Self {
            prompt: item.prompt.clone(),
            files: item.files.clone(),
            quotes: item.quotes.clone(),
            // Without a destination it is looked at before it goes.
            delivery: item.delivery.clone().filter(|_| item.doubt.is_none()),
            empty_draft: item.empty_draft.clone(),
            organizer: item.organizer,
            doubt: item.doubt.clone(),
        }
    }
}

impl From<omarchycode::seat::Waiting> for Submission {
    fn from(item: omarchycode::seat::Waiting) -> Self {
        Self {
            tag: crate::outbox::Tag::default(),
            awaiting: None,
            delivery: item.delivery,
            first_target: None,
            reviewed: None,
            listens: false,
            way: omarchycode_remote::Way::default(),
            doubt: item.doubt,
            empty_draft: item.empty_draft,
            prompt: item.prompt,
            files: item.files,
            quotes: item.quotes,
            organizer: item.organizer,
        }
    }
}

impl Submission {
    /// Words the app sends by itself.
    pub fn plain(prompt: String, target: omarchycode::DeliveryTarget) -> Self {
        Self {
            tag: crate::outbox::Tag::default(),
            awaiting: None,
            delivery: None,
            first_target: Some(Box::new(target)),
            reviewed: None,
            listens: false,
            way: omarchycode_remote::Way::default(),
            doubt: None,
            empty_draft: None,
            prompt,
            files: Vec::new(),
            quotes: Vec::new(),
            organizer: false,
        }
    }

    pub fn new(pane: &crate::Pane, prompt: String) -> Self {
        Self {
            tag: crate::outbox::Tag::default(),
            awaiting: None,
            delivery: None,
            first_target: None,
            reviewed: None,
            listens: false,
            way: omarchycode_remote::Way::default(),
            doubt: None,
            empty_draft: None,
            prompt,
            files: pane.files.clone(),
            quotes: pane.citations(),
            organizer: pane.organizing(),
        }
    }

    fn execute(&self, store: &Store, id: i64, signal: &AtomicBool, inbox: &Inbox) {
        if let Some(review) = &self.reviewed {
            let result = store.run_reviewed_count(id, &self.prompt, review);
            let event = match result {
                Ok(report) => Event::Report(id, report),
                Err(error) => Event::Finished(id, Some(error.to_string())),
            };
            inbox.send(event);
            return;
        }
        if let Some(report) = store.local_command(id, &self.prompt) {
            inbox.send(Event::Report(id, report));
            return;
        }
        let emit = |chunk: omarchycode::Output<'_>| {
            if let Some(event) = crate::work::Update::event(id, chunk)
                && !inbox.send(event)
            {
                signal.store(true, Ordering::Release);
            }
        };
        let started = |turn| {
            if !inbox.send(Event::Stream(id, crate::work::Update::Start(turn))) {
                signal.store(true, Ordering::Release);
            }
        };
        let Some(target) = self.delivery.as_ref().or(self.first_target.as_deref()) else {
            inbox.send(Event::Finished(
                id,
                Some("Review the destination before sending.".into()),
            ));
            return;
        };
        let result = if self.organizer {
            store.run_organizer_for((id, Some(target)), &self.prompt, signal, (started, emit))
        } else {
            store.run_for(
                (id, Some(target)),
                (&self.prompt, &self.files, &self.quotes),
                signal,
                (started, emit),
            )
        };
        inbox.send(Event::Finished(id, result.err().map(|e| e.to_string())));
    }
}

pub struct Job {
    /// Opened once, when the window is saved and the message may go.
    pub gate: Option<mpsc::SyncSender<()>>,
    pub input: Submission,
    cancel: Arc<AtomicBool>,
    leave: Arc<AtomicBool>,
    pub live: crate::work::Live,
    pub expanded: bool,
    pub permission: Option<omarchycode::Permission>,
    pub handle: std::thread::JoinHandle<()>,
}

impl Job {
    pub fn live_text(&self) -> &str {
        if !self.live.reply.is_empty() {
            &self.live.reply
        } else if self.stopping() {
            "Stopping…"
        } else {
            "Working…"
        }
    }
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Release);
    }
    /// Stops listening to an agent on another computer, which works on.
    pub fn leave(&self) {
        self.leave.store(true, Ordering::Release);
    }
    pub fn left(&self) -> bool {
        self.leave.load(Ordering::Acquire)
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

    pub fn experiment(
        &self,
        op: crate::experiments::Input,
        stop: Arc<AtomicBool>,
    ) -> std::io::Result<()> {
        use crate::experiments::{Reply, execute};
        let inbox = self.inbox.clone();
        self.task(move |store| {
            let reply = execute(store, op, &stop, |step| {
                if !inbox.send(Event::Experiment(Box::new(Reply::Progress(step)))) {
                    stop.store(true, Ordering::Release);
                }
            })
            .unwrap_or_else(|e| Reply::Error(e.to_string()));
            Event::Experiment(Box::new(reply))
        })
    }

    pub fn task(&self, work: impl FnOnce(&Store) -> Event + Send + 'static) -> std::io::Result<()> {
        let store = self.store.clone();
        let inbox = self.inbox.clone();
        std::thread::Builder::new().spawn(move || {
            inbox.send(work(&store));
        })?;
        Ok(())
    }

    /// A task that can also report before it ends.
    pub fn talk(
        &self,
        work: impl FnOnce(&dyn Fn(Event)) -> Event + Send + 'static,
    ) -> std::io::Result<()> {
        let inbox = self.inbox.clone();
        self.task(move |_| {
            work(&|event| {
                inbox.send(event);
            })
        })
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

    pub fn review(
        &self,
        project: i64,
        folder: Option<String>,
        spaces: bool,
    ) -> std::io::Result<()> {
        self.task(move |store| {
            let diff = store
                .review_changes(project, folder.as_deref(), spaces)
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
            Search::Threads => Event::Found(store.find_threads(&query).map_err(|e| e.to_string())),
            Search::Prompts => Event::Matches(store.prompts(&query).map_err(|e| e.to_string())),
        })
    }

    pub fn run(&self, id: i64, mut submission: Submission) -> std::io::Result<Job> {
        // Sent again, it starts its way anew.
        submission.way = omarchycode_remote::Way::default();
        submission.doubt = None;
        let store = self.store.clone();
        let inbox = self.inbox.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&cancel);
        let leave = Arc::new(AtomicBool::new(false));
        let left = Arc::clone(&leave);
        let input = submission.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        let local = input.local() || input.listens;
        let gate = (!local).then_some(sender);
        let handle = std::thread::Builder::new()
            .name(format!("agent-{id}"))
            .spawn(move || {
                if !local && receiver.recv().is_err() {
                    return;
                }
                if matches!(store.origin(id), Ok(Some(_))) {
                    input.execute_there(
                        &store,
                        id,
                        || wish(&signal, &left),
                        |event| inbox.send(event),
                    );
                } else {
                    input.execute(&store, id, &signal, &inbox);
                }
            })?;
        Ok(Job {
            gate,
            cancel,
            leave,
            input: submission,
            live: crate::work::Live::new(),
            expanded: false,
            permission: None,
            handle,
        })
    }
}

fn wish(stop: &AtomicBool, leave: &AtomicBool) -> omarchycode_remote::Wish {
    if leave.load(Ordering::Acquire) {
        omarchycode_remote::Wish::Leave
    } else if stop.load(Ordering::Acquire) {
        omarchycode_remote::Wish::Stop
    } else {
        omarchycode_remote::Wish::Follow
    }
}

fn subscribe(store: &Store, inbox: Inbox) -> notify::Result<notify::RecommendedWatcher> {
    let files = store.watched_files().unwrap_or_default();
    let mut dirs = std::collections::BTreeSet::new();
    dirs.insert(store.directory().to_owned());
    dirs.extend(store.seats().ok());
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
    let real: Vec<PathBuf> = files.iter().take(66).filter_map(|p| resolved(p)).collect();
    let files = [files, real].concat();
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        let update = match result {
            Ok(event) if matches!(event.kind, EventKind::Access(_)) => return,
            Ok(event)
                if event
                    .paths
                    .iter()
                    .take(32)
                    .any(|p| crate::popout::is_seat(p)) =>
            {
                crate::popout::look()
            }
            Ok(event) if event.paths.iter().take(32).any(|p| is_source(p)) => Event::Sources,
            Ok(event)
                if event.paths.iter().take(32).any(|path| {
                    matches!(
                        path.file_name().and_then(|s| s.to_str()),
                        Some(
                            "colors.toml"
                                | "state.db"
                                | "changed"
                                | "show.json"
                                | "preferences.json"
                        )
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

/// The same file under its real folder. macOS reports changes there, so a
/// file configured as `/var/x` changes as `/private/var/x`.
fn resolved(path: &Path) -> Option<PathBuf> {
    let real = path.parent()?.canonicalize().ok()?.join(path.file_name()?);
    (real != path).then_some(real)
}

fn is_source(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|s| s.to_str()),
        Some("current" | "theme" | "providers.json" | "provider-change")
    )
}

/// Sets the thread's model and starts its turn there.
fn send_on(
    store: &Store,
    target: Target,
    stop: &omarchycode::interface::Preset,
    prompt: Submission,
) -> omarchycode::Result<Done> {
    let id = store.configure_model(
        target,
        &stop.provider,
        Some(&stop.model),
        stop.effort.as_deref(),
    )?;
    let target = Target {
        thread: Some(id),
        ..target
    };
    match start(store, target, &stop.provider, prompt)? {
        Done::Start(id, prompt) => Ok(Done::Switched(id, stop.provider.clone(), prompt)),
        other => Ok(other),
    }
}

pub(crate) fn start(
    store: &Store,
    target: Target,
    provider: &str,
    mut prompt: Submission,
) -> omarchycode::Result<Done> {
    let thread = match target.thread {
        Some(id) => id,
        None => store.thread(target.project, provider, target.parent)?,
    };
    // The other computer checks the destination of a thread that is there.
    if !prompt.local() && store.origin(thread)?.is_none() {
        prompt.first_target = Some(Box::new(store.delivery_target(thread, provider)?));
    }
    Ok(Done::Start(thread, prompt))
}

impl Worker {
    pub fn authenticate(
        &self,
        profile: omarchycode::Profile,
        op: omarchycode::AccountRequest,
        flag: Arc<AtomicBool>,
    ) -> std::io::Result<()> {
        let inbox = self.inbox.clone();
        self.task(move |_| {
            let result = profile
                .account(op, &flag, |event| {
                    inbox.send(Event::Challenge(flag.clone(), event));
                })
                .map_err(|e| e.to_string());
            Event::Account(flag, Box::new(crate::accounts::Response(profile, result)))
        })
    }
}

impl Change {
    fn organize(self, store: &Store) -> omarchycode::Result<Done> {
        match self {
            Self::Organizer(source, provider) => {
                let selected = source
                    .thread
                    .map(|id| store.thread_by_id(id))
                    .transpose()?
                    .filter(|t| t.provider == provider && t.project == source.project);
                let id = store.configure_model(
                    Target::blank(source.project),
                    &provider,
                    selected.as_ref().and_then(|t| t.model.as_deref()),
                    selected.as_ref().and_then(|t| t.effort.as_deref()),
                )?;
                return Ok(Done::Organizer(Box::new(store.thread_by_id(id)?)));
            }
            Self::ProjectEdit(p, name, root) => store.edit_project(&p, &name, &root)?,
            Self::Snapshot(origin, other) => {
                let start = store.snapshot_branch(origin, other)?;
                return Ok(Done::Branch(
                    Box::new(store.thread_by_id(start.thread)?),
                    start,
                ));
            }
            Self::Branch(id, version, text, resend) => {
                let start = store.branch(id, Some(version), text.as_deref(), resend)?;
                return Ok(Done::Branch(
                    Box::new(store.thread_by_id(start.thread)?),
                    start,
                ));
            }
            _ => {
                return Err(omarchycode::Error::Invalid(
                    "Unknown organization task".into(),
                ));
            }
        }
        Ok(Done::Saved)
    }
}
