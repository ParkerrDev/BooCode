//! T3 Code's Pull requests and Issues pages over every project's GitHub
//! repository. Reading starts when a page opens. Nothing is written to GitHub
//! until a person presses the button for it.
pub mod account;
mod code;
mod composer;
mod detail;
mod issue;
mod list;
mod marks;
mod menus;
mod page;
mod parts;
mod pictures;
mod press;
mod summary;
mod talk;
#[cfg(test)]
mod tests;

use crate::{Action, Panel, Studio, worker::Event};
pub use marks::{file_mark, phase_mark};
use omarchycode::github::{
    Method, Verdict,
    forge::{self, Ask, Board, Done, Draft, File, Kind, Report, SavedPage, Scope, Trouble},
};
pub use page::github_mark;
pub use pictures::Pictures;
pub use press::Press;
use rune::{TextEdit, Tx};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

const PAUSE: Duration = Duration::from_millis(300);

/// The part of the Filters menu whose choices are open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facet {
    Standing,
    Part,
    Author,
    Assignee,
    Labels,
    Drafts,
    Review,
    Checks,
    Project,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Sort,
    Filters(Option<Facet>),
    Views,
    Checkout,
    More,
    State,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Summary,
    Timeline,
    Code,
}

/// What a person is rewriting in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Title,
    Body,
}

/// A line of the diff, numbered on the side it is commented on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    pub path: String,
    pub line: u64,
    pub before: bool,
}

#[derive(Clone)]
pub enum Input {
    Reload,
    More,
    Open(Kind, String, u64),
    Close,
    Menu(Menu),
    Scope(Box<Scope>),
    ClearSearch,
    SaveView,
    UseView(i64),
    DropView(i64),
    Tab(Tab),
    Newest(bool),
    Checks,
    Settled,
    Fold(usize),
    Method(Method),
    Start(Ask),
    StartIssue,
    Checkout(bool),
    Link(bool),
    Press(Press),
    Composer(bool),
    Reviewing(bool),
    Verdict(Verdict),
    Answer(Option<String>),
    Spot(Option<Spot>),
    AddDraft,
    DropDraft(usize),
    ClearDrafts,
    Edit(Option<Part>),
    Copy(String, &'static str),
    Browse(String),
    SignIn,
    Account(account::Input),
}

pub enum Reply {
    Board(Kind, u64, bool, Result<Board, Trouble>),
    Report(Kind, u64, Result<Box<Report>, Trouble>),
    Files(String, u64, Result<Vec<File>, Trouble>),
    Acted(Kind, u64, Press, usize, Result<Done, Trouble>),
    Views(Kind, Result<Vec<SavedPage>, String>),
    Linked(i64, Result<BTreeSet<String>, String>),
    Switched(i64, Result<(), Trouble>),
    Pictures(Vec<(String, Vec<u8>)>),
    Account(account::Reply),
    /// For the new project form.
    Repos(Result<Vec<forge::Repo>, Trouble>),
}

/// One pull request or issue in the panel beside the list.
#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent parts of the page that open and close"
)]
pub struct Open {
    pub repo: String,
    pub number: u64,
    pub ticket: u64,
    /// The action under way.
    pub sent: u64,
    pub report: Option<Report>,
    pub loading: bool,
    pub error: Option<Trouble>,
    pub tab: Tab,
    pub files: Option<Result<Vec<File>, Trouble>>,
    pub reading_files: bool,
    pub folded: BTreeSet<usize>,
    pub confirm: Option<Press>,
    pub busy: Option<Press>,
    pub refused: Option<String>,
    pub method: Option<Method>,
    pub newest: bool,
    pub checks: bool,
    /// Resolved conversations are shown too.
    pub settled: bool,
    pub answering: Option<String>,
    pub spot: Option<Spot>,
    pub short: TextEdit,
    pub composer: bool,
    pub reviewing: bool,
    pub verdict: Option<Verdict>,
    pub comment: TextEdit,
    pub summary: TextEdit,
    pub drafts: Vec<Draft>,
    pub editing: Option<Part>,
    pub edit: TextEdit,
}

impl Open {
    /// Something was written here that GitHub does not have yet.
    fn unsent(&self) -> bool {
        !self.drafts.is_empty()
            || self.editing.is_some()
            || [&self.comment, &self.summary, &self.short]
                .iter()
                .any(|edit| !edit.text.trim().is_empty())
    }
}

pub struct Page {
    pub scope: Scope,
    pub search: TextEdit,
    pub due: Option<Instant>,
    pub board: Option<Board>,
    pub loading: bool,
    pub extending: bool,
    pub error: Option<Trouble>,
    pub ticket: u64,
    pub views: Vec<SavedPage>,
    pub name: TextEdit,
    pub menu: Option<Menu>,
    pub find: TextEdit,
    pub open: Option<Open>,
}

impl Page {
    fn new(kind: Kind) -> Self {
        Self {
            scope: Scope::new(kind),
            search: TextEdit::default(),
            due: None,
            board: None,
            loading: false,
            extending: false,
            error: None,
            ticket: 0,
            views: Vec::new(),
            name: TextEdit::default(),
            menu: None,
            find: TextEdit::default(),
            open: None,
        }
    }

    /// The scope with the words in the search field.
    fn asked(&self) -> Scope {
        Scope {
            text: self.search.text.trim().to_owned(),
            ..self.scope.clone()
        }
    }
}

pub struct State {
    pub pulls: Page,
    pub issues: Page,
    pub pictures: Pictures,
    pub account: account::State,
    /// The GitHub addresses linked to the open thread.
    pub linked: Option<(i64, BTreeSet<String>)>,
    ticket: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            pulls: Page::new(Kind::Pull),
            issues: Page::new(Kind::Issue),
            pictures: Pictures::default(),
            account: account::State::default(),
            linked: None,
            ticket: 0,
        }
    }
}

impl State {
    pub fn page(&self, kind: Kind) -> &Page {
        match kind {
            Kind::Pull => &self.pulls,
            Kind::Issue => &self.issues,
        }
    }

    pub fn page_mut(&mut self, kind: Kind) -> &mut Page {
        match kind {
            Kind::Pull => &mut self.pulls,
            Kind::Issue => &mut self.issues,
        }
    }

    fn next(&mut self) -> u64 {
        self.ticket = self.ticket.saturating_add(1);
        self.ticket
    }

    pub fn unsent(&self) -> bool {
        [&self.pulls, &self.issues]
            .iter()
            .any(|page| page.open.as_ref().is_some_and(Open::unsent))
    }
}

pub fn act(input: Input) -> Action {
    Action::Forge(input)
}

impl Studio {
    pub fn forge_kind(&self) -> Kind {
        if self.panel == Some(Panel::Issues) {
            Kind::Issue
        } else {
            Kind::Pull
        }
    }

    pub fn desk(&self) -> &Page {
        self.forge.page(self.forge_kind())
    }

    pub fn desk_mut(&mut self) -> &mut Page {
        let kind = self.forge_kind();
        self.forge.page_mut(kind)
    }

    fn opened(&mut self) -> Option<&mut Open> {
        self.desk_mut().open.as_mut()
    }

    /// Run `work` beside the window. Checks and samples never reach GitHub.
    pub(crate) fn forge_task(
        &mut self,
        work: impl FnOnce(&omarchycode::Store) -> Reply + Send + 'static,
    ) -> bool {
        let Some(worker) = self.worker.as_ref().filter(|_| self.library_ui.interactive) else {
            return false;
        };
        match worker.task(move |store| Event::Forge(Box::new(work(store)))) {
            Ok(()) => true,
            Err(error) => {
                self.note = Some(error.to_string());
                false
            }
        }
    }

    /// Show the page with what it held, and read GitHub again behind it.
    pub fn open_forge(&mut self, kind: Kind) {
        self.forge.page_mut(kind).menu = None;
        self.read_board(kind, None);
        self.forge_task(move |store| {
            Reply::Views(kind, store.forge_views(kind).map_err(|e| e.to_string()))
        });
        self.read_linked(None);
        if self.forge.page(kind).open.is_some() {
            self.read_report(kind);
        }
    }

    fn read_board(&mut self, kind: Kind, after: Option<String>) {
        let ticket = self.forge.next();
        let page = self.forge.page(kind);
        let scope = page.asked();
        let more = after.is_some();
        let sent = self.forge_task(move |store| {
            Reply::Board(
                kind,
                ticket,
                more,
                store.forge_board(&scope, after.as_deref()),
            )
        });
        let page = self.forge.page_mut(kind);
        page.ticket = ticket;
        page.due = None;
        page.loading = sent && !more;
        page.extending = sent && more;
    }

    fn read_report(&mut self, kind: Kind) {
        let ticket = self.forge.next();
        let Some(open) = &mut self.forge.page_mut(kind).open else {
            return;
        };
        open.ticket = ticket;
        let (repo, number) = (open.repo.clone(), open.number);
        let sent = self.forge_task(move |store| {
            let report = store.forge_report(kind, &repo, number).map(Box::new);
            Reply::Report(kind, ticket, report)
        });
        if let Some(open) = &mut self.forge.page_mut(kind).open {
            open.loading = sent;
        }
    }

    fn read_files(&mut self) {
        let Some(open) = self.forge.pulls.open.as_mut() else {
            return;
        };
        if open.reading_files {
            return;
        }
        let (repo, number) = (open.repo.clone(), open.number);
        let sent = self.forge_task(move |store| {
            let files = store.forge_files(&repo, number);
            Reply::Files(repo, number, files)
        });
        if let Some(open) = self.forge.pulls.open.as_mut() {
            open.reading_files = sent;
        }
    }

    /// Read, or change and read, the links of the open thread.
    fn read_linked(&mut self, change: Option<(String, bool)>) {
        let Some(thread) = self.active.target.thread else {
            self.forge.linked = None;
            return;
        };
        self.forge_task(move |store| {
            let rows = change
                .map_or(Ok(()), |(url, on)| store.github_link(thread, &url, on))
                .and_then(|()| store.github_links(thread))
                .map(|rows| rows.into_iter().map(|row| row.url).collect())
                .map_err(|e| e.to_string());
            Reply::Linked(thread, rows)
        });
    }

    /// Read again once typing rests.
    pub fn poll_forge(&mut self) -> bool {
        let now = Instant::now();
        let mut changed = false;
        for kind in [Kind::Pull, Kind::Issue] {
            if self.forge.page(kind).due.is_some_and(|due| due <= now) {
                self.read_board(kind, None);
                changed = true;
            }
        }
        changed
    }

    fn search_typed(&mut self, tx: &mut Tx) {
        let kind = self.forge_kind();
        let page = self.desk_mut();
        let words = page.search.text.trim().to_owned();
        if words.starts_with("https://")
            && let Ok((kind, repo, number)) = forge::address(&words)
        {
            page.search.clear();
            self.act(act(Input::Open(kind, repo, number)), tx);
            return;
        }
        self.forge.page_mut(kind).due = Instant::now().checked_add(PAUSE);
        tx.wake_after(PAUSE);
    }

    fn open_item(&mut self, kind: Kind, repo: String, number: u64) {
        let panel = match kind {
            Kind::Pull => Panel::Pulls,
            Kind::Issue => Panel::Issues,
        };
        if self.panel != Some(panel) {
            self.panel = Some(panel);
            if self.forge.page(kind).board.is_none() {
                self.read_board(kind, None);
            }
        }
        let page = self.forge.page_mut(kind);
        let same = page
            .open
            .as_ref()
            .is_some_and(|o| o.number == number && o.repo.eq_ignore_ascii_case(&repo));
        if same {
            return;
        }
        if page.open.as_ref().is_some_and(Open::unsent) {
            self.note = Some("Send or clear what you wrote here before opening another.".into());
            return;
        }
        page.open = Some(Open {
            repo,
            number,
            ..Open::default()
        });
        self.read_report(kind);
    }

    pub fn forge_input(&mut self, input: Input, tx: &mut Tx) {
        let asking = matches!(input, Input::Press(_));
        if !asking && let Some(open) = self.opened() {
            open.confirm = None;
        }
        match input {
            Input::Reload => {
                let kind = self.forge_kind();
                self.read_board(kind, None);
                if let Some(open) = self.opened() {
                    open.files = None;
                }
                self.read_report(kind);
                if self
                    .desk()
                    .open
                    .as_ref()
                    .is_some_and(|o| o.tab == Tab::Code)
                {
                    self.read_files();
                }
            }
            Input::More => {
                let kind = self.forge_kind();
                let after = self.desk().board.as_ref().and_then(|b| b.cursor.clone());
                if after.is_some() && !self.desk().extending {
                    self.read_board(kind, after);
                }
            }
            Input::Open(kind, repo, number) => self.open_item(kind, repo, number),
            Input::Press(press) => self.press(press),
            Input::Copy(value, said) => {
                tx.copy(value);
                self.note = Some(said.into());
                self.desk_mut().menu = None;
            }
            Input::Browse(url) => self.browse_to(&url, tx),
            Input::Account(input) => self.github_account_input(input, tx),
            Input::SignIn => {
                self.show(Panel::Settings, tx);
                self.set_section(crate::settings::Page::Source);
            }
            Input::Start(_) | Input::StartIssue | Input::Checkout(_) | Input::Link(_) => {
                self.use_item(&input, tx);
            }
            rest => self.list_input(rest, tx),
        }
    }

    pub fn browse_to(&mut self, url: &str, tx: &mut Tx) {
        self.desk_mut().menu = None;
        if let Ok((kind, repo, number)) = forge::address(url)
            && !self
                .desk()
                .open
                .as_ref()
                .is_some_and(|o| o.number == number && o.repo == repo)
        {
            self.open_item(kind, repo, number);
        } else if !url.starts_with("https://") || tx.open_url(url).is_err() {
            tx.copy(url.to_owned());
            self.note = Some("Link copied".into());
        }
    }

    fn list_input(&mut self, input: Input, tx: &mut Tx) {
        let kind = self.forge_kind();
        match input {
            Input::Menu(menu) => {
                let page = self.desk_mut();
                page.menu = if page.menu == Some(menu) {
                    None
                } else {
                    Some(menu)
                };
                page.find.clear();
                if matches!(
                    menu,
                    Menu::Filters(Some(Facet::Author | Facet::Labels | Facet::Assignee))
                ) {
                    tx.focus("forge-find", false);
                }
            }
            Input::Scope(scope) => {
                self.desk_mut().scope = *scope;
                self.read_board(kind, None);
            }
            Input::ClearSearch => {
                self.desk_mut().search.clear();
                self.read_board(kind, None);
            }
            Input::SaveView | Input::UseView(_) | Input::DropView(_) => self.view_input(&input),
            Input::Close => self.close_item(),
            rest => self.detail_input(rest, tx),
        }
    }

    /// Escape closes the innermost open thing on the page. Closing the page
    /// itself keeps the open item and what was written in it.
    pub fn back_out_of_forge(&mut self) -> bool {
        if !matches!(self.panel, Some(Panel::Pulls | Panel::Issues)) {
            return false;
        }
        let page = self.desk_mut();
        if let Some(menu) = page.menu.take() {
            if matches!(menu, Menu::Filters(Some(_))) {
                page.menu = Some(Menu::Filters(None));
            }
            return true;
        }
        let Some(open) = &mut page.open else {
            return false;
        };
        if open.confirm.take().is_some() {
            return true;
        }
        if open.composer {
            open.composer = false;
            return true;
        }
        let small = open.short.text.trim().is_empty();
        if small && (open.answering.take().is_some() || open.spot.take().is_some()) {
            return true;
        }
        if open.unsent() {
            return false;
        }
        page.open = None;
        true
    }

    fn close_item(&mut self) {
        let page = self.desk_mut();
        if page.open.as_ref().is_some_and(Open::unsent) {
            self.note = Some("Send or clear what you wrote here before closing.".into());
            return;
        }
        page.open = None;
        page.menu = None;
    }

    fn view_input(&mut self, input: &Input) {
        let kind = self.forge_kind();
        let page = self.forge.page_mut(kind);
        match input {
            Input::UseView(id) => {
                let Some(view) = page.views.iter().find(|v| v.id == *id) else {
                    return;
                };
                page.scope = view.scope.clone();
                page.search = TextEdit::new(page.scope.text.clone());
                page.menu = None;
                self.read_board(kind, None);
            }
            Input::SaveView => {
                let (name, scope) = (page.name.text.trim().to_owned(), page.asked());
                if name.is_empty() {
                    return;
                }
                page.name.clear();
                self.change_views(kind, move |store| store.forge_save_view(&name, &scope));
            }
            Input::DropView(id) => {
                let id = *id;
                self.change_views(kind, move |store| store.forge_remove_view(kind, id));
            }
            _ => (),
        }
    }

    fn change_views(
        &mut self,
        kind: Kind,
        change: impl FnOnce(&omarchycode::Store) -> omarchycode::Result<()> + Send + 'static,
    ) {
        self.forge_task(move |store| {
            let views = change(store)
                .and_then(|()| store.forge_views(kind))
                .map_err(|e| e.to_string());
            Reply::Views(kind, views)
        });
    }

    fn detail_input(&mut self, input: Input, tx: &mut Tx) {
        let Some(open) = self.opened() else { return };
        match input {
            Input::Tab(tab) => {
                open.tab = tab;
                if tab == Tab::Code && !matches!(open.files, Some(Ok(_))) {
                    self.read_files();
                }
            }
            Input::Newest(on) => open.newest = on,
            Input::Checks => open.checks = !open.checks,
            Input::Settled => open.settled = !open.settled,
            Input::Fold(at) => {
                if !open.folded.remove(&at) {
                    open.folded.insert(at);
                }
            }
            Input::Method(method) => {
                open.method = Some(method);
                self.desk_mut().menu = None;
            }
            Input::Edit(part) => {
                open.editing = part;
                open.edit = TextEdit::new(match (part, &open.report) {
                    (Some(Part::Title), Some(report)) => report.item.title.clone(),
                    (Some(Part::Body), Some(report)) => report.body.clone(),
                    _ => String::new(),
                });
                if part.is_some() {
                    tx.focus("forge-edit", false);
                }
            }
            rest => self.write_input(rest, tx),
        }
    }
}
