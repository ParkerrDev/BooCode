#[path = "../../link.rs"]
mod link;
mod net;
mod view;

use net::{Gateway, Query, Reply, Transcript, Workspace};
use rune::{AppSpec, Latest, TextEdit, Tx};
use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};

#[derive(Default, Clone, Copy, PartialEq)]
enum Page {
    #[default]
    Connect,
    Projects,
    Provider(i64, Option<i64>),
    Chat,
    Catalog,
    Tree,
    Editor(i64, i64),
    Disconnect,
}

#[derive(Default)]
struct State {
    page: Page,
    server: TextEdit,
    invitation: Option<link::Link>,
    key: TextEdit,
    draft: TextEdit,
    tree: Vec<net::Branch>,
    edits: TextEdit,
    prior: Option<net::Revision>,
    search: TextEdit,
    saved: BTreeMap<i64, String>,
    ws: Workspace,
    thread: i64,
    before: i64,
    newer: VecDeque<i64>,
    transcript: Transcript,
    gateway: Option<Gateway>,
    worker: Latest<anyhow::Result<Reply>>,
    busy: bool,
    error: String,
    refresh: Option<Instant>,
}

impl State {
    fn initial() -> Self {
        Self {
            key: TextEdit::new("").secure(),
            ..Self::default()
        }
    }

    fn paired(&self) -> bool {
        matches!(self.gateway, Some(Gateway::Paired(_)))
    }

    fn scan(&mut self, url: &str, _: &mut Tx) {
        if self.busy
            || self.page != Page::Connect
            || self.invitation.is_some()
            || self.paired()
            || !self.key.text.is_empty()
        {
            return;
        }
        match link::Link::parse(url, net::TUNNEL) {
            Ok(link) if link.scope != link::Scope::Sync => {
                self.error.clear();
                self.invitation = Some(link);
            }
            _ => self.error = "Scan a valid phone invitation from your computer.".into(),
        }
    }

    fn connect(&mut self) {
        if self.busy {
            return;
        }
        if self.paired() {
            self.request(Query::Projects);
            return;
        }
        if let Some(invite) = self.invitation.take() {
            self.busy = true;
            self.error.clear();
            self.worker.request(invite, Gateway::pair);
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

    fn request(&mut self, q: Query) {
        if self.busy {
            return;
        }
        if let Some(connection) = self.gateway.clone() {
            self.busy = true;
            self.error.clear();
            self.refresh = None;
            self.worker
                .request(q, move |query| connection.execute(query));
        }
    }

    fn chat(&mut self, id: i64) {
        self.thread = id;
        self.page = Page::Chat;
        self.reset_transcript();
        self.draft = TextEdit::new(self.saved.remove(&id).unwrap_or_default());
        self.reload();
    }

    fn reset_transcript(&mut self) {
        self.before = 0;
        self.newer.clear();
        self.transcript = Transcript::default();
    }

    fn reload(&mut self) {
        self.request(Query::Messages(self.thread, self.before));
    }

    fn save_draft(&mut self) {
        if self.draft.text.is_empty() {
            self.saved.remove(&self.thread);
        } else {
            self.saved.insert(self.thread, self.draft.text.clone());
        }
    }

    fn back(&mut self) {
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
            Page::Tree | Page::Catalog | Page::Editor(..) | Page::Provider(_, Some(_)) => {
                Page::Chat
            }
            Page::Projects if self.saved.is_empty() => {
                self.disconnect();
                Page::Connect
            }
            Page::Projects => Page::Disconnect,
            Page::Disconnect | Page::Provider(_, None) => Page::Projects,
        };
    }

    fn disconnect(&mut self) {
        self.error.clear();
        if self.paired() {
            self.request(Query::Disconnect);
        }
        self.saved.clear();
        self.tree.clear();
        self.draft.clear();
        self.edits.clear();
        self.prior = None;
        self.search.clear();
        self.key.clear();
        self.ws = Workspace::default();
        self.gateway = None;
        self.reset_transcript();
        self.page = Page::Connect;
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
        self.transcript = messages;
        if self.transcript.running {
            self.refresh = Some(Instant::now());
            tx.wake_after(Duration::from_secs(2));
        }
    }

    fn accept(&mut self, reply: Reply, tx: &mut Tx) {
        match reply {
            Reply::Disconnected => (),
            Reply::Paired(gateway) => {
                self.gateway = Some(*gateway);
                self.request(Query::Projects);
            }
            Reply::Projects(ws) => {
                self.ws = ws;
                self.page = Page::Projects;
                self.key.clear();
                tx.blur();
            }
            Reply::Catalog(search, prompts) => {
                self.ws.prompts = prompts;
                self.search = TextEdit::new(search);
                self.page = Page::Catalog;
            }
            Reply::Earlier(revision) => self.prior = Some(revision),
            Reply::Messages(id, before, messages) => {
                if self.thread == id {
                    self.show_messages(before, messages, tx);
                }
            }
            Reply::Tree(rows) => {
                self.tree = rows;
                self.page = Page::Tree;
            }
            Reply::Created(thread) => {
                if matches!(self.page, Page::Editor(..)) {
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
            Reply::Sent(text) => {
                if self.draft.text == text {
                    self.draft.clear();
                }
                self.request(Query::Messages(self.thread, 0));
                tx.scroll_to_bottom("messages");
            }
        }
    }

    fn failed(&mut self, error: &anyhow::Error) {
        self.error = error.to_string();
        if self.page == Page::Connect && !self.paired() {
            self.gateway = None;
        }
    }

    fn poll(&mut self, tx: &mut Tx) -> bool {
        if let Some(result) = self.worker.take() {
            self.busy = false;
            match result {
                Ok(reply) => self.accept(reply, tx),
                Err(error) => self.failed(&error),
            }
            return true;
        }
        if let Some(at) = self.refresh
            && self.page == Page::Chat
            && !self.busy
        {
            let wait = Duration::from_secs(2).saturating_sub(at.elapsed());
            if wait.is_zero() {
                self.reload();
                return true;
            }
            tx.wake_after(wait);
        }
        false
    }
}

fn main() {
    let mut spec = AppSpec::new("pBrainCode", (440.0, 956.0), State::initial, view::screen);
    spec.setup = Some(|state, waker| state.worker.set_waker(waker));
    spec.poll = Some(|state, _, tx| state.poll(tx));
    #[cfg(target_os = "ios")]
    rune::prewarm_gpu_on(rune::GpuBackend::Metal);
    rune::App::new(spec).on_open_url(State::scan).run();
}

#[cfg(test)]
mod tests;
