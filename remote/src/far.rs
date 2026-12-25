//! Using the threads of a paired computer from this one: read them, send,
//! follow the answer, stop and approve. They run there, where their files are.
use crate::{
    live::{Activity, Decision, Review},
    pocket::{Choose, Desk, Model},
    sync::Peer,
    upload,
};
use anyhow::{Context, Result, ensure};
use axum::http::StatusCode;
use omarchycode::{
    DeliveryTarget, Store,
    away::{FILES, Line, Look, MOST, Origin},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};
use tokio::runtime::Runtime;

mod way;
mod words;
use way::Miss;
pub use way::{Stand, Unsure, Way};

const JSON: &str = "application/json";
pub(crate) const LIMIT: usize = 16 * 1024 * 1024;
/// How often a running answer is read.
const PULSE: Duration = Duration::from_millis(600);
/// How long a computer may stay silent while it works.
const SILENCE: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 120 });
/// How long to look for a message whose answer was lost.
const DOUBT: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 30 });
/// A message that is still missing this long after the computer answers again
/// never arrived. A busy one takes seconds to write it down.
const MISSING: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 10 });

/// A project on the other computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub id: i64,
    pub name: String,
    /// It stands for no project.
    pub loose: bool,
}

/// What the other computer has to start a thread with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    pub places: Vec<Place>,
    pub providers: Vec<String>,
}

/// What a person sends.
#[derive(Clone, Debug, Default)]
pub struct Errand {
    pub prompt: String,
    /// Names and contents.
    pub files: Vec<(String, Vec<u8>)>,
    /// How far it got, for whoever cannot wait for the end.
    pub way: Way,
}

/// What the person wants while an agent works there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wish {
    #[default]
    Follow,
    /// Stop the agent there too.
    Stop,
    /// Stop listening and let it work on.
    Leave,
}

/// What is heard while an agent works there.
pub enum Heard<'a> {
    /// The message arrived. The turn's own name there follows once it is
    /// known, and is empty until then.
    Began(&'a str),
    Text(&'a str),
    /// Which tool call this is, its name, and whether it is done.
    Tool(u32, &'a str, bool),
    Ask(Option<&'a Review>),
    Note(&'a str),
    /// The copy here changed.
    Copied,
}

/// How a thread stands there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub running: bool,
    pub failed: bool,
    /// Messages of the copy that changed.
    pub changed: usize,
}

#[derive(Deserialize)]
struct File {
    name: String,
}

#[derive(Deserialize)]
struct Message {
    id: i64,
    role: String,
    body: String,
    #[serde(default)]
    files: Vec<File>,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    activity: Option<Activity>,
    running: bool,
    #[serde(default)]
    succeeded: bool,
    #[serde(default)]
    delivery: Option<DeliveryTarget>,
    #[serde(default)]
    turn: Option<String>,
    messages: Vec<Message>,
    #[serde(default)]
    older: Option<i64>,
}

#[derive(Deserialize)]
struct Named {
    id: i64,
    name: String,
}

/// A thread as the other computer lists it.
#[derive(Deserialize)]
struct Listed {
    id: i64,
    title: String,
    provider: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    effort: Option<String>,
}

#[derive(Deserialize)]
struct Workspace {
    #[serde(default)]
    desk: Desk,
    control: bool,
    projects: Vec<Named>,
    threads: Vec<Listed>,
    providers: Vec<Provider>,
}

#[derive(Deserialize)]
struct Provider {
    name: String,
}

/// A paired computer that answered.
pub struct Far {
    rt: Runtime,
    peer: Peer,
}

fn line(m: Message) -> Line {
    let mut body = m.body;
    if !m.files.is_empty() {
        let names: Vec<_> = m.files.into_iter().map(|f| f.name).collect();
        body = format!("{body}{FILES}{}_", names.join(", "));
    }
    Line {
        id: m.id,
        role: m.role,
        body,
    }
}

/// Why it said no, in words a person can act on.
fn refused(path: &str, status: StatusCode) -> Miss {
    let words = match status {
        StatusCode::UNAUTHORIZED => {
            "It does not let this computer use its threads. Allow it there in Settings, Access, or pair again."
        }
        StatusCode::FORBIDDEN => "It only allows syncing. Open BooCode there to change that.",
        StatusCode::CONFLICT if path.starts_with("v1/run") => {
            "The thread is busy or changed there. Look at it again before you send."
        }
        StatusCode::CONFLICT => "It changed there. Look at it again.",
        StatusCode::TOO_MANY_REQUESTS => "It is busy with other runs. Try again when one ends.",
        StatusCode::PAYLOAD_TOO_LARGE | StatusCode::UNPROCESSABLE_ENTITY => {
            "The message or a file is too large or not allowed there."
        }
        _ => "It did not take this request.",
    };
    Miss::Refused(status, words)
}

impl Far {
    pub(crate) fn new(rt: Runtime, reach: impl FnOnce(&Runtime) -> Result<Peer>) -> Result<Self> {
        let peer = reach(&rt)?;
        Ok(Self { rt, peer })
    }

    fn call(&self, path: &str, body: Option<(&str, Vec<u8>)>) -> Result<Vec<u8>> {
        let (status, data) = self.rt.block_on(self.peer.answer(path, body, LIMIT))?;
        ensure!(status.is_success(), refused(path, status));
        Ok(data)
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        Ok(serde_json::from_slice(&self.call(path, None)?)?)
    }

    fn post<T: DeserializeOwned>(&self, path: &str, body: &impl Serialize) -> Result<T> {
        let body = serde_json::to_vec(body)?;
        Ok(serde_json::from_slice(
            &self.call(path, Some((JSON, body)))?,
        )?)
    }

    fn page(&self, thread: i64, before: i64) -> Result<Page> {
        self.get(&format!("v1/history/{thread}/{before}"))
    }

    fn workspace(&self) -> Result<Workspace> {
        let all: Workspace = self.get("v1/workspace")?;
        ensure!(all.control, refused("v1/workspace", StatusCode::FORBIDDEN));
        Ok(all)
    }

    /// Projects and providers there.
    /// # Errors
    /// Fails when it does not answer or does not allow this.
    pub fn offer(&self) -> Result<Offer> {
        let all = self.workspace()?;
        let chats: BTreeSet<i64> = all.desk.chats.into_iter().chain(all.desk.loose).collect();
        Ok(Offer {
            places: all
                .projects
                .into_iter()
                .map(|p| Place {
                    loose: chats.contains(&p.id),
                    id: p.id,
                    name: p.name,
                })
                .collect(),
            providers: all.providers.into_iter().map(|p| p.name).collect(),
        })
    }

    /// Start a thread there.
    /// # Errors
    /// Fails when it does not answer or knows no such project or provider.
    pub fn begin(&self, project: i64, provider: &str) -> Result<i64> {
        let new = json!({"project":project,"provider":provider,"parent":null});
        self.post("v1/thread", &new)
    }

    /// The models its accounts offer.
    /// # Errors
    /// Fails when it does not answer.
    pub fn models(&self) -> Result<Vec<Model>> {
        self.get("v1/models")
    }

    /// Choose what a thread there runs on. Returns the thread that does.
    /// # Errors
    /// Fails when it does not answer or refuses the choice.
    pub fn choose(&self, choice: &Choose) -> Result<i64> {
        self.post("v1/model", choice)
    }

    /// Answer a request for permission.
    /// # Errors
    /// Fails when it no longer waits.
    pub fn decide(&self, thread: i64, turn: &str, ticket: &str, allow: bool) -> Result<()> {
        let answer = Decision {
            id: thread,
            turn: turn.into(),
            ticket: ticket.into(),
            allow,
        };
        self.post("v1/decision", &answer)
    }

    /// Bring the copy in step, once.
    /// # Errors
    /// Fails when it does not answer or the thread is gone there.
    pub fn follow(&self, store: &Store, copy: i64) -> Result<Said> {
        let at = store.origin(copy)?.context("This thread is not a copy")?;
        let page = self.page(at.thread, 0)?;
        self.keep(store, (copy, &at), page).map(|(said, _)| said)
    }

    /// Save a page and what is between it and the copy. Returns the page
    /// without its messages.
    fn keep(
        &self,
        store: &Store,
        (copy, at): (i64, &Origin),
        mut page: Page,
    ) -> Result<(Said, Page)> {
        let have = store.copied_to(copy)?;
        let mut lines: Vec<Line> = page.messages.drain(..).map(line).collect();
        let mut older = page.older;
        for _ in 0..MOST {
            let reached = lines
                .first()
                .zip(have)
                .is_some_and(|(l, have)| l.id <= have);
            let Some(before) = older.filter(|_| !reached && lines.len() < MOST) else {
                break;
            };
            let next = self.page(at.thread, before)?;
            ensure!(
                next.messages.iter().all(|m| m.id < before) && !next.messages.is_empty(),
                "Unexpected message order"
            );
            older = next.older;
            let mut earlier: Vec<Line> = next.messages.into_iter().map(line).collect();
            earlier.append(&mut lines);
            lines = earlier;
        }
        let changed = store.update_copy(copy, &lines, older.is_none())?;
        let said = Said {
            running: page.running,
            failed: !page.running && !page.succeeded,
            changed,
        };
        Ok((said, page))
    }

    fn send(&self, thread: i64, errand: &Errand, to: Option<&DeliveryTarget>) -> Result<()> {
        if errand.files.is_empty() {
            let body = json!({"id":thread,"body":errand.prompt,"delivery":to});
            self.call("v1/run", Some((JSON, serde_json::to_vec(&body)?)))?;
            return Ok(());
        }
        let parts = errand.files.iter().map(|(name, data)| {
            Ok(upload::Part {
                name: name.clone(),
                bytes: u64::try_from(data.len())?,
                digest: blake3::hash(data).to_hex().to_string(),
            })
        });
        let files: Vec<_> = parts.collect::<Result<_>>()?;
        ensure!(
            upload::valid(&files),
            "Send up to {} files and 50 MB at a time to another computer.",
            upload::COUNT
        );
        let head = serde_json::to_vec(&upload::Header {
            id: thread,
            body: errand.prompt.clone(),
            delivery: to.context("Look at the thread again before you send")?,
            files,
        })?;
        ensure!(head.len() <= upload::HEADER, "The message is too long");
        let mut body = u32::try_from(head.len())?.to_be_bytes().to_vec();
        body.extend(head);
        for (_, data) in &errand.files {
            body.extend_from_slice(data);
        }
        let path = upload::PATH.trim_start_matches('/');
        self.call(path, Some((upload::TYPE, body)))?;
        Ok(())
    }

    /// Send once. When the answer to it was lost, look for the message there
    /// until it is found, is surely missing, or nobody can tell.
    fn deliver(
        &self,
        thread: i64,
        errand: &Errand,
        page: &Page,
        hear: &mut impl FnMut(Heard<'_>),
    ) -> Result<()> {
        ensure!(errand.way.start(), "It was not sent.");
        let after = page.messages.iter().map(|m| m.id).max().unwrap_or_default();
        let sent = match self.send(thread, errand, page.delivery.as_ref()) {
            Err(error) if Miss::never_arrived(&error) => Err(error),
            Err(error) => {
                hear(Heard::Note("Checking whether it arrived"));
                self.look_for(thread, errand, after, error)
            }
            Ok(()) => Ok(()),
        };
        match &sent {
            Ok(()) => errand.way.arrived(),
            // Nobody knows, so it stays on its way.
            Err(error) if error.is::<Unsure>() => (),
            Err(_) => errand.way.refused(),
        }
        sent
    }

    fn look_for(
        &self,
        thread: i64,
        errand: &Errand,
        after: i64,
        lost: anyhow::Error,
    ) -> Result<()> {
        let start = Instant::now();
        let mut answers: Option<Instant> = None;
        while start.elapsed() < DOUBT {
            if let Ok(now) = self.page(thread, 0) {
                let mut newer = now.messages.iter().filter(|m| m.id > after);
                if newer.any(|m| m.role == "user" && m.body == errand.prompt) {
                    return Ok(());
                }
                if answers.get_or_insert_with(Instant::now).elapsed() > MISSING {
                    return Err(lost);
                }
            }
            std::thread::sleep(PULSE);
        }
        let why = lost.to_string();
        Err(Unsure { after, why }.into())
    }

    /// Send, unless there is nothing to send, and follow the agent until it is
    /// done or `wish` says otherwise.
    /// # Errors
    /// Fails when the message was not taken, with [`Unsure`] when nobody can
    /// tell, and when contact is lost for minutes after it arrived.
    pub fn converse(
        &self,
        (store, copy): (&Store, i64),
        errand: Option<&Errand>,
        wish: impl Fn() -> Wish,
        mut hear: impl FnMut(Heard<'_>),
    ) -> Result<Said> {
        let at = store.origin(copy)?.context("This thread is not a copy")?;
        let page = self.page(at.thread, 0)?;
        if let Some(errand) = errand {
            ensure!(
                !page.running,
                "An agent is already working there. Try again when it is done."
            );
            ensure!(wish() == Wish::Follow, "It was not sent.");
            self.deliver(at.thread, errand, &page, &mut hear)?;
            hear(Heard::Began(""));
        } else if !page.running {
            return self.keep(store, (copy, &at), page).map(|(said, _)| said);
        }
        let last = self.listen(store, (copy, &at), &wish, &mut hear)?;
        // The answer is here. Its name and model are looked at again later.
        let _dressed = self.dress(store, copy, at.thread);
        Ok(last)
    }

    fn listen(
        &self,
        store: &Store,
        (copy, at): (i64, &Origin),
        wish: &impl Fn() -> Wish,
        hear: &mut impl FnMut(Heard<'_>),
    ) -> Result<Said> {
        let mut words = words::Words::default();
        let mut told = Told::default();
        let mut heard = Instant::now();
        let mut last = Said::default();
        // Ends with the turn there, or once it stays silent for too long.
        while wish() != Wish::Leave {
            let looked = self.page(at.thread, 0);
            match looked.and_then(|p| self.keep(store, (copy, at), p)) {
                Ok((said, page)) => {
                    heard = Instant::now();
                    if said.changed > 0 {
                        hear(Heard::Copied);
                    }
                    told.tell(&page, &mut words, hear);
                    let running = said.running;
                    last = said;
                    if !running {
                        break;
                    }
                    if let Some(turn) = page.turn.as_ref().filter(|_| wish() == Wish::Stop) {
                        let asked = json!({"id":at.thread,"turn":turn});
                        // Asked again with the next page if this one is lost.
                        let _asked: Result<()> = self.post("v1/stop", &asked);
                    }
                }
                Err(error) if heard.elapsed() > SILENCE => {
                    return Err(error.context("Lost contact. The agent may still be working there"));
                }
                Err(_) => hear(Heard::Note("Waiting for the other computer")),
            }
            std::thread::sleep(PULSE);
        }
        Ok(last)
    }

    /// Follow what the thread is called and runs on there.
    /// # Errors
    /// Fails when it does not answer.
    pub fn dress(&self, store: &Store, copy: i64, thread: i64) -> Result<bool> {
        let all = self.workspace()?;
        let Some(t) = all.threads.into_iter().find(|t| t.id == thread) else {
            return Ok(false);
        };
        let look = Look {
            title: t.title,
            provider: t.provider,
            model: t.model,
            effort: t.effort,
        };
        Ok(store.dress_copy(copy, &look)?)
    }
}

/// What was already told about a run.
#[derive(Default)]
struct Told {
    turn: Option<String>,
    tools: u32,
    completed: u32,
    ticket: Option<String>,
}

impl Told {
    fn tell(&mut self, page: &Page, words: &mut words::Words, hear: &mut impl FnMut(Heard<'_>)) {
        if let Some(turn) = page.turn.as_ref().filter(|_| self.turn.is_none()) {
            hear(Heard::Began(turn));
            self.turn = Some(turn.clone());
        }
        let Some(now) = &page.activity else { return };
        let new = words.next(&now.preview);
        if !new.is_empty() {
            hear(Heard::Text(&new));
        }
        if now.tools > self.tools || now.completed > self.completed {
            let done = now.completed >= now.tools;
            hear(Heard::Tool(now.tools, &now.last_tool, done));
            self.tools = now.tools;
            self.completed = now.completed;
        }
        let ticket = now.review.as_ref().map(|r| r.ticket.clone());
        if ticket != self.ticket {
            hear(Heard::Ask(now.review.as_ref()));
            self.ticket = ticket;
        }
    }
}

impl Peer {
    /// One request, with whatever it answers.
    pub(crate) async fn answer(
        &self,
        path: &str,
        body: Option<(&str, Vec<u8>)>,
        limit: usize,
    ) -> Result<(StatusCode, Vec<u8>)> {
        let sent = self.open(path, body)?.send().await;
        let mut response = sent.map_err(|e| Miss::Lost(!e.is_connect()))?;
        let mut data = Vec::new();
        // Every chunk has a byte at least, so this ends with the limit.
        for _ in 0..=limit {
            let Some(chunk) = response.chunk().await? else {
                return Ok((response.status(), data));
            };
            ensure!(data.len().saturating_add(chunk.len()) <= limit, Miss::Long);
            data.extend_from_slice(&chunk);
        }
        Err(Miss::Long.into())
    }
}

#[cfg(test)]
mod tests;
