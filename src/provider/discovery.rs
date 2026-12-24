mod listing;
mod opencode;
pub use listing::{ListedModel, split_effort};
pub use opencode::OpenCodeModel;
mod limits;
mod reset;
use super::{
    auth::{AccountRequest, AccountStatus},
    cancelled, configure_home, missing,
};
use crate::{
    Error, Profile, Result, check,
    rpc::{invalid, string},
};
use serde_json::{Value, json};
use std::{process::Stdio, sync::atomic::AtomicBool, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines, Take},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::timeout,
};

pub struct Challenge {
    pub url: String,
    pub code: Option<String>,
}

pub struct AvailableModel {
    pub id: String,
    pub label: String,
    pub default: String,
    pub levels: Vec<String>,
    pub preferred: bool,
}

struct Client {
    child: Child,
    input: ChildStdin,
    events: Lines<BufReader<Take<ChildStdout>>>,
    completed: Vec<Value>,
    pending: Option<String>,
}

impl Client {
    async fn start(p: &Profile) -> Result<Self> {
        check(p.command == "codex", "Expected a Codex profile")?;
        let mut cmd = Command::new("codex");
        configure_home(&mut cmd, p)?;
        let mut child = cmd
            .arg("app-server")
            .current_dir("/")
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| invalid("Codex unavailable. Check the installation and PATH."))?;
        let input = child.stdin.take().ok_or_else(missing)?;
        let events =
            BufReader::new(child.stdout.take().ok_or_else(missing)?.take(4_194_304)).lines();
        let mut client = Self {
            child,
            input,
            events,
            completed: vec![],
            pending: None,
        };
        client.request(1,"initialize",json!({"clientInfo":{"name":"tasto","title":"BooCode","version":env!("CARGO_PKG_VERSION")}})).await?;
        client.send(json!({"method":"initialized"})).await?;
        Ok(client)
    }

    async fn send(&mut self, event: Value) -> Result<()> {
        self.input
            .write_all(format!("{event}\n").as_bytes())
            .await?;
        Ok(())
    }

    async fn event(&mut self) -> Result<Value> {
        let line = self
            .events
            .next_line()
            .await?
            .ok_or_else(|| invalid("Codex closed the connection"))?;
        let data: Value =
            serde_json::from_str(&line).map_err(|_| invalid("Invalid Codex response"))?;
        if data.get("method").and_then(Value::as_str) == Some("account/login/completed")
            && let Some(params) = data.get("params")
        {
            check(self.completed.len() < 16, "Too many sign-in responses")?;
            self.completed.push(params.clone());
        }
        Ok(data)
    }

    async fn request(&mut self, id: u32, method: &str, params: Value) -> Result<Value> {
        self.send(json!({"id":id,"method":method,"params":params}))
            .await?;
        for _ in 0..256 {
            let mut data = self.event().await?;
            if data.get("id").and_then(Value::as_u64) == Some(id.into())
                && data.get("method").is_none()
            {
                return data.get_mut("result").map(Value::take).ok_or_else(||invalid("Codex declined the request. Check your account or try another sign-in method."));
            }
        }
        Err(invalid("Codex response limit reached"))
    }

    async fn login(&mut self, device: bool, notify: impl FnOnce(Challenge)) -> Result<()> {
        let kind = if device {
            "chatgptDeviceCode"
        } else {
            "chatgpt"
        };
        let reply = self
            .request(2, "account/login/start", json!({"type":kind}))
            .await?;
        let id = string(&reply, "loginId")?.to_owned();
        check(
            !id.is_empty() && id.len() <= 256,
            "Invalid login identifier",
        )?;
        self.pending = Some(id.clone());
        check(string(&reply, "type")? == kind, "Unexpected sign-in method")?;
        notify(challenge(&reply, device)?);
        for _ in 0..4096 {
            if let Some(completion) = self
                .completed
                .iter()
                .find(|v| v.get("loginId").and_then(Value::as_str) == Some(&id))
            {
                self.pending = None;
                return check(
                    completion.get("success") == Some(&Value::Bool(true)),
                    "Codex sign-in failed. Try another method or start again.",
                );
            }
            self.event().await?;
        }
        Err(invalid("Too many updates during sign-in"))
    }

    async fn account(
        &mut self,
        op: AccountRequest,
        notify: impl FnOnce(Challenge),
    ) -> Result<AccountStatus> {
        match op {
            AccountRequest::Status => (),
            AccountRequest::SignIn | AccountRequest::Device => {
                self.login(op == AccountRequest::Device, notify).await?;
            }
            AccountRequest::SignOut => {
                self.request(2, "account/logout", Value::Null).await?;
            }
        }
        let data = self
            .request(3, "account/read", json!({"refreshToken":false}))
            .await?;
        let account = data
            .get("account")
            .ok_or_else(|| invalid("Missing Codex account"))?;
        if account.is_null() {
            return Ok(AccountStatus::SignedOut);
        }
        let label = match string(account, "type")? {
            "apiKey" => "API key".to_owned(),
            "chatgpt" => {
                let email = account
                    .get("email")
                    .and_then(Value::as_str)
                    .filter(|e| {
                        e.len() <= 160 && e.contains('@') && !e.chars().any(char::is_control)
                    })
                    .unwrap_or("ChatGPT");
                let plan = account.get("planType").and_then(Value::as_str).filter(|s| {
                    s.len() < 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                });
                plan.map_or_else(|| email.into(), |p| format!("{email} · {p}"))
            }
            _ => return Err(invalid("Unrecognized Codex account")),
        };
        Ok(AccountStatus::Connected(label))
    }

    async fn close(mut self) {
        if let Some(id) = self.pending.take() {
            let _cancelled = timeout(
                Duration::from_secs(2),
                self.request(4, "account/login/cancel", json!({"loginId":id})),
            )
            .await;
        }
        drop(self.input);
        if timeout(Duration::from_millis(350), self.child.wait())
            .await
            .is_err()
        {
            let _reaped = self.child.kill().await;
        }
    }

    async fn models(&mut self, p: &Profile) -> Result<Vec<AvailableModel>> {
        let mut models = vec![];
        let mut cursor = None;
        for id in 2..=17 {
            let data = self
                .request(id, "model/list", json!({"cursor":cursor,"limit":100}))
                .await?;
            let rows = data
                .get("data")
                .and_then(Value::as_array)
                .ok_or_else(|| invalid("Invalid model list"))?;
            for row in rows.iter().take(256) {
                if let Some(entry) = parse_model(p, row) {
                    models.push(entry);
                }
            }
            cursor = data
                .get("nextCursor")
                .and_then(Value::as_str)
                .map(str::to_owned);
            if cursor.is_none() || models.len() >= 256 {
                return Ok(models);
            }
        }
        Err(invalid("Model pagination limit reached"))
    }
}

fn parse_model(p: &Profile, row: &Value) -> Option<AvailableModel> {
    let id = row.get("model")?.as_str()?;
    if row.get("hidden").and_then(Value::as_bool) != Some(false) || !p.accepts_model(id) {
        return None;
    }
    let label = row
        .get("displayName")?
        .as_str()?
        .chars()
        .filter(|c| !c.is_control())
        .take(96)
        .collect();
    let levels = row
        .get("supportedReasoningEfforts")?
        .as_array()?
        .iter()
        .filter_map(|v| v.get("reasoningEffort")?.as_str())
        .filter(|s| p.clone().apply_effort(s).is_ok())
        .take(12)
        .map(str::to_owned)
        .collect();
    let default = row
        .get("defaultReasoningEffort")?
        .as_str()?
        .chars()
        .filter(char::is_ascii_alphabetic)
        .take(24)
        .collect();
    Some(AvailableModel {
        id: id.into(),
        label,
        default,
        levels,
        preferred: row.get("isDefault").and_then(Value::as_bool) == Some(true),
    })
}

fn challenge(data: &Value, device: bool) -> Result<Challenge> {
    let url = string(data, if device { "verificationUrl" } else { "authUrl" })?;
    check(
        url.len() <= 8192
            && url.starts_with("https://auth.openai.com/")
            && url.bytes().all(|c| c.is_ascii_graphic() && c != b'\\'),
        "Unexpected Codex sign-in address",
    )?;
    let code = if device {
        let code = string(data, "userCode")?.trim();
        check(
            (1..=64).contains(&code.len())
                && code.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'),
            "Invalid device code",
        )?;
        Some(code.to_owned())
    } else {
        None
    };
    Ok(Challenge {
        url: url.into(),
        code,
    })
}

pub(super) async fn account(
    p: &Profile,
    op: AccountRequest,
    cancel: &AtomicBool,
    notify: impl FnOnce(Challenge),
) -> Result<AccountStatus> {
    let mut client = timeout(Duration::from_secs(10), Client::start(p))
        .await
        .map_err(|_| invalid("Codex did not start"))??;
    let seconds = if matches!(op, AccountRequest::Device | AccountRequest::SignIn) {
        300
    } else {
        12
    };
    let result = tokio::select! {
        result=client.account(op,notify)=>result,
        ()=cancelled(cancel,None)=>Err(Error::Stopped),
        ()=tokio::time::sleep(Duration::from_secs(seconds))=>Err(invalid("Account request timed out")),
    };
    client.close().await;
    result
}

impl Profile {
    /// Request a fresh, bounded model list from this account's Codex app server.
    /// # Errors
    /// Refuses unrecognized profiles, missing commands and invalid responses.
    pub fn codex_catalog(&self) -> Result<Vec<AvailableModel>> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            timeout(Duration::from_secs(12), async {
                let mut client = Client::start(self).await?;
                let result = client.models(self).await;
                client.close().await;
                result
            })
            .await
            .map_err(|_| invalid("Codex model discovery timed out"))?
        })
    }
}
