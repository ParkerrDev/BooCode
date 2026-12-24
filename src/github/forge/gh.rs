//! One bounded `gh` run, with its failures sorted into what a person can fix.
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
};

const HOST: &str = "github.com";
const OUTPUT: u64 = 12 * 1024 * 1024;
const ERRORS: u64 = 64 * 1024;
const READ: Duration = Duration::from_secs(40);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Trouble {
    #[error("GitHub CLI (gh) is not installed.")]
    Missing,
    #[error("Sign in to GitHub to continue.")]
    SignedOut,
    #[error("GitHub's request limit is used up. Try again later.")]
    Limited,
    #[error("GitHub cannot be reached. Check the connection.")]
    Offline,
    #[error("GitHub took too long to answer.")]
    Slow,
    #[error("{0}")]
    Other(String),
}

impl Trouble {
    /// Signing in, in Settings, is the way out.
    #[must_use]
    pub fn needs_sign_in(&self) -> bool {
        matches!(self, Self::Missing | Self::SignedOut)
    }
}

impl From<crate::Error> for Trouble {
    fn from(error: crate::Error) -> Self {
        Self::Other(error.to_string())
    }
}

impl From<serde_json::Error> for Trouble {
    fn from(_: serde_json::Error) -> Self {
        Self::Other("GitHub sent an answer BooCode cannot read.".into())
    }
}

pub(super) type Answer<T> = Result<T, Trouble>;

/// The first useful line of what `gh` said, without control characters.
fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("hint:"))
        .unwrap_or_default()
        .trim_start_matches("gh: ")
        .chars()
        .filter(|c| !c.is_control())
        .take(300)
        .collect()
}

pub(super) fn trouble(code: Option<i32>, errors: &str) -> Trouble {
    let text = errors.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| text.contains(word));
    if code == Some(4) || has(&["gh auth login", "http 401", "bad credentials"]) {
        Trouble::SignedOut
    } else if has(&["rate limit"]) {
        Trouble::Limited
    } else if has(&[
        "error connecting",
        "dial tcp",
        "no such host",
        "i/o timeout",
    ]) {
        Trouble::Offline
    } else {
        let line = first_line(errors);
        Trouble::Other(if line.is_empty() {
            "GitHub did not answer the request.".into()
        } else {
            line
        })
    }
}

pub(super) struct Reply {
    pub code: Option<i32>,
    pub out: String,
    pub errors: String,
}

/// The command every request starts from: no prompts, no update notice.
pub(super) fn command() -> Command {
    let mut cmd = Command::new("gh");
    cmd.env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("NO_COLOR", "1");
    cmd
}

pub(super) fn block<T>(work: impl Future<Output = Answer<T>>) -> Answer<T> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| Trouble::Other(e.to_string()))?
        .block_on(work)
}

pub(super) async fn exchange(
    mut cmd: Command,
    input: Option<String>,
    limit: Duration,
) -> Answer<Reply> {
    let broken = |e: std::io::Error| Trouble::Other(e.to_string());
    let mut child = cmd
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Trouble::Missing,
            _ => broken(e),
        })?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err(Trouble::Other("Could not talk to gh.".into()));
    };
    let mut out = Vec::new();
    let mut errors = Vec::new();
    let write = async {
        if let Some(body) = input {
            // A process that has already failed closes its input. Its status says why.
            let _sent = stdin.write_all(body.as_bytes()).await;
        }
        drop(stdin);
        Ok(())
    };
    let mut stdout = stdout.take(OUTPUT + 1);
    let mut stderr = stderr.take(ERRORS);
    let work = async {
        tokio::try_join!(
            write,
            stdout.read_to_end(&mut out),
            stderr.read_to_end(&mut errors)
        )?;
        child.wait().await
    };
    let status = tokio::time::timeout(limit, work)
        .await
        .map_err(|_| Trouble::Slow)?
        .map_err(broken)?;
    if u64::try_from(out.len()).unwrap_or(u64::MAX) > OUTPUT {
        return Err(Trouble::Other(
            "GitHub's answer is too large to show.".into(),
        ));
    }
    Ok(Reply {
        code: status.code(),
        out: String::from_utf8_lossy(&out).into_owned(),
        errors: String::from_utf8_lossy(&errors).into_owned(),
    })
}

/// Run one GraphQL document and return its `data`. A partial answer counts:
/// GitHub reports one unreadable repository beside the rows of the others.
pub(super) async fn graph(query: &str, variables: Value, path: &str) -> Answer<Value> {
    let mut cmd = command();
    cmd.args(["api", "graphql", "--hostname", HOST, "--input", "-"]);
    let body = json!({"query": query, "variables": variables}).to_string();
    let reply = exchange(cmd, Some(body), READ).await?;
    let parsed: Option<Value> = serde_json::from_str(&reply.out).ok();
    let data = parsed
        .as_ref()
        .and_then(|value| value.get("data"))
        .filter(|data| data.pointer(path).is_some_and(|found| !found.is_null()));
    if let Some(data) = data {
        return Ok(data.clone());
    }
    let said = parsed
        .as_ref()
        .and_then(|value| value.pointer("/errors/0/message"))
        .and_then(Value::as_str)
        .map_or(reply.errors, str::to_owned);
    Err(trouble(reply.code, &said))
}

/// A REST read of `path` on github.com.
pub(super) async fn rest(path: &str) -> Answer<Value> {
    let mut cmd = command();
    cmd.args(["api", "--hostname", HOST, "--method", "GET", path]);
    let reply = exchange(cmd, None, READ).await?;
    if reply.code != Some(0) {
        return Err(trouble(reply.code, &reply.errors));
    }
    Ok(serde_json::from_str(&reply.out)?)
}

#[cfg(test)]
mod tests {
    use super::{Trouble, trouble};

    #[test]
    fn failures_say_what_to_do_next() {
        assert_eq!(
            trouble(
                Some(4),
                "To get started with GitHub CLI, please run:  gh auth login"
            ),
            Trouble::SignedOut
        );
        assert!(trouble(Some(4), "").needs_sign_in());
        assert_eq!(
            trouble(Some(1), "gh: API rate limit exceeded for user"),
            Trouble::Limited
        );
        assert_eq!(
            trouble(Some(1), "error connecting to api.github.com"),
            Trouble::Offline
        );
        assert_eq!(
            trouble(
                Some(1),
                "\ngh: Could not resolve to a Repository\nhint: try"
            ),
            Trouble::Other("Could not resolve to a Repository".into())
        );
        assert_ne!(trouble(Some(1), "").to_string(), "");
    }
}
