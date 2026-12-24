//! Typing a secret into a web page, through agent-browser's host socket.
//!
//! This speaks agent-browser's one-line protocol (`{"id","cmd","params"}`
//! out, `{"ok","result"|"error"}` back) on
//! `$XDG_RUNTIME_DIR/agent-browser/<browser>.sock`, the way the accounts
//! server does, rather than running `agent-browser call`, whose JSON goes on
//! its command line where a value would show in the process list.
//!
//! Before anything is typed the tab's own address is read back from the
//! browser, and the secret goes in only when that host is one of the item's
//! domains. The agent says which tab; the page says where it really is.

use crate::item::Item;
use boocode_sudo::secret::Secret;
use serde_json::{json, Value};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;
use zeroize::Zeroize as _;

const MAX_REPLY: u64 = 32 << 20;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Browser(String),
    #[error(
        "{name} may be filled only on {allowed}, and tab {tab} is on {host}. \
         Only the person can add a domain, with `keep edit {name} --domains ...`."
    )]
    Domain {
        name: String,
        allowed: String,
        tab: u64,
        host: String,
    },
    #[error("{0} lists no domains, so it is never filled into a page")]
    NoDomains(String),
    #[error("field must be password or username, not {0:?}")]
    Field(String),
}

/// Something that runs agent-browser commands. The tests use a fake.
pub trait Browser {
    /// # Errors
    ///
    /// When the browser cannot be reached or says no.
    fn call(&self, cmd: &str, params: &Value) -> Result<Value, Error>;
}

/// agent-browser's shared agents profile, or a named one.
pub struct AgentBrowser {
    pub name: String,
}

impl Default for AgentBrowser {
    fn default() -> Self {
        Self {
            name: std::env::var("KEEP_BROWSER").unwrap_or_else(|_| "shared".into()),
        }
    }
}

fn socket() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map_or_else(
            || PathBuf::from(format!("/run/user/{}", nix::unistd::getuid())),
            PathBuf::from,
        )
        .join("agent-browser")
}

impl Browser for AgentBrowser {
    fn call(&self, cmd: &str, params: &Value) -> Result<Value, Error> {
        let path = socket().join(format!("{}.sock", self.name));
        let mut stream = UnixStream::connect(&path).map_err(|_| {
            Error::Browser(format!(
                "agent-browser's {} socket is not there (is Brave running with its extension? `agent-browser status`)",
                self.name
            ))
        })?;
        let fail = |e: std::io::Error| Error::Browser(e.to_string());
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .map_err(fail)?;
        stream
            .set_write_timeout(Some(Duration::from_secs(10)))
            .map_err(fail)?;
        let mut line = json!({ "id": 1, "cmd": cmd, "params": params }).to_string();
        line.push('\n');
        let sent = stream.write_all(line.as_bytes());
        line.zeroize();
        sent.map_err(fail)?;
        let mut reply = Vec::new();
        BufReader::new(stream.take(MAX_REPLY))
            .read_until(b'\n', &mut reply)
            .map_err(fail)?;
        let reply: Value = serde_json::from_slice(&reply)
            .map_err(|_| Error::Browser("the browser's answer is not JSON".into()))?;
        if reply.get("ok") == Some(&Value::Bool(true)) {
            return Ok(reply.get("result").cloned().unwrap_or(Value::Null));
        }
        let why = reply
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("no reason given");
        Err(Error::Browser(format!("{cmd}: {why}")))
    }
}

/// The host part of a URL, lowercased: `https://a.b.com:8/x` gives `a.b.com`.
#[must_use]
pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = host.split(':').next().unwrap_or("");
    host.to_ascii_lowercase()
}

/// Where tab `tab` really is, asked of the page itself.
fn location(browser: &dyn Browser, tab: u64) -> Result<String, Error> {
    let answer = browser.call(
        "evaluate",
        &json!({ "tab": tab, "expression": "location.href" }),
    )?;
    answer
        .get("value")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| Error::Browser(format!("tab {tab} did not say where it is")))
}

/// Where a value goes: a tab, a field in it (`{"ref"}` or `{"selector"}`),
/// and which value, `password` or `username`.
pub struct Place<'a> {
    pub tab: u64,
    pub target: &'a Value,
    pub field: &'a str,
}

/// Type the item's password or username into the place, when its tab is on
/// one of the item's domains. The host it went to.
///
/// # Errors
///
/// When the tab is elsewhere, the item has no domains, or the browser fails.
pub fn fill(
    browser: &dyn Browser,
    item: &Item,
    secret: &Secret,
    place: &Place,
) -> Result<String, Error> {
    let Place { tab, target, field } = *place;
    if item.domains.is_empty() {
        return Err(Error::NoDomains(item.name.clone()));
    }
    let host = host_of(&location(browser, tab)?);
    if !item.covers_host(&host) {
        return Err(Error::Domain {
            name: item.name.clone(),
            allowed: item.domains.join(", "),
            tab,
            host,
        });
    }
    let mut value = match field {
        "password" => String::from_utf8_lossy(secret.expose()).into_owned(),
        "username" => item.username.clone(),
        other => return Err(Error::Field(other.to_string())),
    };
    let mut params = target.as_object().cloned().unwrap_or_default();
    params.insert("tab".into(), json!(tab));
    params.insert("value".into(), json!(value));
    value.zeroize();
    let mut params = Value::Object(params);
    let done = browser.call("fill", &params);
    if let Some(Value::String(v)) = params.get_mut("value") {
        v.zeroize();
    }
    // The browser's own words may quote what it was given.
    done.map(|_| host)
        .map_err(|_| Error::Browser(format!("could not fill that field in tab {tab}")))
}

#[cfg(test)]
pub mod fake {
    use super::{Browser, Error, Value};
    use std::cell::RefCell;

    pub struct Fake {
        pub at: String,
        pub calls: RefCell<Vec<(String, Value)>>,
    }

    impl Browser for Fake {
        fn call(&self, cmd: &str, params: &Value) -> Result<Value, Error> {
            self.calls.borrow_mut().push((cmd.into(), params.clone()));
            Ok(match cmd {
                "evaluate" => serde_json::json!({ "value": self.at }),
                _ => serde_json::json!({}),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret(s: &str) -> Secret {
        Secret::new(&mut s.as_bytes().to_vec()).unwrap()
    }

    #[test]
    fn hosts_are_read_from_urls() {
        assert_eq!(
            host_of("https://Login.GitHub.com:443/session?x=1"),
            "login.github.com"
        );
        assert_eq!(
            host_of("https://user@github.com.evil.io/"),
            "github.com.evil.io"
        );
        assert_eq!(host_of("http://localhost"), "localhost");
    }

    #[test]
    fn a_password_goes_only_to_its_own_domains() {
        let mut item = Item::new("gh", "GitHub");
        item.domains = vec!["github.com".into()];
        let value = secret("pw-1234567");
        let target = json!({ "selector": "#password" });
        let good = fake::Fake {
            at: "https://github.com/login".into(),
            calls: RefCell::default(),
        };
        let place = Place {
            tab: 3,
            target: &target,
            field: "password",
        };
        assert_eq!(fill(&good, &item, &value, &place).unwrap(), "github.com");
        let filled = &good.calls.borrow()[1].1;
        assert_eq!(filled["value"], "pw-1234567");
        assert_eq!(filled["selector"], "#password");
        let bad = fake::Fake {
            at: "https://github.com.evil.io/login".into(),
            calls: RefCell::default(),
        };
        assert!(matches!(
            fill(&bad, &item, &value, &place),
            Err(Error::Domain { .. })
        ));
        assert_eq!(
            bad.calls.borrow().len(),
            1,
            "nothing is typed on the wrong site"
        );
    }

    use std::cell::RefCell;
}
