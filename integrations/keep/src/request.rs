//! Something an agent asked for, waiting on the person: a value to save, or
//! leave to use one.
//!
//! The tool writes a request file. The person answers it wherever they see
//! it first: on the notification, whose click opens `keep answer ID` in a
//! terminal, or in a desktop app through `keep app`. The tool waits on the
//! file, and only ever learns the request's state.

use crate::item::Item;
use crate::paths;
use crate::person::{Offer, Person};
use crate::store::{self, Keyring};
use boocode_sudo::secret::Secret;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Waiting,
    /// The person is typing the value somewhere: nothing else should ask.
    Entering,
    Saved,
    Cancelled,
    Allowed,
    Denied,
}

/// What is asked of the person.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Type a value in, to be saved.
    #[default]
    Value,
    /// Allow one use of a saved secret.
    Use,
}

/// How long an answered value is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Life {
    /// As the agent asked.
    AsAsked,
    /// Until this second, or for good.
    Until(Option<u64>),
}

/// What the person decided about a value they gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    /// Agents need not ask before each use.
    pub trusted: bool,
    pub life: Life,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub id: String,
    pub item: Item,
    pub reason: String,
    pub state: State,
    #[serde(default)]
    pub kind: Kind,
}

/// How an ask ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Saved,
    Declined,
    Cancelled,
    TimedOut,
}

impl Ended {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Saved => "saved",
            Self::Declined => "declined",
            Self::Cancelled => "cancelled",
            Self::TimedOut => "timed out",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0:?} is not a request keep is waiting on")]
    Unknown(String),
    #[error("request {0:?} has already been answered")]
    Answered(String),
    #[error("cannot read or write the request: {0}")]
    Io(#[from] std::io::Error),
    #[error("the request file is damaged: {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Store(#[from] store::Error),
    #[error("cannot open a window to type it in: {0}")]
    Window(std::io::Error),
}

fn dir() -> PathBuf {
    paths::runtime_dir().join("requests")
}

fn path_of(id: &str) -> Result<PathBuf, Error> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::Unknown(id.to_string()));
    }
    Ok(dir().join(format!("{id}.json")))
}

/// A fresh random id: 16 hex digits.
///
/// # Errors
///
/// When the system has no randomness to give.
pub fn new_id() -> Result<String, Error> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).map_err(|e| Error::Io(std::io::Error::other(e.to_string())))?;
    Ok(bytes.iter().fold(String::with_capacity(16), |mut hex, b| {
        use std::fmt::Write as _;
        let _ = write!(hex, "{b:02x}");
        hex
    }))
}

fn write(request: &Request) -> Result<(), Error> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    paths::private_dir(&dir())?;
    let path = path_of(&request.id)?;
    let tmp = path.with_extension("tmp");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    file.write_all(serde_json::to_string(request)?.as_bytes())?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

/// The request `id`, as it stands.
///
/// # Errors
///
/// When there is no such request, or it cannot be read.
pub fn read(id: &str) -> Result<Request, Error> {
    let path = path_of(id)?;
    let text = std::fs::read_to_string(&path).map_err(|_| Error::Unknown(id.to_string()))?;
    Ok(serde_json::from_str(&text)?)
}

/// Requests older than this were left by a tool that died: ten minutes, or
/// longer than any request may wait.
fn stale() -> Duration {
    let settings = crate::settings::current();
    let longest = settings
        .notice_wait()
        .saturating_add(settings.typing_wait());
    longest
        .saturating_add(Duration::from_secs(60))
        .max(Duration::from_secs(600))
}

/// Every request the person has not answered, oldest first.
#[must_use]
pub fn waiting() -> Vec<Request> {
    let Ok(entries) = std::fs::read_dir(dir()) else {
        return vec![];
    };
    let stale = stale();
    let mut found: Vec<(std::time::SystemTime, Request)> = entries
        .flatten()
        .take(256)
        .filter_map(|entry| {
            let path = entry.path();
            let id = path.file_stem()?.to_str()?;
            if path.extension()?.to_str()? != "json" {
                return None;
            }
            let written = entry.metadata().ok()?.modified().ok()?;
            let fresh = written.elapsed().map_or(true, |age| age < stale);
            let request = read(id).ok()?;
            let open = matches!(request.state, State::Waiting | State::Entering);
            (fresh && open).then_some((written, request))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
    found.into_iter().map(|(_, request)| request).collect()
}

/// Write a new request for the person to find.
///
/// # Errors
///
/// When it cannot be written.
pub fn open(item: &Item, reason: &str, kind: Kind) -> Result<Request, Error> {
    let request = Request {
        id: new_id()?,
        item: item.clone(),
        reason: reason.to_string(),
        state: State::Waiting,
        kind,
    };
    write(&request)?;
    Ok(request)
}

/// The request is over, however it ended.
pub fn close(id: &str) {
    if let Ok(path) = path_of(id) {
        let _ = std::fs::remove_file(path);
    }
}

/// Has the person begun or finished answering `id`?
#[must_use]
pub fn taken(id: &str) -> bool {
    read(id).map_or(true, |r| r.state != State::Waiting)
}

/// Record that the person began to type, allowed or denied.
///
/// # Errors
///
/// When there is no such request, it was answered already, or the answer is
/// not one for this kind of request.
pub fn mark(id: &str, state: State) -> Result<(), Error> {
    let mut request = read(id)?;
    let open = matches!(request.state, State::Waiting | State::Entering);
    let fits = match request.kind {
        Kind::Value => state == State::Entering,
        Kind::Use => matches!(state, State::Allowed | State::Denied),
    };
    if !open || !fits {
        return Err(Error::Answered(id.to_string()));
    }
    request.state = state;
    write(&request)
}

/// Ask the person for a value for `item`, and wait until they have saved it,
/// said no, or let it go.
///
/// # Errors
///
/// When the request cannot be written or no window can be opened.
pub fn ask(person: &dyn Person, item: &Item, reason: &str, wait: Duration) -> Result<Ended, Error> {
    let request = open(item, reason, Kind::Value)?;
    let ended = offer_and_wait(person, &request, wait);
    close(&request.id);
    ended
}

fn offer_and_wait(person: &dyn Person, request: &Request, wait: Duration) -> Result<Ended, Error> {
    let label = crate::person::shown(&request.item);
    let elsewhere = || taken(&request.id);
    match person.offer(&label, &request.reason, &elsewhere) {
        Offer::Declined if !elsewhere() => return Ok(Ended::Declined),
        Offer::Enter => person.open_prompt(&request.id).map_err(Error::Window)?,
        Offer::Declined | Offer::Elsewhere => {}
    }
    let started = Instant::now();
    // One check every quarter second, for at most `wait`.
    let passes = wait.as_millis().checked_div(250).unwrap_or(0);
    for _ in 0..passes {
        match read(&request.id).map(|r| r.state) {
            Ok(State::Saved) => return Ok(Ended::Saved),
            // A request that vanished was cleaned up by nobody keep knows:
            // treat it as cancelled.
            Ok(State::Cancelled | State::Denied) | Err(_) => return Ok(Ended::Cancelled),
            Ok(State::Waiting | State::Entering | State::Allowed) => {}
        }
        if started.elapsed() >= wait {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(Ended::TimedOut)
}

/// Save what the person typed for request `id`, as they chose.
///
/// # Errors
///
/// When there is no such request, it was answered already, or the keyring
/// refuses.
pub fn fulfil(
    keyring: &dyn Keyring,
    id: &str,
    secret: &Secret,
    choice: &Choice,
) -> Result<Request, Error> {
    let mut request = read(id)?;
    let open = matches!(request.state, State::Waiting | State::Entering);
    if !open || request.kind != Kind::Value {
        return Err(Error::Answered(id.to_string()));
    }
    let mut item = request.item.clone();
    item.created = crate::audit::now();
    // Only the person, here, can make a secret one that does not ask.
    item.confirm = !choice.trusted;
    if let Life::Until(end) = choice.life {
        item.expires = end;
    }
    keyring.save(&item, secret)?;
    request.state = State::Saved;
    write(&request)?;
    Ok(request)
}

/// The person closed the prompt without typing anything.
///
/// # Errors
///
/// When there is no such request or it cannot be written.
pub fn cancel(id: &str) -> Result<(), Error> {
    let mut request = read(id)?;
    if matches!(request.state, State::Waiting | State::Entering) {
        request.state = State::Cancelled;
        write(&request)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::fake::Fake as Ring;
    /// A person who clicks Enter, and whose window types `value` and says
    /// whether to trust it.
    struct Typist<'a> {
        ring: &'a Ring,
        value: &'a str,
        trusted: bool,
        how: Offer,
    }

    fn choice(trusted: bool) -> Choice {
        Choice {
            trusted,
            life: Life::AsAsked,
        }
    }

    impl Person for Typist<'_> {
        fn approve(&self, _item: &Item, _what: &str) -> bool {
            false
        }
        fn offer(&self, _label: &str, _reason: &str, _taken: &dyn Fn() -> bool) -> Offer {
            self.how
        }
        fn open_prompt(&self, id: &str) -> std::io::Result<()> {
            let secret = Secret::new(&mut self.value.as_bytes().to_vec()).unwrap();
            fulfil(self.ring, id, &secret, &choice(self.trusted)).unwrap();
            Ok(())
        }
        fn confirm_forget(&self, _item: &Item) -> bool {
            false
        }
    }

    #[test]
    fn an_answered_ask_saves_the_value_with_the_persons_choice() {
        let ring = Ring::default();
        let typist = Typist {
            ring: &ring,
            value: "typed-by-the-person-1",
            trusted: true,
            how: Offer::Enter,
        };
        let item = Item::new("db-prod", "Production database");
        let ended = ask(&typist, &item, "run the migration", Duration::from_secs(5)).unwrap();
        assert_eq!(ended, Ended::Saved);
        let (saved, secret) = ring.load("db-prod").unwrap().unwrap();
        assert_eq!(secret.expose(), b"typed-by-the-person-1");
        assert!(!saved.confirm, "the person chose trusted in the window");
        assert_ne!(saved.created, "");
    }

    #[test]
    fn a_request_is_answered_once() {
        let ring = Ring::default();
        let request = Request {
            id: new_id().unwrap(),
            item: Item::new("x", "x"),
            reason: "r".into(),
            state: State::Waiting,
            kind: Kind::Value,
        };
        write(&request).unwrap();
        let secret = Secret::new(&mut b"first-value".to_vec()).unwrap();
        fulfil(&ring, &request.id, &secret, &choice(false)).unwrap();
        assert!(matches!(
            fulfil(&ring, &request.id, &secret, &choice(false)),
            Err(Error::Answered(_))
        ));
        assert!(matches!(read("../etc"), Err(Error::Unknown(_))));
    }

    #[test]
    fn a_request_answered_in_the_app_needs_no_window() {
        let ring = Ring::default();
        let typist = Typist {
            ring: &ring,
            value: "never-typed-here",
            trusted: false,
            how: Offer::Elsewhere,
        };
        let item = Item::new("from-the-app", "From the app");
        std::thread::scope(|threads| {
            threads.spawn(|| {
                let ring = Ring::default();
                for _ in 0..200 {
                    std::thread::sleep(Duration::from_millis(10));
                    let mine = waiting()
                        .into_iter()
                        .find(|r| r.item.name == "from-the-app");
                    let Some(request) = mine else { continue };
                    mark(&request.id, State::Entering).unwrap();
                    assert!(taken(&request.id));
                    assert!(mark(&request.id, State::Allowed).is_err());
                    let secret = Secret::new(&mut b"typed-in-the-app".to_vec()).unwrap();
                    let kept = Choice {
                        trusted: false,
                        life: Life::Until(Some(9)),
                    };
                    let done = fulfil(&ring, &request.id, &secret, &kept).unwrap();
                    assert_eq!(done.state, State::Saved);
                    let (saved, _) = ring.load("from-the-app").unwrap().unwrap();
                    assert_eq!(saved.expires, Some(9));
                    return;
                }
            });
            let ended = ask(&typist, &item, "sign in", Duration::from_secs(5)).unwrap();
            assert_eq!(ended, Ended::Saved);
        });
        assert!(ring.load("from-the-app").unwrap().is_none(), "no window");
    }

    #[test]
    fn a_use_is_allowed_or_denied_once() {
        let request = open(&Item::new("use-me", "Use me"), "push", Kind::Use).unwrap();
        assert!(waiting().iter().any(|r| r.id == request.id));
        mark(&request.id, State::Allowed).unwrap();
        assert!(mark(&request.id, State::Denied).is_err());
        assert!(!waiting().iter().any(|r| r.id == request.id));
        close(&request.id);
        assert!(read(&request.id).is_err());
    }
}
