mod agents;
mod aside;
mod computers;
mod files;
mod fleet;
#[path = "../../home.rs"]
mod home;
#[path = "../../link.rs"]
mod link;
#[path = "../../live.rs"]
mod live;
mod look;
mod native;
mod net;
mod outbox;
#[path = "../../pocket.rs"]
mod pocket;
mod queue_file;
mod recovery;
mod review;
mod send;
#[path = "../../../src/send_grace.rs"]
mod send_grace;
#[path = "../../upload.rs"]
mod upload;
mod vault;
mod view;
#[path = "../../visit.rs"]
mod visit;

use aside::Sheet;
use net::{Gateway, Query, Reply, Transcript, Workspace};
use rune::{AppSpec, Latest, TextEdit, Tx};
use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};

/// The app shows made-up data and never asks a computer. Tests build every
/// feature, and still need an app that asks.
const SAMPLES: bool = cfg!(all(feature = "samples", not(test)));

#[cfg(all(feature = "samples", target_os = "ios", not(target_abi = "sim")))]
compile_error!("samples are for the simulator: this app would never connect");

#[derive(Default, Clone, Copy, PartialEq)]
enum Page {
    #[default]
    Connect,
    Projects,
    Agents,
    /// Choose who a child agent of this thread is.
    Provider(i64, i64),
    /// Write the first message of a new thread.
    Start,
    Chat,
    Review,
    Files,
    Outbox,
    QueueEdit(Instant),
    Catalog,
    Drafts,
    DraftEditor,
    Tree,
    Editor(i64, i64),
    Disconnect,
}

#[derive(Default)]
struct Shelf {
    rows: Vec<net::Draft>,
    before: i64,
    undo: Option<net::DraftUndo>,
    editor: TextEdit,
    edit_id: Option<String>,
    discarding: bool,
}

/// A scanned code, waiting for a tap.
enum Invite {
    Once(link::Link),
    Home(home::Home),
}

#[derive(Default)]
struct State {
    page: Page,
    aside: aside::Aside,
    server: TextEdit,
    invitation: Option<Invite>,
    key: TextEdit,
    draft: TextEdit,
    files: files::Files,
    queues: BTreeMap<i64, outbox::Queue>,
    queue_edit: Option<outbox::Edit>,
    queue_file: queue_file::Archive,
    shelf: Shelf,
    recovery: recovery::Recovery,
    tree: Vec<net::Branch>,
    edits: TextEdit,
    prior: Option<net::Revision>,
    search: TextEdit,
    saved: BTreeMap<i64, String>,
    ws: Workspace,
    folded: std::collections::BTreeSet<i64>,
    thread: i64,
    before: i64,
    newer: VecDeque<i64>,
    transcript: Transcript,
    gateway: Option<Gateway>,
    worker: Latest<anyhow::Result<Reply>>,
    busy: bool,
    error: String,
    refresh: Option<Instant>,
    native: native::Native,
}

impl State {
    fn initial() -> Self {
        Self {
            key: TextEdit::new("").secure(),
            ..Self::default()
        }
    }

    fn paired(&self) -> bool {
        matches!(self.gateway, Some(Gateway::Paired(_) | Gateway::Fleet(_)))
    }

    fn scan(&mut self, url: &str, _: &mut Tx) {
        #[cfg(all(feature = "samples", not(test)))]
        if let Some(scene) = url.trim().strip_prefix("boocode://scene/") {
            view::samples::turn(self, scene);
            return;
        }
        if self.busy || !self.key.text.is_empty() {
            return;
        }
        if url.trim() == computers::CLOSED {
            self.aside.scanning = false;
            return;
        }
        if url.trim().starts_with(home::PREFIX) {
            match home::Home::parse(url, net::TUNNEL) {
                Ok(found) if found.scope == link::Scope::Sync => {
                    self.error = "This code is for a computer. Choose Connect a phone.".into();
                }
                Ok(found) => self.invited(found),
                Err(error) => self.error = error.to_string(),
            }
            return;
        }
        if self.page != Page::Connect || self.invitation.is_some() || self.paired() {
            return;
        }
        match link::Link::parse(url, net::TUNNEL) {
            Ok(link) if link.scope != link::Scope::Sync => {
                self.error.clear();
                self.invitation = Some(Invite::Once(link));
            }
            _ => self.error = "This is not a BooCode code.".into(),
        }
    }

    /// Use the code that was copied, for a phone that cannot scan it.
    fn paste_code(tx: &mut Tx) {
        tx.read_clipboard(|s: &mut Self, content, tx| {
            let code = content.text().trim().to_owned();
            if code.is_empty() {
                s.error = "Copy the code on your computer first.".into();
            } else {
                s.scan(&code, tx);
            }
        });
    }

    fn connect(&mut self) {
        if self.busy || SAMPLES {
            return;
        }
        if let Some(invite) = self.invitation.take() {
            if let Invite::Home(home) = &invite {
                self.aside.joining = Some(home.name.clone());
                self.aside.sheet = (self.page != Page::Connect).then_some(Sheet::Joined);
            }
            let fleet = self.fleet().cloned().unwrap_or_default();
            self.busy = true;
            self.error.clear();
            self.worker.request(invite, |invite| match invite {
                Invite::Once(link) => Gateway::pair(link),
                Invite::Home(home) => Gateway::join((fleet, home)),
            });
            return;
        }
        if self.paired() {
            if let Some(fleet) = self.fleet() {
                fleet.wake();
            }
            self.request(Query::Projects);
            return;
        }
        match Gateway::new(&self.server.text, &self.key.text) {
            Ok(gateway) => {
                self.gateway = Some(gateway);
                self.request(Query::Projects);
            }
            Err(err) => self.error = err.to_string(),
        }
    }

    /// Look for the computer from last time, and how the app should look.
    fn begin_session(&mut self) {
        self.aside.lively = true;
        self.aside.range = 1;
        self.aside.look = look::load();
        #[cfg(all(feature = "samples", not(test)))]
        if let Err(error) = view::samples::open(self) {
            self.error = error.to_string();
        }
        if SAMPLES {
            return;
        }
        self.busy = true;
        self.worker.request((), Gateway::recall);
    }

    fn request(&mut self, q: Query) {
        if self.busy || SAMPLES {
            return;
        }
        let queued = matches!(&q, Query::Upload(send) if send.queued);
        if !(queued
            || matches!(
                q,
                Query::Messages(_, 0) | Query::Queued(..) | Query::Decision(_)
            ))
        {
            self.pause_queue();
        }
        if let Some(connection) = self.gateway.clone() {
            self.busy = true;
            self.error.clear();
            if matches!(q, Query::Messages(..)) {
                self.refresh = None;
            }
            self.worker
                .request(q, move |query| connection.execute(query));
        }
    }

    fn chat(&mut self, id: i64) {
        self.pause_queue();
        self.shelf = Shelf::default();
        self.thread = id;
        self.page = Page::Chat;
        self.face();
        self.aside.sheet = None;
        self.aside.tasks.clear();
        self.ask(Query::Tasks(id));
        self.reset_transcript();
        self.draft = TextEdit::new(self.saved.remove(&id).unwrap_or_default());
        self.reload();
    }

    fn reset_transcript(&mut self) {
        self.refresh = None;
        self.before = 0;
        self.newer.clear();
        self.transcript = Transcript::default();
    }

    fn reload(&mut self) {
        self.request(Query::Messages(self.thread, self.before));
    }

    fn refresh_running(&mut self) {
        // A foreground request supersedes this read. Keep the queue controls
        // responsive and the refresh timer intact if that happens.
        if let Some(connection) = self.gateway.clone().filter(|_| !SAMPLES) {
            let page = if self.page == Page::Agents {
                Query::Projects
            } else {
                Query::Messages(self.thread, self.before)
            };
            self.worker.request(page, move |q| connection.execute(q));
        }
    }

    fn save_draft(&mut self) {
        self.persist_private();
        if self.draft.text.is_empty() {
            self.saved.remove(&self.thread);
        } else {
            self.saved.insert(self.thread, self.draft.text.clone());
        }
    }

    fn back(&mut self) {
        if self.aside.sheet.take().is_some() {
            return;
        }
        if self.write_small() {
            return;
        }
        if matches!(self.page, Page::Review | Page::Agents) {
            self.page = Page::Chat;
            self.reload();
            return;
        }
        self.pause_queue();
        self.error.clear();
        if self.prior.take().is_some() {
            return;
        }
        self.page = match self.page {
            Page::Connect => Page::Connect,
            Page::Chat => {
                self.save_draft();
                self.request(Query::Projects);
                Page::Projects
            }
            Page::QueueEdit(_) => {
                self.edits.clear();
                self.queue_edit = None;
                Page::Outbox
            }
            Page::DraftEditor => self.leave_editor(),
            Page::Review
            | Page::Agents
            | Page::Files
            | Page::Outbox
            | Page::Drafts
            | Page::Tree
            | Page::Catalog
            | Page::Editor(..)
            | Page::Provider(..) => Page::Chat,
            Page::Start => {
                self.aside.starting = None;
                Page::Projects
            }
            Page::Projects
                if self.saved.is_empty()
                    && !self.recovery.has_drafts()
                    && self.queues.is_empty()
                    && self.files.drafts.is_empty() =>
            {
                self.disconnect();
                Page::Connect
            }
            Page::Projects => Page::Disconnect,
            Page::Disconnect => Page::Projects,
        };
    }

    fn disconnect(&mut self) {
        self.error.clear();
        let cleared = self.discard_queues();
        if self.paired() {
            self.request(Query::Disconnect);
        }
        self.saved.clear();
        self.folded.clear();
        self.tree.clear();
        self.shelf = Shelf::default();
        self.draft.clear();
        self.edits.clear();
        self.queue_edit = None;
        self.prior = None;
        self.search.clear();
        self.key.clear();
        self.ws = Workspace::default();
        self.reset_transcript();
        // The computer was told above, with the connection as it was.
        self.leave(|_| ());
        if !cleared {
            self.error = "Disconnected. Could not remove all local drafts and follow-ups.".into();
        }
    }

    fn show_messages(&mut self, before: i64, messages: Transcript, tx: &mut Tx) {
        if self.before != before {
            if before == 0 {
                self.newer.clear();
            } else if self.before > before {
                if self.newer.len() == 256 {
                    self.newer.pop_front();
                }
                self.newer.push_back(self.before);
            } else if self.newer.back() == Some(&before) {
                self.newer.pop_back();
            }
            self.before = before;
            tx.scroll_to_bottom_instant("messages");
        }
        let last = |t: &Transcript| (t.messages.last().map(|m| m.id), t.running);
        let news = last(&self.transcript) != last(&messages);
        self.transcript = messages;
        if news && before == 0 {
            self.was_read();
        }
        self.launch(tx);
        self.advance_queue();
        // The list stands over the message while the agent works on it.
        let doing = self.aside.tasks.iter().any(|t| t.state == "doing");
        if self.transcript.running || doing {
            self.ask(Query::Tasks(self.thread));
        }
        self.refresh = (self.before == 0).then(Instant::now);
        if self.refresh.is_some() {
            tx.wake_after(self.pace());
        }
    }

    /// How long until the open page is read again. A quiet conversation may
    /// go on from another window.
    fn pace(&self) -> Duration {
        let live = self.transcript.running || self.page == Page::Agents;
        Duration::from_secs(if live { 2 } else { 10 })
    }

    fn accept(&mut self, reply: Reply, tx: &mut Tx) {
        match reply {
            Reply::Picked(id, files) => {
                if self.thread == id && self.page == Page::Files && self.can_attach() {
                    self.files.drafts.entry(id).or_default().extend(files);
                    self.persist_private();
                } else {
                    self.collect_files();
                }
            }
            Reply::Paired(gateway, kept) => {
                self.arrived(&gateway);
                self.gateway = Some(*gateway);
                self.request(Query::Projects);
                if !kept {
                    self.error = "This phone could not remember the computer.".into();
                }
            }
            Reply::Projects(ws) if self.page == Page::Agents => self.update_agents(ws, tx),
            Reply::Projects(ws) => {
                self.install_workspace(ws);
                self.restore_queues();
                self.aside.offline = false;
                self.aside.seen = Some(Instant::now());
                self.page = Page::Projects;
                self.face();
                self.key.clear();
                tx.blur();
            }
            Reply::Catalog(search, prompts) => {
                self.ws.prompts = prompts;
                self.search = TextEdit::new(search);
                self.page = Page::Catalog;
            }
            Reply::Drafts(project, operation, rows) => self.accept_drafts(project, operation, rows),
            Reply::Earlier(revision) => self.prior = Some(revision),
            Reply::Messages(id, before, messages) => {
                if self.thread == id && self.page != Page::Review {
                    self.show_messages(before, messages, tx);
                }
            }
            Reply::Tree(rows) => {
                self.tree = rows;
                self.page = Page::Tree;
            }
            Reply::Created(thread) => {
                if matches!(self.page, Page::Editor(..) | Page::Tree) {
                    self.save_draft();
                }
                let id = thread.id;
                self.ws.threads.insert(0, thread);
                self.chat(id);
            }
            Reply::Changed => {
                self.page = Page::Chat;
                self.reload();
            }
            Reply::Sent(id, item) => self.sent(id, &item, tx),
            Reply::Delivered(id, body, prior, next) => self.delivered(id, &body, (prior, next), tx),
            // The rest answers `aside`, or needs nothing done.
            _ => (),
        }
    }

    fn project(&self) -> Option<i64> {
        self.ws
            .threads
            .iter()
            .find(|t| t.id == self.thread)
            .map(|t| t.project)
    }

    fn saved_prompts(&mut self, operation: net::DraftOperation) {
        if let Some(project) = self.project() {
            self.request(Query::Drafts(
                project,
                operation,
                self.ws.draft_edits == Some(1),
            ));
        }
    }

    fn accept_drafts(
        &mut self,
        project: i64,
        operation: net::DraftOperation,
        page: net::DraftPage,
    ) {
        use net::DraftOperation;
        if self.project() != Some(project) {
            return;
        }
        let edited = matches!(
            operation,
            DraftOperation::Edit(..) | DraftOperation::Copy(_)
        );
        self.shelf = Shelf {
            rows: page.rows,
            undo: page.undo,
            ..Shelf::default()
        };
        match operation {
            DraftOperation::Save(body) if body == self.draft.text && self.selected().is_empty() => {
                self.draft.clear();
            }
            DraftOperation::Remove(_, body) if self.ws.draft_edits != Some(1) => {
                self.shelf.undo = Some(net::DraftUndo {
                    id: body,
                    edit: false,
                });
            }
            DraftOperation::List(before) => self.shelf.before = before,
            DraftOperation::Save(_)
            | DraftOperation::Undo(_)
            | DraftOperation::Forget(_)
            | DraftOperation::Edit(..)
            | DraftOperation::Copy(_)
            | DraftOperation::Remove(..) => (),
        }
        self.page = Page::Drafts;
        if edited {
            self.store_private(None);
        } else {
            self.persist_private();
        }
    }

    fn insert_prompt(&mut self, idx: usize, tx: &mut Tx) {
        let body = if self.page == Page::Drafts {
            self.shelf.rows.get(idx).map(|v| &v.body)
        } else {
            self.ws.prompts.get(idx)
        };
        let Some(body) = body else { return };
        let mut combined = self.draft.text.clone();
        if !combined.is_empty() {
            combined.push('\n');
        }
        combined.push_str(body);
        if combined.len() > send_grace::MAX_PROMPT_BYTES {
            self.error = "Combined prompt is too long.".into();
            return;
        }
        self.draft = TextEdit::new(combined);
        self.persist_private();
        self.page = Page::Chat;
        tx.blur();
    }

    fn failed(&mut self, error: &anyhow::Error) {
        if self.aside.joining.take().is_some() {
            self.aside.sheet = None;
        }
        if self.page == Page::Files {
            self.collect_files();
        }
        self.pause_queue();
        if self.fleet().is_some_and(|f| f.members.len() < 2) && net::removed(error) {
            self.removed();
            return;
        }
        self.error = error.to_string();
        if self.page == Page::Connect {
            self.refresh = Some(Instant::now());
            if !self.paired() {
                self.gateway = None;
            }
        }
    }

    fn poll(&mut self, tx: &mut Tx) -> bool {
        let asked = self.poll_native(tx);
        let beside = self.poll_aside(tx);
        self.poll_page(tx) || beside || asked
    }

    /// Try a computer that did not answer again while the app is open.
    fn retry(&mut self, tx: &mut Tx) -> bool {
        let Some(at) = self.refresh.filter(|_| {
            self.page == Page::Connect && self.paired() && self.invitation.is_none() && !self.busy
        }) else {
            return false;
        };
        let wait = Duration::from_secs(5).saturating_sub(at.elapsed());
        if wait.is_zero() && tx.window_visible() {
            self.connect();
            return true;
        }
        tx.wake_after(wait.max(Duration::from_secs(1)));
        false
    }

    fn poll_page(&mut self, tx: &mut Tx) -> bool {
        let saved = self.poll_draft(tx);
        if let Some(result) = self.worker.take() {
            if !self.busy {
                self.refresh = None;
            }
            self.busy = false;
            match result {
                Ok(reply) => self.accept(reply, tx),
                Err(error) => self.failed(&error),
            }
            return true;
        }
        if let Some(at) = self.refresh
            && matches!(self.page, Page::Chat | Page::Agents)
            && !self.busy
            && !self.worker.is_busy()
            && tx.window_visible()
        {
            let wait = self.pace().saturating_sub(at.elapsed());
            if wait.is_zero() {
                self.refresh_running();
                return true;
            }
            tx.wake_after(wait);
        }
        self.retry(tx) || saved
    }
}

fn main() {
    let mut spec = AppSpec::new("BooCode", (440.0, 956.0), State::initial, view::screen);
    spec.families = ("System Font", "ui-monospace");
    spec.setup = Some(|state, waker| {
        let wake = waker.clone();
        boocode_native::start(move || wake());
        state.worker.set_waker(waker.clone());
        state.aside.worker.set_waker(waker);
        state.begin_session();
    });
    spec.poll = Some(|state, _, tx| state.poll(tx));
    #[cfg(target_os = "ios")]
    rune::prewarm_gpu_on(rune::GpuBackend::Metal);
    rune::App::new(spec)
        .on_open_url(State::scan)
        .on_focus(State::attention)
        .on_visibility(State::attention)
        .on_network_change(|s, _, _| s.pause_queue())
        .on_key_capture(State::escape_send)
        .run();
}

#[cfg(test)]
mod tests;
