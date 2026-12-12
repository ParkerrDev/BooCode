mod net;
mod view;

use net::{Gateway, Query, Reply, Transcript, Workspace};
use rune::{AppSpec, Latest, TextEdit, Tx};
use std::{
    collections::BTreeMap,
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
    Editor(i64, i64),
    Disconnect,
}

#[derive(Default)]
struct State {
    page: Page,
    server: TextEdit,
    key: TextEdit,
    draft: TextEdit,
    edits: TextEdit,
    prior: Option<net::Revision>,
    search: TextEdit,
    saved: BTreeMap<i64, String>,
    ws: Workspace,
    thread: i64,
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

    fn connect(&mut self) {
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
        self.transcript = Transcript::default();
        self.draft = TextEdit::new(self.saved.remove(&id).unwrap_or_default());
        self.request(Query::Messages(id));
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
            Page::Catalog | Page::Editor(..) | Page::Provider(_, Some(_)) => Page::Chat,
            Page::Projects if self.saved.is_empty() => {
                self.disconnect();
                Page::Connect
            }
            Page::Projects => Page::Disconnect,
            Page::Disconnect | Page::Provider(_, None) => Page::Projects,
        };
    }

    fn disconnect(&mut self) {
        self.saved.clear();
        self.draft.clear();
        self.edits.clear();
        self.prior = None;
        self.search.clear();
        self.key.clear();
        self.ws = Workspace::default();
        self.gateway = None;
        self.transcript = Transcript::default();
        self.page = Page::Connect;
    }

    fn accept(&mut self, reply: Reply, tx: &mut Tx) {
        match reply {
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
            Reply::Messages(id, messages) => {
                if self.thread == id {
                    self.transcript = messages;
                    if self.transcript.running {
                        self.refresh = Some(Instant::now());
                        tx.wake_after(Duration::from_secs(2));
                    }
                }
            }
            Reply::Created(thread) => {
                let id = thread.id;
                self.ws.threads.insert(0, thread);
                self.chat(id);
            }
            Reply::Changed => {
                self.page = Page::Chat;
                self.request(Query::Messages(self.thread));
            }
            Reply::Sent(text) => {
                if self.draft.text == text {
                    self.draft.clear();
                }
                self.request(Query::Messages(self.thread));
                tx.scroll_to_bottom("messages");
            }
        }
    }

    fn poll(&mut self, tx: &mut Tx) -> bool {
        if let Some(result) = self.worker.take() {
            self.busy = false;
            match result {
                Ok(reply) => self.accept(reply, tx),
                Err(error) => {
                    self.error = error.to_string();
                    if self.page == Page::Connect {
                        self.gateway = None;
                    }
                }
            }
            return true;
        }
        if let Some(at) = self.refresh
            && self.page == Page::Chat
            && !self.busy
        {
            let wait = Duration::from_secs(2).saturating_sub(at.elapsed());
            if wait.is_zero() {
                self.request(Query::Messages(self.thread));
                return true;
            }
            tx.wake_after(wait);
        }
        false
    }
}

fn main() {
    let mut spec = AppSpec::new("OmarchyCode", (440.0, 956.0), State::initial, view::screen);
    spec.setup = Some(|state, waker| state.worker.set_waker(waker));
    spec.poll = Some(|state, _, tx| state.poll(tx));
    #[cfg(target_os = "ios")]
    rune::prewarm_gpu_on(rune::GpuBackend::Metal);
    rune::run(spec);
}

#[cfg(test)]
mod tests;
