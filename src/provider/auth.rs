use super::{cancelled, configure_home, missing};
use crate::{Error, Profile, Result, check, rpc::invalid};
use std::{
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::{io::AsyncReadExt, process::Command};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountRequest {
    Status,
    SignIn,
    Device,
    SignOut,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountStatus {
    Connected(String),
    SignedOut,
}

/// The program behind the ChatGPT website, which signs in in a browser window.
const WEB: &str = "chatgpt-agent";

fn web_status(out: &[u8]) -> Result<AccountStatus> {
    #[derive(serde::Deserialize)]
    struct Ready {
        state: String,
    }
    let ready: Ready = serde_json::from_slice(out)
        .map_err(|_| invalid("Update chatgpt-agent to check this account"))?;
    match ready.state.as_str() {
        "ready" => Ok(AccountStatus::Connected("chatgpt.com".into())),
        "signed-out" => Ok(AccountStatus::SignedOut),
        // The window opens by itself with the first message.
        _ => Err(invalid("The ChatGPT window is closed. A message opens it.")),
    }
}

fn arguments(command: &str, op: AccountRequest) -> Result<&'static [&'static str]> {
    match (command, op) {
        (WEB, AccountRequest::Status) => Ok(&["ready", "--json"]),
        (WEB, AccountRequest::SignIn) => Ok(&["signin", "--timeout", "280"]),
        ("opencode", AccountRequest::Status) => {
            Ok(&["auth", "list", "--format", "json", "--standalone"])
        }
        ("claude", AccountRequest::Status) => Ok(&["auth", "status", "--json"]),
        ("claude", AccountRequest::SignIn) => Ok(&["auth", "login"]),
        ("claude", AccountRequest::SignOut) => Ok(&["auth", "logout"]),
        ("agy", AccountRequest::Status) => Ok(&["login", "--status"]),
        ("agy" | "grok", AccountRequest::SignOut) => Ok(&["logout"]),
        ("grok", AccountRequest::Status) => Ok(&["models"]),
        _ => Err(invalid("Use this provider’s own sign-in tool")),
    }
}

fn opencode_status(success: bool, out: &[u8]) -> Result<AccountStatus> {
    #[derive(serde::Deserialize)]
    struct Integration {
        connections: Vec<Connection>,
    }
    #[derive(serde::Deserialize)]
    struct Connection {
        id: String,
    }
    check(success, "OpenCode could not read its local connections")?;
    let list: Vec<Integration> = serde_json::from_slice(out)
        .map_err(|_| invalid("OpenCode did not return a connection list"))?;
    let count = list
        .iter()
        .flat_map(|entry| &entry.connections)
        .filter(|c| !c.id.trim().is_empty())
        .count();
    match count {
        0 => Ok(AccountStatus::SignedOut),
        1 => Ok(AccountStatus::Connected("1 saved connection".into())),
        n => Ok(AccountStatus::Connected(format!("{n} saved connections"))),
    }
}

/// `Signed in as name@place (Google OAuth).`, or a failure when nobody is.
fn agy_status(success: bool, out: &[u8]) -> AccountStatus {
    if !success {
        return AccountStatus::SignedOut;
    }
    let text = String::from_utf8_lossy(out);
    let label = text
        .split_whitespace()
        .take(64)
        .find(|w| w.contains('@') && w.len() <= 160)
        .unwrap_or("Antigravity");
    AccountStatus::Connected(label.trim_end_matches('.').to_owned())
}

/// Grok's model list says first when there is no account behind it.
fn grok_status(success: bool, out: &[u8]) -> Result<AccountStatus> {
    check(success, "Grok could not confirm the account")?;
    let text = String::from_utf8_lossy(out).to_lowercase();
    Ok(if text.contains("not authenticated") {
        AccountStatus::SignedOut
    } else {
        AccountStatus::Connected("Grok".into())
    })
}

fn status(success: bool, out: &[u8]) -> Result<AccountStatus> {
    let data: serde_json::Value =
        serde_json::from_slice(out).map_err(|_| invalid("Claude returned no account status"))?;
    match data.get("loggedIn").and_then(serde_json::Value::as_bool) {
        Some(true) if success => {
            let label = data
                .get("email")
                .and_then(serde_json::Value::as_str)
                .filter(|s| s.contains('@') && s.len() <= 160 && !s.chars().any(char::is_control))
                .unwrap_or("Claude");
            Ok(AccountStatus::Connected(label.into()))
        }
        Some(false) => Ok(AccountStatus::SignedOut),
        _ => Err(invalid("Claude could not confirm the account")),
    }
}

// Check each pipe before waiting for its peer. A blocked writer may
// otherwise hold the other pipe open for the entire sign-in timeout.
async fn account_stream(stream: impl AsyncReadExt + Unpin) -> Result<Vec<u8>> {
    const LIMIT: u64 = 65_536;
    let mut reader = stream.take(LIMIT + 1);
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).await?;
    check(
        reader.limit() > 0,
        "Provider exceeded the sign-in response limit",
    )?;
    Ok(bytes)
}

async fn invoke(
    p: &Profile,
    op: AccountRequest,
    cancel: &AtomicBool,
) -> Result<Option<AccountStatus>> {
    let program = if p.web_chat() { WEB } else { &p.command };
    let args = arguments(program, op)?;
    let mut cmd = Command::new(program);
    configure_home(&mut cmd, p)?;
    cmd.args(args)
        .current_dir("/")
        .process_group(0)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if cancel.load(Ordering::Acquire) {
        return Err(Error::Stopped);
    }
    let mut child = cmd
        .spawn()
        .map_err(|_| invalid("Provider CLI unavailable. Check the installation and PATH."))?;
    let stdout = child.stdout.take().ok_or_else(missing)?;
    let stderr = child.stderr.take().ok_or_else(missing)?;
    let seconds = if op == AccountRequest::SignIn {
        300
    } else {
        15
    };
    let outcome = tokio::select! {
        result=async{
            let (out, _) = tokio::try_join!(account_stream(stdout), account_stream(stderr))?;
            let success=child.wait().await?.success();
            if op==AccountRequest::Status{
                return match program {
                    WEB => web_status(&out),
                    "opencode" => opencode_status(success, &out),
                    "agy" => Ok(agy_status(success, &out)),
                    "grok" => grok_status(success, &out),
                    _ => status(success, &out),
                }
                .map(Some)
            }
            check(success,"The provider did not finish. Check your account or retry.")?;
            Ok(None)
        }=>result,
        ()=cancelled(cancel,None)=>Err(Error::Stopped),
        ()=tokio::time::sleep(Duration::from_secs(seconds))=>Err(invalid("Account request timed out. Try again.")),
    };
    if outcome.is_err()
        && let Some(pid) = child.id()
    {
        let _signal = Command::new("/bin/kill")
            .args(["-KILL", "--", &format!("-{pid}")])
            .stderr(Stdio::null())
            .status()
            .await;
        let _reaped = child.kill().await;
    }
    outcome
}

impl Profile {
    /// Use only the native provider login, then independently check the current session.
    /// # Errors
    /// Rejects unrecognized commands, cancellation, timeouts and missing account state.
    pub fn account(
        &self,
        op: AccountRequest,
        cancel: &AtomicBool,
        notify: impl FnOnce(super::discovery::Challenge),
    ) -> Result<AccountStatus> {
        // Some sign-ins ask questions: those happen in a terminal of their own.
        let by_terminal = self.terminal_login().is_some();
        if by_terminal && op == AccountRequest::SignIn {
            self.sign_in_terminal()?;
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            if cancel.load(Ordering::Acquire) {
                return Err(Error::Stopped);
            }
            let session = if self.command == "codex" {
                super::discovery::account(self, op, cancel, notify).await?
            } else {
                let asked = by_terminal && op == AccountRequest::SignIn;
                if op != AccountRequest::Status && !asked {
                    invoke(self, op, cancel).await?;
                }
                invoke(self, AccountRequest::Status, cancel)
                    .await?
                    .ok_or_else(missing)?
            };
            check(
                !matches!(op, AccountRequest::SignIn | AccountRequest::Device)
                    || session != AccountStatus::SignedOut,
                "The provider still reports signed out",
            )?;
            check(
                op != AccountRequest::SignOut || session == AccountStatus::SignedOut,
                "The provider still reports a signed-in account",
            )?;
            Ok(session)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chatgpt_website_says_whether_someone_is_signed_in() -> Result<()> {
        assert_eq!(
            web_status(br#"{"state":"signed-out","known":true}"#)?,
            AccountStatus::SignedOut
        );
        let ready = web_status(br#"{"state":"ready"}"#)?;
        assert!(matches!(ready, AccountStatus::Connected(_)));
        assert!(web_status(br#"{"state":"no-window"}"#).is_err());
        Ok(())
    }

    #[test]
    fn opencode_counts_accounts_without_echoing_identity() -> Result<()> {
        let list = br#"[{"connections":[{"id":"private","label":"account"}]},{"connections":[]}]"#;
        assert_eq!(
            opencode_status(true, list)?,
            AccountStatus::Connected("1 saved connection".into())
        );
        assert_eq!(opencode_status(true, b"[]")?, AccountStatus::SignedOut);
        assert!(opencode_status(false, list).is_err());
        assert!(opencode_status(true, br#"[{"connections":[{}]}]"#).is_err());
        assert!(arguments("opencode", AccountRequest::SignOut).is_err());
        Ok(())
    }
    #[test]
    fn antigravity_and_grok_say_whether_someone_is_signed_in() -> Result<()> {
        assert_eq!(
            agy_status(true, b"Signed in as a@b.test (Google OAuth).\n"),
            AccountStatus::Connected("a@b.test".into())
        );
        assert_eq!(agy_status(false, b""), AccountStatus::SignedOut);
        assert_eq!(
            grok_status(true, b"You are not authenticated.\n")?,
            AccountStatus::SignedOut
        );
        assert!(grok_status(false, b"").is_err());
        Ok(())
    }
    #[test]
    fn provider_text_and_credentials_do_not_become_account_labels() -> Result<()> {
        assert_eq!(
            status(
                true,
                br#"{"loggedIn":true,"token":"secret","email":"a@b.test"}"#
            )?,
            AccountStatus::Connected("a@b.test".into())
        );
        assert!(status(false, b"{}").is_err());
        assert_eq!(
            status(false, br#"{"loggedIn":false}"#)?,
            AccountStatus::SignedOut
        );
        assert!(arguments("other", AccountRequest::SignIn).is_err());
        Ok(())
    }
}
