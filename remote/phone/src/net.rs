use crate::link::{Link, PAIR, UNPAIR};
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
    pub provider: String,
    pub title: String,
    pub status: String,
}
#[derive(Deserialize)]
pub struct Provider {
    pub name: String,
    pub usage: Option<String>,
    pub usage_status: Option<String>,
    pub reset: Option<String>,
}
#[derive(Deserialize, Default)]
pub struct Workspace {
    #[serde(default)]
    pub palette: std::collections::BTreeMap<String, u32>,
    pub control: bool,
    pub projects: Vec<Project>,
    pub threads: Vec<Thread>,
    pub providers: Vec<Provider>,
    pub prompts: Vec<String>,
}
#[derive(Deserialize)]
pub struct Message {
    pub id: i64,
    pub role: String,
    pub body: String,
    pub edited: bool,
    #[serde(default)]
    pub can_redo: bool,
    pub version: i64,
}
#[derive(Deserialize, Default)]
pub struct Transcript {
    pub running: bool,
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
}

pub enum Query {
    Disconnect,
    Projects,
    Catalog(String),
    Earlier(i64, i64, u32),
    Messages(i64, i64),
    Create(i64, String, Option<i64>),
    Run(i64, String),
    Stop(i64, String),
    Edit(i64, i64, String),
    Undo(i64, i64),
    Redo(i64, i64),
    Fork(i64, i64, String, bool),
    Tree(i64, i64),
}

pub enum Reply {
    Disconnected,
    Paired(Box<Gateway>),
    Projects(Workspace),
    Catalog(String, Vec<String>),
    Tree(Vec<Branch>),
    Earlier(Revision),
    Messages(i64, i64, Transcript),
    Created(Thread),
    Sent(String),
    Changed,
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
        Ok(Reply::Paired(Box::new(Self::Paired(link))))
    }

    fn destination(&self) -> Result<(Url, header::HeaderValue)> {
        match self {
            Self::Manual(url, key) => Ok((url.clone(), key.clone())),
            Self::Paired(link) => {
                let url = Url::parse(link.route(TUNNEL)?)?;
                Ok((url, Self::authorize(&link.secret)?))
            }
        }
    }

    fn request(&self, path: &str, body: Option<&impl Serialize>) -> Result<Vec<u8>> {
        self.exchange(&format!("v1/{path}"), body, LIMIT)
    }

    fn exchange(&self, path: &str, body: Option<&impl Serialize>, limit: u64) -> Result<Vec<u8>> {
        let client = Client::builder()
            .use_preconfigured_tls(crate::link::tls()?)
            .retry(reqwest::retry::never())
            .no_proxy()
            .redirect(redirect::Policy::none())
            .timeout(Duration::from_secs(20))
            .build()?;
        let (origin, auth) = self.destination()?;
        let endpoint = origin.join(path)?;
        let request = if let Some(data) = body {
            client
                .post(endpoint)
                .header(header::CONTENT_TYPE, "application/json")
                .body(serde_json::to_vec(data)?)
        } else {
            client.get(endpoint)
        };
        let response = request
            .header(header::AUTHORIZATION, auth)
            .send()
            .map_err(|_| {
                anyhow::anyhow!("Could not reach this computer. Refresh before retrying.")
            })?;
        match response.status().as_u16() {
            200 | 202 => (),
            401 => bail!("The computer rejected this key."),
            403 => bail!("This computer is read only."),
            409 => bail!("Could not apply the change. Refresh and try again."),
            413 | 422 => bail!("Check the message and try again."),
            429 => bail!("The computer is busy. Wait for a run to finish."),
            _ => bail!("The computer did not confirm this request. Refresh before retrying."),
        }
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

    fn workspace(&self) -> Result<Reply> {
        let ws: Workspace = serde_json::from_slice(&self.request("workspace", None::<&()>)?)?;
        ensure!(
            ws.threads.len() <= 4096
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

    pub fn execute(&self, query: Query) -> Result<Reply> {
        match query {
            Query::Disconnect => {
                self.exchange(UNPAIR, Some(&()), 1024).context(
                    "Disconnected here. Check the computer's device list to confirm removal.",
                )?;
                Ok(Reply::Disconnected)
            }
            Query::Projects => self.workspace(),
            q @ (Query::Fork(..) | Query::Tree(..) | Query::Redo(..)) => self.branch_action(q),
            Query::Catalog(search) => {
                let matches: Vec<String> =
                    serde_json::from_slice(&self.request("prompts", Some(&search))?)?;
                ensure!(matches.len() <= 100, "Too many prompts.");
                Ok(Reply::Catalog(search, matches))
            }
            Query::Earlier(id, version, depth) => {
                let body = json!({"id":id,"version":version,"depth":depth});
                let prior: Revision =
                    serde_json::from_slice(&self.request("revision", Some(&body))?)?;
                ensure!(
                    depth > 0 && prior.depth == depth && depth <= prior.total,
                    "Unexpected revision."
                );
                Ok(Reply::Earlier(prior))
            }
            Query::Messages(id, before) => self.messages(id, before),
            Query::Create(project, provider, parent) => {
                let payload = json!({"project":project,"provider":provider,"parent":parent});
                let data = self.request("thread", Some(&payload))?;
                Ok(Reply::Created(Thread {
                    project,
                    id: serde_json::from_slice(&data)?,
                    provider,
                    title: String::new(),
                    status: String::from("idle"),
                }))
            }
            Query::Run(id, body) => {
                self.request("run", Some(&json!({"id":id,"body":body})))?;
                Ok(Reply::Sent(body))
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
            Query::Stop(id, turn) => {
                self.request("stop", Some(&json!({"id":id,"turn":turn})))?;
                Ok(Reply::Changed)
            }
        }
    }
}
