//! The GitHub accounts `gh` is signed in to. The app asks `gh` to sign in,
//! switch and sign out, and never sees a token: the status it reads leaves
//! tokens out, and sign-in only shows a one-time code.
use super::{
    gh::{Answer, Trouble, block, command, exchange, rest, trouble},
    item::{nodes, one_line, text},
};
use serde_json::Value;
use std::{
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

const HOST: &str = "github.com";
/// GitHub drops an unused code after 15 minutes.
pub const CODE_LIFE: Duration = Duration::from_mins(15);
const DEVICE: &str = "https://github.com/login/device";
const QUICK: Duration = Duration::from_secs(45);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub login: String,
    pub active: bool,
    /// The credential still works.
    pub valid: bool,
    /// The variable the token comes from, when `gh` does not hold it itself.
    pub variable: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// The `gh` version, when it is installed.
    pub version: Option<String>,
    pub accounts: Vec<Account>,
    pub name: Option<String>,
    pub avatar: Option<String>,
}

impl Profile {
    #[must_use]
    pub fn active(&self) -> Option<&Account> {
        self.accounts.iter().find(|a| a.active && a.valid)
    }
}

/// The one-time code to enter on GitHub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    pub code: String,
    pub url: &'static str,
}

fn accounts(status: &Value) -> Vec<Account> {
    nodes(status, "/hosts/github.com")
        .map(|entry| {
            let source = text(entry, "/tokenSource");
            Account {
                login: one_line(&text(entry, "/login")),
                active: entry.get("active").and_then(Value::as_bool) == Some(true),
                valid: text(entry, "/state") == "success",
                variable: source.ends_with("_TOKEN").then_some(source),
            }
        })
        .take(32)
        .collect()
}

async fn version() -> Answer<Option<String>> {
    let mut cmd = command();
    cmd.arg("--version");
    let reply = exchange(cmd, None, QUICK).await?;
    Ok(reply
        .out
        .split_whitespace()
        .nth(2)
        .map(|word| word.chars().take(24).collect()))
}

/// Who `gh` is signed in as on github.com, with the profile GitHub shows.
/// # Errors
/// Says when `gh` is missing or its answer cannot be read.
pub fn read() -> Answer<Profile> {
    block(async {
        let version = version().await?;
        let mut cmd = command();
        cmd.args(["auth", "status", "--hostname", HOST, "--json", "hosts"]);
        let reply = exchange(cmd, None, QUICK).await?;
        let mut profile = Profile {
            version,
            accounts: serde_json::from_str(&reply.out)
                .map_or_else(|_| Vec::new(), |status| accounts(&status)),
            ..Profile::default()
        };
        if profile.active().is_some()
            && let Ok(user) = rest("user").await
        {
            let name = one_line(&text(&user, "/name"));
            profile.name = (!name.is_empty()).then_some(name);
            let avatar = text(&user, "/avatar_url");
            profile.avatar = avatar.starts_with("https://").then_some(avatar);
        }
        Ok(profile)
    })
}

/// A device code looks like `ABCD-1234`, alone or in parentheses.
fn device_code(line: &str) -> Option<String> {
    line.split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .find(|word| {
            let half = |part: &str| {
                part.len() == 4
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            };
            word.split_once('-')
                .is_some_and(|(a, b)| half(a) && half(b))
        })
        .map(str::to_owned)
}

/// Read what `gh auth login` says until it ends, reporting the code once.
async fn listen(stream: impl AsyncRead + Unpin, show: &impl Fn(Code)) -> String {
    let mut lines = BufReader::new(stream).lines();
    let mut said = String::new();
    let mut shown = false;
    for _ in 0..1_000 {
        let Ok(Some(line)) = lines.next_line().await else {
            break;
        };
        if let Some(code) = (!shown).then(|| device_code(&line)).flatten() {
            shown = true;
            show(Code { code, url: DEVICE });
        } else if !line.trim().is_empty() && said.len() < 4_096 {
            // The last words explain a failure. Earlier ones are instructions.
            said = line;
        }
    }
    said
}

/// Sign in with GitHub's device flow. `show` gets the code to enter; the call
/// returns when GitHub approved it, it expired or `stop` was set.
/// # Errors
/// Reports a refusal, an expired code or a missing `gh`.
pub fn sign_in(show: &impl Fn(Code), stop: &AtomicBool) -> Answer<()> {
    block(async {
        let mut cmd = command();
        cmd.args([
            "auth",
            "login",
            "--hostname",
            HOST,
            "--web",
            "--skip-ssh-key",
        ]);
        let mut child = cmd
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Trouble::Missing,
                _ => Trouble::Other(e.to_string()),
            })?;
        let Some(stream) = child.stderr.take() else {
            return Err(Trouble::Other("Could not talk to gh.".into()));
        };
        let work = async {
            let said = listen(stream, show).await;
            (child.wait().await, said)
        };
        let stopped = async {
            for _ in 0..u32::MAX {
                if stop.load(Ordering::Acquire) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        };
        tokio::select! {
            () = stopped => Err(Trouble::Other("Sign in cancelled.".into())),
            () = tokio::time::sleep(CODE_LIFE) => {
                Err(Trouble::Other("The code expired. Start again for a new one.".into()))
            }
            (status, said) = work => match status {
                Ok(status) if status.success() => Ok(()),
                Ok(status) => Err(trouble(status.code(), &said)),
                Err(e) => Err(Trouble::Other(e.to_string())),
            },
        }
    })
}

fn known(login: &str) -> Answer<()> {
    let plain = !login.is_empty()
        && login.len() <= 80
        && !login.starts_with('-')
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b));
    if plain {
        Ok(())
    } else {
        Err(Trouble::Other("Choose a signed-in account.".into()))
    }
}

fn account(verb: &str, login: &str) -> Answer<()> {
    known(login)?;
    block(async {
        let mut cmd = command();
        cmd.args(["auth", verb, "--hostname", HOST, "--user", login]);
        let reply = exchange(cmd, None, QUICK).await?;
        if reply.code == Some(0) {
            Ok(())
        } else {
            Err(match trouble(reply.code, &reply.errors) {
                Trouble::SignedOut => Trouble::Other(format!("{login} is no longer signed in.")),
                other => other,
            })
        }
    })
}

/// Make a signed-in account the one `gh` uses on github.com.
/// # Errors
/// Reports why `gh` refused.
pub fn switch(login: &str) -> Answer<()> {
    account("switch", login)
}

/// Remove an account from `gh` on this computer.
/// # Errors
/// Reports why `gh` refused.
pub fn sign_out(login: &str) -> Answer<()> {
    account("logout", login)
}

const PICTURES: usize = 24;
const PICTURE: usize = 512 * 1024;

fn picture_host(url: &str) -> bool {
    url.strip_prefix("https://avatars.githubusercontent.com/")
        .is_some_and(|rest| {
            rest.len() < 300
                && !rest
                    .bytes()
                    .any(|b| b.is_ascii_control() || b"\"\\ {}[]".contains(&b))
        })
}

/// Download profile pictures, the only thing fetched without `gh`. No account
/// or token goes with the request.
#[must_use]
pub fn pictures(urls: &[String]) -> Vec<(String, Vec<u8>)> {
    let wanted: Vec<_> = urls
        .iter()
        .filter(|u| picture_host(u))
        .take(PICTURES)
        .collect();
    let Ok(dir) = tempfile::tempdir() else {
        return Vec::new();
    };
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut cmd = std::process::Command::new("curl");
    cmd.args([
        "--silent",
        "--fail",
        "--parallel",
        "--proto",
        "=https",
        "--max-time",
        "15",
    ])
    .args(["--max-filesize", &PICTURE.to_string()]);
    for (at, url) in wanted.iter().enumerate() {
        cmd.arg("--output")
            .arg(dir.path().join(at.to_string()))
            .arg(url);
    }
    // One missing picture fails the whole status. Take what arrived.
    let _status = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    wanted
        .into_iter()
        .enumerate()
        .filter_map(|(at, url)| {
            let bytes = std::fs::read(dir.path().join(at.to_string())).ok()?;
            (!bytes.is_empty() && bytes.len() <= PICTURE).then(|| (url.clone(), bytes))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Account, accounts, device_code, known, picture_host};
    use serde_json::json;

    #[test]
    fn status_names_accounts_without_their_tokens() {
        let status = json!({"hosts":{"github.com":[
            {"state":"success","active":true,"host":"github.com","login":"ana","tokenSource":"keyring"},
            {"state":"error","active":false,"host":"github.com","login":"bo","tokenSource":"GH_TOKEN"}]}});
        let account = |login: &str, held, variable: Option<&str>| Account {
            login: login.into(),
            active: held,
            valid: held,
            variable: variable.map(str::to_owned),
        };
        assert_eq!(
            accounts(&status),
            [
                account("ana", true, None),
                account("bo", false, Some("GH_TOKEN"))
            ]
        );
        assert_eq!(accounts(&json!({"hosts":{}})), []);
    }

    #[test]
    fn the_code_is_found_in_either_message() {
        assert_eq!(
            device_code("! First copy your one-time code: AB12-CD34").as_deref(),
            Some("AB12-CD34")
        );
        assert_eq!(
            device_code("! One-time code (WXYZ-0000) copied to clipboard").as_deref(),
            Some("WXYZ-0000")
        );
        assert_eq!(
            device_code("Open this URL to continue in your web browser"),
            None
        );
    }

    #[test]
    fn arguments_and_picture_addresses_are_checked() {
        assert!(known("ana-b_corp").is_ok());
        for bad in ["", "--all", "a b", "a;b"] {
            assert!(known(bad).is_err(), "{bad}");
        }
        assert!(picture_host(
            "https://avatars.githubusercontent.com/u/1?s=64&v=4"
        ));
        assert!(!picture_host(
            "https://avatars.githubusercontent.com.evil.com/u/1"
        ));
        assert!(!picture_host("file:///etc/passwd"));
    }
}
