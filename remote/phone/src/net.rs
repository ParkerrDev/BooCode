use crate::{
    files::{Dispatch, Pending},
    upload,
};
use crate::{
    fleet::{Fleet, Machine},
    home::{Home, NAME},
    link::{Link, PAIR, UNPAIR},
    pocket::{Choose, Desk, Model, Organize, Pulls, Task, TaskEdit, Usage},
    vault,
};
pub const TUNNEL: bool = cfg!(any(target_abi = "sim", test));
const LIMIT: u64 = 16 * 1024 * 1024;
use anyhow::{Context, Result, bail, ensure};
use reqwest::{Url, blocking::Client, header, redirect};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{io::Read, time::Duration};

#[derive(Deserialize)]
pub struct Project {
    pub id: i64,
    pub name: String,
}
#[derive(Deserialize)]
pub struct Thread {
    pub project: i64,
    pub id: i64,
    pub parent: Option<i64>,
    pub provider: String,
    pub title: String,
    pub status: String,
}
#[derive(Deserialize)]
pub struct Provider {
    pub name: String,
}
#[derive(Deserialize, Default)]
pub struct Workspace {
    /// The computers these rows come from.
    #[serde(skip)]
    pub machines: Vec<Machine>,
    #[serde(default)]
    pub desk: Desk,
    #[serde(default)]
    pub pending_reviews: std::collections::BTreeSet<i64>,
    #[serde(default)]
    pub file_uploads: bool,
    #[serde(default)]
    pub project_drafts: bool,
    #[serde(default)]
    pub draft_edits: Option<u8>,
    pub control: bool,
    pub projects: Vec<Project>,
    pub threads: Vec<Thread>,
    pub providers: Vec<Provider>,
    pub prompts: Vec<String>,
}
#[derive(Deserialize)]
pub struct Attachment {
    pub name: String,
    pub bytes: u64,
    pub available: bool,
}
#[derive(Deserialize)]
pub struct Message {
    #[serde(default)]
    pub files: Vec<Attachment>,
    pub id: i64,
    pub role: String,
    pub body: String,
    pub edited: bool,
    #[serde(default)]
    pub can_redo: bool,
    pub version: i64,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Delivery {
    pub route: [u8; 32],
    pub after: Option<[u8; 32]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct RewindPoint {
    pub thread: i64,
    pub prompt: i64,
    pub turn: String,
    pub revision: i64,
}

#[derive(Deserialize, Default)]
pub struct Transcript {
    pub activity: Option<Box<crate::live::Activity>>,
    pub rewind: Option<RewindPoint>,
    pub running: bool,
    #[serde(default)]
    pub succeeded: bool,
    pub delivery: Option<Delivery>,
    #[serde(default)]
    pub stopping: bool,
    pub turn: Option<String>,
    pub messages: Vec<Message>,
    pub older: Option<i64>,
}

#[derive(Deserialize)]
pub struct Branch {
    pub thread: i64,
    pub title: String,
    pub origin: Option<i64>,
    pub message: Option<i64>,
}
#[derive(Deserialize)]
pub struct Revision {
    pub body: String,
    pub depth: u32,
    pub total: u32,
}

#[derive(Clone)]
pub enum Gateway {
    Manual(Url, header::HeaderValue),
    Paired(Link),
    /// One computer that stays paired.
    Home(Home),
    /// Every computer that stays paired.
    Fleet(Fleet),
}

/// The computer does not know this phone, or no longer.
#[derive(Debug)]
struct Removed;

impl std::fmt::Display for Removed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("The computer rejected this key.")
    }
}

impl std::error::Error for Removed {}

pub fn removed(error: &anyhow::Error) -> bool {
    error.is::<Removed>()
}

#[derive(Deserialize)]
pub struct DraftUndo {
    pub id: String,
    pub edit: bool,
}

#[derive(Default, Deserialize)]
pub struct DraftPage {
    pub rows: Vec<Draft>,
    pub undo: Option<DraftUndo>,
}

#[derive(Deserialize)]
pub struct Draft {
    #[serde(default)]
    pub parallel: bool,
    pub seq: i64,
    pub id: String,
    pub body: String,
}

pub enum DraftOperation {
    List(i64),
    Save(String),
    Remove(String, String),
    Undo(String),
    Edit(String, String),
    Copy(String),
    Forget(String),
}

impl DraftOperation {
    fn request(&self, project: i64, managed: bool) -> Result<serde_json::Value> {
        let change = match self {
            Self::List(before) => json!({"op":"list","before":before}),
            Self::Save(body) | Self::Copy(body) => json!({"op":"save","body":body}),
            Self::Remove(id, _) => json!({"op":"remove","id":id}),
            Self::Edit(id, body) => json!({"op":"edit","id":id,"body":body}),
            Self::Undo(id) if !managed => json!({"op":"save","body":id}),
            Self::Undo(id) => json!({"op":"undo","id":id}),
            Self::Forget(id) => json!({"op":"forget","id":id}),
        };
        if managed {
            return Ok(json!({"action":"manage","project":project,"change":change}));
        }
        let mut legacy = change.as_object().context("Invalid draft request")?.clone();
        let op = legacy.remove("op").context("Missing draft operation")?;
        legacy.insert("action".into(), op);
        legacy.insert("project".into(), json!(project));
        Ok(legacy.into())
    }
}

pub enum Query {
    Upload(Box<Dispatch>),
    Drafts(i64, DraftOperation, bool),
    Disconnect,
    Projects,
    /// Prompts used on a thread's computer that match.
    Catalog(i64, String),
    Earlier(i64, i64, u32),
    Messages(i64, i64),
    Create(i64, String, Option<i64>),
    Run(i64, String, Delivery),
    Queued(i64, String, Delivery),
    Stop(i64, String),
    Decision(crate::live::Decision),
    Rewind(RewindPoint),
    Edit(i64, i64, String),
    Undo(i64, i64),
    Redo(i64, i64),
    Fork(i64, i64, String, bool),
    Tree(i64, i64),
    Usage(&'static str),
    Pulls,
    Tasks(i64),
    ChangeTask(TaskEdit),
    Organize(Organize),
    /// The models of the computer a thread or project is on.
    Models(i64),
    Choose(Choose),
    /// Let two computers sync with each other.
    Introduce(u16, u16),
    /// A code for another computer, unless this one knows it.
    Invite(String),
    /// Use another computer's code.
    Meet(String),
}

pub enum Reply {
    Picked(i64, Vec<upload::Part>),
    Drafts(i64, DraftOperation, DraftPage),
    Disconnected,
    /// Connected, and whether the phone will remember it.
    Paired(Box<Gateway>, bool),
    /// No computer is remembered.
    Alone,
    Projects(Workspace),
    Catalog(String, Vec<String>),
    Tree(Vec<Branch>),
    Earlier(Revision),
    Messages(i64, i64, Transcript),
    Created(Thread),
    Sent(i64, Pending),
    Delivered(i64, Pending, Delivery, Delivery),
    Changed,
    Usage(Box<Usage>),
    Pulls(Pulls),
    Tasks(i64, Vec<Task>),
    Models(Vec<Model>),
    Organized,
    Chosen(i64, Box<Choose>),
    /// Two computers sync now, or could not be told to.
    Introduced((u16, u16), bool),
    Invitation(Option<String>),
    Met,
}

impl Gateway {
    pub fn new(address: &str, key: &str) -> Result<Self> {
        let origin =
            Url::parse(address.trim()).map_err(|_| anyhow::anyhow!("Enter the server address."))?;
        ensure!(
            origin.host_str().is_some()
                && origin.username().is_empty()
                && origin.password().is_none()
                && origin.query().is_none()
                && origin.fragment().is_none()
                && origin.path() == "/",
            "Enter only the server address."
        );
        ensure!(
            origin.scheme() == "https"
                || (cfg!(any(target_abi = "sim", test))
                    && origin.scheme() == "http"
                    && origin.host_str() == Some("127.0.0.1")),
            "Use a private HTTPS address."
        );
        Ok(Self::Manual(origin, Self::authorize(key.trim())?))
    }

    fn authorize(key: &str) -> Result<header::HeaderValue> {
        ensure!(
            key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()),
            "The key needs 64 hexadecimal digits."
        );
        let mut auth = header::HeaderValue::from_str(&format!("Bearer {key}"))?;
        auth.set_sensitive(true);
        Ok(auth)
    }

    pub fn pair(mut link: Link) -> Result<Reply> {
        let invitation = Self::Paired(link.clone());
        let data = invitation.exchange(PAIR, Some(&link.claim()), 1024)?;
        link.accept(serde_json::from_slice(&data)?)?;
        Ok(Reply::Paired(Box::new(Self::Paired(link)), true))
    }

    /// Trade a scanned code for this phone's own key, and remember it beside
    /// the computers the phone has.
    pub fn join((mut fleet, mut home): (Fleet, Home)) -> Result<Reply> {
        fleet.check_room(&home)?;
        let data = Self::Home(home.clone())
            .exchange(PAIR, Some(&home.claim()), 1024)
            .map_err(|error| {
                if removed(&error) {
                    anyhow::anyhow!("This code was used or is too old. Show a new one.")
                } else {
                    error
                }
            })?;
        home.accept(serde_json::from_slice(&data)?)?;
        fleet.put(home);
        fleet.eager = false;
        fleet.wake();
        let kept = vault::change(|all| all.clone_from(&fleet)).is_ok();
        Ok(Reply::Paired(Box::new(Self::Fleet(fleet)), kept))
    }

    /// The computers from last time.
    #[expect(clippy::unnecessary_wraps, reason = "answers like every other request")]
    pub fn recall((): ()) -> Result<Reply> {
        Ok(vault::load().map_or(Reply::Alone, |mut fleet| {
            fleet.eager = true;
            Reply::Paired(Box::new(Self::Fleet(fleet)), true)
        }))
    }

    /// Drop the remembered computers.
    pub fn forget(&self) {
        if matches!(self, Self::Fleet(_)) {
            vault::forget();
        }
    }

    pub const fn fleet(&self) -> Option<&Fleet> {
        match self {
            Self::Fleet(fleet) => Some(fleet),
            _ => None,
        }
    }

    fn destination(&self) -> Result<(Url, header::HeaderValue)> {
        match self {
            Self::Manual(url, key) => Ok((url.clone(), key.clone())),
            Self::Paired(link) => {
                let url = Url::parse(link.route(TUNNEL)?)?;
                Ok((url, Self::authorize(&link.secret)?))
            }
            Self::Home(home) => Ok((Url::parse(&home.origin())?, Self::authorize(&home.secret)?)),
            Self::Fleet(_) => bail!("Choose a computer."),
        }
    }

    fn request(&self, path: &str, body: Option<&impl Serialize>) -> Result<Vec<u8>> {
        self.exchange(&format!("v1/{path}"), body, LIMIT)
    }

    /// A path both sides name in one place.
    fn outright(&self, path: &str, body: &str) -> Result<Vec<u8>> {
        self.exchange(path.trim_start_matches('/'), Some(&body), LIMIT)
    }

    fn exchange(&self, path: &str, body: Option<&impl Serialize>, limit: u64) -> Result<Vec<u8>> {
        let data = body
            .map(serde_json::to_vec)
            .transpose()?
            .map(|data| ("application/json", reqwest::blocking::Body::from(data)));
        self.transmit(path, data, limit)
    }

    fn transmit(
        &self,
        path: &str,
        body: Option<(&str, reqwest::blocking::Body)>,
        limit: u64,
    ) -> Result<Vec<u8>> {
        let tls = match self {
            Self::Manual(..) => crate::link::tls()?,
            Self::Paired(link) => link.phone_tls()?,
            Self::Home(home) => home.tls()?,
            Self::Fleet(_) => bail!("Choose a computer."),
        };
        let mut client = Client::builder()
            .use_preconfigured_tls(tls)
            .retry(reqwest::retry::never())
            .no_proxy()
            .redirect(redirect::Policy::none())
            .timeout(Duration::from_secs(if path == upload::PATH {
                95
            } else {
                20
            }));
        if let Self::Home(home) = self {
            client = client.resolve(NAME, home.reach(TUNNEL)?);
        }
        let client = client.build()?;
        let (origin, auth) = self.destination()?;
        let endpoint = origin.join(path)?;
        let request = if let Some((mime, data)) = body {
            client
                .post(endpoint)
                .header(header::CONTENT_TYPE, mime)
                .body(data)
        } else {
            client.get(endpoint)
        };
        let response = request
            .header(header::AUTHORIZATION, auth)
            .send()
            .map_err(|_| {
                anyhow::anyhow!("Could not reach this computer. Refresh before retrying.")
            })?;
        Self::check_status(path, response.status().as_u16())?;
        let mut data = Vec::new();
        let bytes = response
            .take(limit.saturating_add(1))
            .read_to_end(&mut data)?;
        ensure!(
            u64::try_from(bytes)? <= limit,
            "Response exceeds the size limit."
        );
        Ok(data)
    }

    fn check_status(path: &str, code: u16) -> Result<()> {
        match code {
            200 | 202 => (),
            401 => bail!(Removed),
            403 if path == "v1/decision" => {
                bail!("Review tools on the computer for this connection.")
            }
            409 if path == "v1/drafts" => {
                bail!("Draft changed or undo expired. Reopen drafts or save a copy.")
            }
            409 if path == "v1/decision" => {
                bail!("That request is no longer pending. Refresh to see the latest activity.")
            }
            403 => bail!("This computer is read only."),
            409 if path == "v1/run" || path == upload::PATH => {
                bail!("Conversation changed or busy. Refresh before sending again.")
            }
            409 => bail!("Could not apply the change. Refresh and try again."),
            413 | 422 if path == upload::PATH => {
                bail!("Check the attachment sizes and contents before sending again.")
            }
            413 | 422 => bail!("Check the message and try again."),
            429 => bail!("The computer is busy. Wait for a run to finish."),
            _ => bail!("The computer did not confirm this request. Refresh before retrying."),
        }
        Ok(())
    }

    fn workspace(&self) -> Result<Reply> {
        let ws: Workspace = serde_json::from_slice(&self.request("workspace", None::<&()>)?)?;
        ensure!(
            ws.threads.len() <= 4096
                && ws.pending_reviews.len() <= 4096
                && ws.projects.len() <= 2048
                && ws.providers.len() <= 64
                && ws.prompts.len() <= 100,
            "Workspace index exceeds its limit."
        );
        Ok(Reply::Projects(ws))
    }

    fn messages(&self, id: i64, before: i64) -> Result<Reply> {
        let data = self.request(&format!("history/{id}/{before}"), None::<&()>)?;
        let transcript: Transcript = serde_json::from_slice(&data)?;
        if let Some(live) = &transcript.activity {
            ensure!(
                live.preview.len() <= crate::live::PREVIEW_BYTES
                    && live.last_tool.len() <= 1024
                    && live
                        .review
                        .as_ref()
                        .is_none_or(|r| !r.what.trim().is_empty()
                            && r.what.len() <= 8192
                            && r.ticket.len() == 32
                            && r.ticket.bytes().all(|b| b.is_ascii_hexdigit())),
                "Invalid live activity."
            );
        }
        let mut previous = 0;
        ensure!(transcript.messages.len() <= 40, "Too many messages.");
        for message in &transcript.messages {
            ensure!(
                message.id > previous && (before == 0 || message.id < before),
                "Unexpected message order."
            );
            previous = message.id;
        }
        if let Some(older) = transcript.older {
            ensure!(
                transcript.messages.first().is_some_and(|m| m.id == older),
                "Invalid history cursor."
            );
        }
        Ok(Reply::Messages(id, before, transcript))
    }

    fn branch_action(&self, query: Query) -> Result<Reply> {
        match query {
            Query::Rewind(point) => {
                let data = self
                    .request("rewind", Some(&point))
                    .context("Could not confirm rewind. Check Branches before trying again.")?;
                Ok(Reply::Created(serde_json::from_slice(&data)?))
            }
            Query::Fork(id, version, body, resend) => {
                let data = self
                    .request(
                        "branch",
                        Some(&json!({"id":id,"version":version,"body":body,"resend":resend})),
                    )
                    .context("Branch request failed. Check Projects before retrying.")?;
                Ok(Reply::Created(serde_json::from_slice(&data)?))
            }
            Query::Tree(id, after) => {
                let data = self.request("branches", Some(&json!({"id":id,"after":after})))?;
                let branches: Vec<Branch> = serde_json::from_slice(&data)?;
                ensure!(branches.len() <= 100, "Unexpected branch count");
                Ok(Reply::Tree(branches))
            }
            Query::Redo(id, version) => {
                self.request("redo", Some(&json!({"id":id,"version":version})))?;
                Ok(Reply::Changed)
            }
            _ => bail!("Invalid branch request"),
        }
    }

    fn drafts(&self, project: i64, action: DraftOperation, managed: bool) -> Result<Reply> {
        let mut before = match &action {
            DraftOperation::List(cursor) => *cursor,
            _ => 0,
        };
        let data = action.request(project, managed)?;
        let response = self.request("drafts", Some(&data))?;
        let page: DraftPage = if managed {
            serde_json::from_slice(&response)?
        } else {
            DraftPage {
                rows: serde_json::from_slice(&response)?,
                undo: None,
            }
        };
        if let Some(undo) = &page.undo {
            ensure!(
                undo.id.len() == 32 && undo.id.bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid undo reference."
            );
        }
        ensure!(page.rows.len() <= 16, "Too many saved drafts.");
        for row in &page.rows {
            ensure!(
                row.seq > 0
                    && (before == 0 || row.seq < before)
                    && row.id.len() == 32
                    && row.id.bytes().all(|v| v.is_ascii_hexdigit())
                    && row.body.len() <= crate::send_grace::MAX_PROMPT_BYTES
                    && !row.body.trim().is_empty()
                    && !row.body.contains('\0'),
                "Invalid saved draft."
            );
            before = row.seq;
        }
        Ok(Reply::Drafts(project, action, page))
    }

    fn checked_send(&self, id: i64, body: &str, target: Delivery) -> Result<Delivery> {
        let payload = json!({"id":id,"body":body,"delivery":target});
        let next: Delivery = serde_json::from_slice(&self.request("run", Some(&payload))?)?;
        ensure!(
            target.route == next.route && next.after.is_some() && target.after != next.after,
            "Unconfirmed send. Check the conversation before retrying."
        );
        Ok(next)
    }

    fn send_files(&self, send: Dispatch) -> Result<Reply> {
        let body = send.stream()?;
        let data = self.transmit(upload::PATH, Some((upload::TYPE, body)), 4096)?;
        let next: Delivery = serde_json::from_slice(&data)?;
        ensure!(
            next.route == send.target.route
                && next.after.is_some()
                && next.after != send.target.after,
            "Unconfirmed upload. Check the conversation before retrying."
        );
        Ok(if send.queued {
            Reply::Delivered(send.id, send.item, send.target, next)
        } else {
            Reply::Sent(send.id, send.item)
        })
    }

    fn catalog(&self, search: String) -> Result<Reply> {
        let matches: Vec<String> =
            serde_json::from_slice(&self.request("prompts", Some(&search))?)?;
        ensure!(matches.len() <= 100, "Too many prompts.");
        Ok(Reply::Catalog(search, matches))
    }

    fn create(&self, project: i64, provider: String, parent: Option<i64>) -> Result<Reply> {
        let payload = json!({"project":project,"provider":provider,"parent":parent});
        let data = self.request("thread", Some(&payload))?;
        Ok(Reply::Created(Thread {
            project,
            id: serde_json::from_slice(&data)?,
            parent,
            provider,
            title: String::new(),
            status: String::from("idle"),
        }))
    }

    /// What the pages around a conversation need.
    fn beside(&self, query: Query) -> Result<Reply> {
        let none = None::<&()>;
        Ok(match query {
            Query::Usage(range) => {
                let data = self.request(&format!("usage/{range}"), none)?;
                Reply::Usage(serde_json::from_slice(&data)?)
            }
            Query::Pulls => Reply::Pulls(serde_json::from_slice(&self.request("pulls", none)?)?),
            Query::Tasks(id) => {
                let data = self.request(&format!("tasks/{id}"), none)?;
                Reply::Tasks(id, serde_json::from_slice(&data)?)
            }
            Query::ChangeTask(edit) => {
                let data = self.request("tasks", Some(&edit))?;
                Reply::Tasks(edit.thread, serde_json::from_slice(&data)?)
            }
            Query::Models(_) => {
                Reply::Models(serde_json::from_slice(&self.request("models", none)?)?)
            }
            Query::Organize(order) => {
                self.request("organize", Some(&order))?;
                Reply::Organized
            }
            Query::Choose(choice) => {
                let data = self.request("model", Some(&choice))?;
                Reply::Chosen(serde_json::from_slice(&data)?, Box::new(choice))
            }
            Query::Invite(workspace) => {
                let data = self.outright(crate::home::INTRODUCE, &workspace)?;
                Reply::Invitation(serde_json::from_slice(&data)?)
            }
            Query::Meet(code) => {
                self.outright(crate::home::MEET, &code)?;
                Reply::Met
            }
            _ => bail!("Invalid request"),
        })
    }

    fn earlier(&self, id: i64, version: i64, depth: u32) -> Result<Reply> {
        let body = json!({"id":id,"version":version,"depth":depth});
        let prior: Revision = serde_json::from_slice(&self.request("revision", Some(&body))?)?;
        ensure!(
            depth > 0 && prior.depth == depth && depth <= prior.total,
            "Unexpected revision."
        );
        Ok(Reply::Earlier(prior))
    }

    pub fn execute(&self, query: Query) -> Result<Reply> {
        ensure!(!crate::SAMPLES, "Made-up data only.");
        self.answer(query)
    }

    fn answer(&self, query: Query) -> Result<Reply> {
        if let Self::Fleet(fleet) = self {
            return fleet.execute(query);
        }
        match query {
            Query::Upload(send) => self.send_files(*send),
            Query::Disconnect => {
                self.exchange(UNPAIR, Some(&()), 1024).context(
                    "Disconnected here. Check the computer's device list to confirm removal.",
                )?;
                Ok(Reply::Disconnected)
            }
            Query::Projects => self.workspace(),
            q @ (Query::Usage(_)
            | Query::Pulls
            | Query::Tasks(_)
            | Query::ChangeTask(_)
            | Query::Organize(_)
            | Query::Models(_)
            | Query::Choose(_)
            | Query::Introduce(..)
            | Query::Invite(_)
            | Query::Meet(_)) => self.beside(q),
            Query::Drafts(project, action, managed) => self.drafts(project, action, managed),
            q @ (Query::Fork(..) | Query::Tree(..) | Query::Redo(..) | Query::Rewind(..)) => {
                self.branch_action(q)
            }
            Query::Catalog(_, search) => self.catalog(search),
            Query::Earlier(id, version, depth) => self.earlier(id, version, depth),
            Query::Messages(id, before) => self.messages(id, before),
            Query::Create(project, provider, parent) => self.create(project, provider, parent),
            Query::Run(id, body, target) => {
                self.checked_send(id, &body, target)?;
                Ok(Reply::Sent(id, body.into()))
            }
            Query::Queued(id, body, target) => {
                let next = self.checked_send(id, &body, target)?;
                Ok(Reply::Delivered(id, body.into(), target, next))
            }
            Query::Edit(id, version, body) => {
                self.request(
                    "edit",
                    Some(&json!({"id":id,"version":version,"body":body})),
                )?;
                Ok(Reply::Changed)
            }
            Query::Undo(id, version) => {
                self.request("undo", Some(&json!({"id":id,"version":version})))?;
                Ok(Reply::Changed)
            }
            Query::Decision(answer) => {
                self.request("decision", Some(&answer))?;
                Ok(Reply::Changed)
            }
            Query::Stop(id, turn) => {
                self.request("stop", Some(&json!({"id":id,"turn":turn})))?;
                Ok(Reply::Changed)
            }
        }
    }
}
