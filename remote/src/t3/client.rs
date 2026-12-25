//! Talking to T3 Code: signing in as a linked environment, and calling the
//! tools it offers to those.
use super::link::{Link, Server, now};
use crate::grants::random;
use anyhow::{Context, anyhow};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client, RequestBuilder, StatusCode, Url, header, redirect};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Duration;

/// What tells T3 Code that this is an environment and not an app.
const SOFTWARE: &str = "t3code-peer-link";
const BACK: &str = "http://127.0.0.1/boocode/linked";
const PROTOCOL: &str = "2025-06-18";
const FORM: &str = "application/x-www-form-urlencoded";
const JSON: &str = "application/json";
/// Answers are small: names, and why something was refused.
const ANSWER: usize = 4 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Fault {
    #[error("T3 Code does not answer")]
    Closed,
    /// The link is no longer good there.
    #[error("The link ended")]
    Ended,
    #[error("{message}")]
    Refused { code: String, message: String },
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

type Result<T> = std::result::Result<T, Fault>;

fn refused(message: &str) -> Fault {
    Fault::Refused {
        code: String::new(),
        message: message.into(),
    }
}

/// Nothing of a request is told: it may hold the code or the key.
fn lost(error: &reqwest::Error) -> Fault {
    if error.is_connect() {
        Fault::Closed
    } else if error.is_timeout() {
        refused("T3 Code took too long to answer. It is tried again.")
    } else {
        refused("The connection to T3 Code broke. It is tried again.")
    }
}

fn client() -> Result<Client> {
    let client = Client::builder()
        .use_preconfigured_tls(crate::link::tls()?)
        .retry(reqwest::retry::never())
        .no_proxy()
        .redirect(redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_mins(2))
        .build();
    client.map_err(|e| Fault::Other(e.into()))
}

fn at(origin: &Url, path: &str) -> Result<Url> {
    origin.join(path).map_err(|e| Fault::Other(e.into()))
}

struct Answer {
    status: StatusCode,
    session: Option<header::HeaderValue>,
    body: Vec<u8>,
}

impl Answer {
    async fn of(request: RequestBuilder) -> Result<Self> {
        let mut answer = request.send().await.map_err(|e| lost(&e))?;
        let session = answer.headers().get("mcp-session-id").cloned();
        let mut body = Vec::new();
        for _ in 0..=ANSWER {
            let Some(piece) = answer.chunk().await.map_err(|e| lost(&e))? else {
                break;
            };
            if body.len().saturating_add(piece.len()) > ANSWER {
                return Err(refused("T3 Code's answer is too long."));
            }
            body.extend_from_slice(&piece);
        }
        Ok(Self {
            status: answer.status(),
            session,
            body,
        })
    }

    /// The answer itself, whether it came whole or as the end of a stream.
    fn read(&self) -> Result<Value> {
        let text = String::from_utf8_lossy(&self.body);
        let last = text.lines().rev().find_map(|l| l.strip_prefix("data:"));
        serde_json::from_str(last.unwrap_or(&text).trim())
            .map_err(|_| refused("This version of T3 Code answers in a way BooCode does not know."))
    }
}

/// Makes sure that this is the T3 Code whose files are here, before it gets a
/// code or a key: another program may answer at an address it left.
async fn meet(client: &Client, server: &Server) -> Result<()> {
    let url = at(&server.origin, "/.well-known/t3/environment")?;
    let hello = Answer::of(client.get(url).timeout(Duration::from_secs(5))).await?;
    let known = hello.status == StatusCode::OK
        && hello.read().is_ok_and(|v| {
            v.get("environmentId").and_then(Value::as_str) == Some(server.environment.as_str())
        });
    if known { Ok(()) } else { Err(Fault::Closed) }
}

fn field<'a>(from: &'a Value, name: &str) -> Result<&'a str> {
    from.get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| refused(TOO_OLD))
}

const TOO_OLD: &str = "This version of T3 Code cannot be linked with BooCode.";

fn post(client: &Client, url: Url, mime: &str, body: String) -> RequestBuilder {
    client
        .post(url)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT, JSON)
        .body(body)
}

/// Sign in with a code the person made there.
pub async fn link(server: &Server, code: &str) -> Result<Link> {
    let client = client()?;
    meet(&client, server).await?;
    let app = json!({"client_name":"BooCode","redirect_uris":[BACK],"software_id":SOFTWARE});
    let url = at(&server.origin, "/oauth/mcp/register")?;
    let app = Answer::of(post(&client, url, JSON, app.to_string())).await?;
    if app.status != StatusCode::CREATED {
        return Err(refused(TOO_OLD));
    }
    let app = app.read()?;
    let name = field(&app, "client_id")?;
    let resource = at(&server.origin, "/mcp")?;
    let (ticket, proof) = allowed(&client, server, (name, code)).await?;
    let form = form(&[
        ("grant_type", "authorization_code"),
        ("code", &ticket),
        ("redirect_uri", BACK),
        ("client_id", name),
        ("code_verifier", &proof),
        ("resource", resource.as_str()),
    ])?;
    let url = at(&server.origin, "/oauth/mcp/token")?;
    let key = Answer::of(post(&client, url, FORM, form)).await?;
    if key.status != StatusCode::OK {
        return Err(refused("T3 Code did not agree to the link."));
    }
    let link = Link {
        environment: server.environment.clone(),
        client: name.to_owned(),
        token: field(&key.read()?, "access_token")?.to_owned(),
        used: now(),
        ended: false,
    };
    // Better to hear now that it does not work than with the first turn.
    T3::open(server, &link).await?;
    Ok(link)
}

/// Shows the person's code. Returns the ticket for a key, and what proves
/// that it is ours.
async fn allowed(
    client: &Client,
    server: &Server,
    (name, code): (&str, &str),
) -> Result<(String, String)> {
    let (proof, state) = (random()?, random()?);
    let resource = at(&server.origin, "/mcp")?;
    let asked = json!({
        "authorization": {
            "response_type": "code", "client_id": name, "redirect_uri": BACK,
            "code_challenge": URL_SAFE_NO_PAD.encode(Sha256::digest(&proof)),
            "code_challenge_method": "S256", "state": state, "resource": resource.as_str(),
        },
        "decision": {"_tag": "pairing-code", "access": "full-access", "code": code},
    });
    let url = at(&server.origin, "/oauth/mcp/decision")?;
    let said = Answer::of(post(client, url, JSON, asked.to_string())).await?;
    if said.status != StatusCode::OK {
        return Err(refused(
            "T3 Code did not take this code. Make a new link there and paste it here.",
        ));
    }
    let said = said.read()?;
    let back = Url::parse(field(&said, "redirectTo")?).context("T3 Code's answer is damaged")?;
    let part = |name: &str| {
        let found = back.query_pairs().find(|(key, _)| key == name);
        found.map(|(_, value)| value.into_owned())
    };
    match (part("code"), part("state") == Some(state)) {
        (Some(ticket), true) => Ok((ticket, proof)),
        _ => Err(refused("T3 Code did not agree to the link.")),
    }
}

fn form(fields: &[(&str, &str)]) -> Result<String> {
    let url = Url::parse_with_params("http://x/", fields).map_err(|e| Fault::Other(e.into()))?;
    Ok(url.query().unwrap_or_default().to_owned())
}

pub async fn unlink(server: &Server, link: &Link) -> Result<()> {
    let client = client()?;
    meet(&client, server).await?;
    let form = form(&[("token", &link.token), ("client_id", &link.client)])?;
    let request = client
        .post(at(&server.origin, "/oauth/mcp/revoke")?)
        .timeout(Duration::from_secs(5))
        .header(header::CONTENT_TYPE, FORM);
    Answer::of(request.body(form)).await.map(drop)
}

/// An open talk with T3 Code.
pub struct T3 {
    client: Client,
    url: Url,
    key: header::HeaderValue,
    session: Option<header::HeaderValue>,
    asked: u64,
}

impl T3 {
    pub async fn open(server: &Server, link: &Link) -> Result<Self> {
        if link.environment != server.environment {
            return Err(Fault::Ended);
        }
        let client = client()?;
        meet(&client, server).await?;
        let key = header::HeaderValue::from_str(&format!("Bearer {}", link.token));
        let mut key = key.map_err(|_| Fault::Ended)?;
        key.set_sensitive(true);
        let mut t3 = Self {
            client,
            url: at(&server.origin, "/mcp")?,
            key,
            session: None,
            asked: 0,
        };
        let about = json!({"protocolVersion": PROTOCOL, "capabilities": {},
            "clientInfo": {"name": "BooCode", "version": env!("CARGO_PKG_VERSION")}});
        t3.ask("initialize", &about).await?;
        Ok(t3)
    }

    async fn ask(&mut self, method: &str, with: &Value) -> Result<Value> {
        self.asked = self.asked.saturating_add(1);
        let body = json!({"jsonrpc":"2.0","id":self.asked,"method":method,"params":with});
        let mut request = self
            .client
            .post(self.url.clone())
            .header(header::AUTHORIZATION, self.key.clone())
            .header(header::CONTENT_TYPE, JSON)
            .header(header::ACCEPT, "application/json, text/event-stream")
            .header("mcp-protocol-version", PROTOCOL);
        if let Some(session) = &self.session {
            request = request.header("mcp-session-id", session.clone());
        }
        let answer = Answer::of(request.body(body.to_string())).await?;
        match answer.status {
            StatusCode::OK => (),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(Fault::Ended),
            status => return Err(refused(&format!("T3 Code answered with {status}."))),
        }
        let mut told = answer.read()?;
        self.session = answer.session.or_else(|| self.session.take());
        if let Some(error) = told.get("error") {
            let why = error.get("message").and_then(Value::as_str);
            return Err(refused(why.unwrap_or("T3 Code did not say why.")));
        }
        let result = told.get_mut("result").map(Value::take);
        result.ok_or_else(|| Fault::Other(anyhow!("T3 Code gave an empty answer")))
    }

    pub async fn call(&mut self, tool: &str, with: Value) -> Result<Value> {
        let asked = json!({"name": tool, "arguments": with});
        let mut result = self.ask("tools/call", &asked).await?;
        if result.get("isError").and_then(Value::as_bool) == Some(true) {
            let why = result.pointer("/content/0/text").and_then(Value::as_str);
            let why = why.unwrap_or("T3 Code did not say why.");
            let told: Value = serde_json::from_str(why).unwrap_or_default();
            let part = |name| told.get(name).and_then(Value::as_str).map(str::to_owned);
            return Err(Fault::Refused {
                code: part("code").unwrap_or_default(),
                message: part("message").unwrap_or_else(|| why.to_owned()),
            });
        }
        let given = result.get_mut("structuredContent").map(Value::take);
        given.ok_or_else(|| Fault::Other(anyhow!("T3 Code gave an empty answer")))
    }
}
