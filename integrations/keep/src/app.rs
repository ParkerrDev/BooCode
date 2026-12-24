//! What a desktop app needs to be the person's window onto keep: one JSON
//! request in, one JSON answer out. No answer ever holds a value.
//!
//! Asking what a text holds is open to anyone. Everything else is the
//! person's to do, so main.rs only passes it on when the app itself is what
//! started keep, and a shell an agent opened is not.

use crate::item::{self, Item};
use crate::request::{self, Life, State};
use crate::scrub::Scrubbers;
use crate::settings::{self, LONGEST};
use crate::store::Keyring;
use crate::{audit, clip, exposure, files, make, tools};
use boocode_sudo::secret::Secret;
use serde_json::{json, Value};

/// The version of these requests.
pub const PROTOCOL: u32 = 1;

/// What an app can ask for beyond the first version of these requests.
const FEATURES: [&str; 3] = ["import", "export", "settings"];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a request keep understands: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0} is required")]
    Missing(&'static str),
    #[error("no operation {0:?}")]
    Unknown(String),
    #[error("nothing is saved as {0}")]
    NoItem(String),
    #[error("{0} is already saved")]
    Taken(String),
    #[error("only the app may do that")]
    NotTheApp,
    #[error(transparent)]
    Item(#[from] item::Error),
    #[error(transparent)]
    Store(#[from] crate::store::Error),
    #[error(transparent)]
    Request(#[from] request::Error),
    #[error(transparent)]
    Make(#[from] make::Error),
    #[error(transparent)]
    Secret(#[from] boocode_sudo::secret::Error),
    #[error(transparent)]
    Import(#[from] crate::import::Error),
    #[error(transparent)]
    Export(#[from] crate::export::Error),
    #[error(transparent)]
    Settings(#[from] settings::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

type Answer = Result<Value, Error>;

/// Do what one line of JSON asks. `person` says the app itself is asking.
///
/// # Errors
///
/// When the request is not one keep takes, or it cannot be done.
pub fn answer(keyring: &dyn Keyring, raw: &str, person: bool) -> Answer {
    let mut args: Value = serde_json::from_str(raw)?;
    let op = text(&args, "op").to_string();
    match op.as_str() {
        "hello" => return Ok(json!({ "protocol": PROTOCOL, "features": FEATURES })),
        "scrub" => return scrub(keyring, &args),
        _ if !person => return Err(Error::NotTheApp),
        _ => {}
    }
    match op.as_str() {
        "list" => Ok(json!({
            "items": keyring.list()?.iter().map(tools::public).collect::<Vec<_>>(),
            "exposures": exposure::list(),
        })),
        "requests" => Ok(json!({ "requests": request::waiting() })),
        "begin" => {
            request::mark(needed(&args, "id")?, State::Entering)?;
            Ok(json!({}))
        }
        "allow" | "deny" => {
            let state = if op == "allow" {
                State::Allowed
            } else {
                State::Denied
            };
            request::mark(needed(&args, "id")?, state)?;
            Ok(json!({}))
        }
        "cancel" => {
            request::cancel(needed(&args, "id")?)?;
            Ok(json!({}))
        }
        "answer" => fulfil(keyring, &mut args),
        "save" | "generate" => save(keyring, &mut args, op == "generate"),
        "change" => change(keyring, &args),
        "forget" => {
            let (item, _) = load(keyring, &args)?;
            keyring.forget(&item.name)?;
            exposure::settle(&item.name)?;
            log("forget", &item.name, "deleted");
            Ok(json!({}))
        }
        "copy" => {
            let (item, secret) = load(keyring, &args)?;
            let seconds = settings::current().clipboard_seconds;
            clip::copy(&secret, seconds)?;
            log("copy", &item.name, "copied");
            Ok(json!({ "seconds": seconds }))
        }
        "import" => files::import(keyring, &mut args),
        "export" => files::export(keyring, &mut args),
        "settings" => Ok(json!({ "settings": settings::current() })),
        "configure" => configure(&args),
        "settle" => {
            exposure::settle(needed(&args, "name")?)?;
            Ok(json!({}))
        }
        _ => Err(Error::Unknown(op)),
    }
}

fn configure(args: &Value) -> Answer {
    let partial = args.get("settings").ok_or(Error::Missing("settings"))?;
    let new = settings::change(partial)?;
    log("settings", "", "changed");
    Ok(json!({ "settings": new }))
}

fn log(action: &str, name: &str, outcome: &str) {
    // The person did this in the app. A log that cannot be written does not
    // stop them.
    let _ = audit::record(
        action,
        name,
        outcome,
        &json!({ "by": "the person" }),
        &Scrubbers::default(),
    );
}

fn text<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or("").trim()
}

pub(crate) fn needed<'a>(args: &'a Value, key: &'static str) -> Result<&'a str, Error> {
    let value = text(args, key);
    if value.is_empty() {
        return Err(Error::Missing(key));
    }
    Ok(value)
}

fn load(keyring: &dyn Keyring, args: &Value) -> Result<(Item, Secret), Error> {
    let name = needed(args, "name")?;
    let found = keyring.load(name)?;
    found.ok_or_else(|| Error::NoItem(name.to_string()))
}

/// Take the value out of a request, so no copy of it stays in the JSON.
fn value(args: &mut Value) -> Result<Secret, Error> {
    let taken = args.as_object_mut().and_then(|map| map.remove("value"));
    let Some(Value::String(typed)) = taken else {
        return Err(Error::Missing("value"));
    };
    let mut bytes = typed.into_bytes();
    crate::store::check_value(&bytes)?;
    Ok(Secret::new(&mut bytes)?)
}

/// When something kept for `hours` ends. `None` keeps it for good.
fn expiry(args: &Value) -> Option<u64> {
    let hours = args
        .get("hours")
        .and_then(Value::as_u64)
        .filter(|h| *h > 0)?;
    Some(item::expires_in(hours.min(LONGEST)))
}

/// What the person chose, or what they set for new secrets when they did not.
fn trusted(args: &Value) -> bool {
    args.get("trusted")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| !settings::current().ask_each_use)
}

fn fulfil(keyring: &dyn Keyring, args: &mut Value) -> Answer {
    let secret = value(args)?;
    let id = needed(args, "id")?;
    let done = request::Choice {
        trusted: trusted(args),
        life: Life::Until(expiry(args)),
    };
    let request = request::fulfil(keyring, id, &secret, &done)?;
    exposure::settle(&request.item.name)?;
    Ok(json!({ "name": request.item.name }))
}

/// Save something new, or a new value for something saved.
fn save(keyring: &dyn Keyring, args: &mut Value, random: bool) -> Answer {
    let secret = if random {
        make::password(24, true)?
    } else {
        value(args)?
    };
    let name = needed(args, "name")?;
    let old = keyring.load(name)?.map(|(item, _)| item);
    let replace = args.get("replace").and_then(Value::as_bool) == Some(true);
    if old.is_some() && !replace {
        return Err(Error::Taken(name.to_string()));
    }
    let mut item = old.unwrap_or_else(|| {
        let mut new = Item::new(name, name);
        new.confirm = settings::current().ask_each_use;
        new
    });
    describe(&mut item, args)?;
    item.created = audit::now();
    keyring.save(&item, &secret)?;
    exposure::settle(name)?;
    log(if random { "generate" } else { "save" }, name, "saved");
    Ok(json!({ "item": tools::public(&item) }))
}

/// Apply what the person changed about an item. Fields left out stay.
fn describe(item: &mut Item, args: &Value) -> Result<(), Error> {
    let field = |key: &str| args.get(key).and_then(Value::as_str).map(item::one_line);
    if let Some(label) = field("label") {
        item.label = label;
    }
    if let Some(note) = field("note") {
        item.note = note;
    }
    if let Some(username) = field("username") {
        item.username = username;
    }
    if let Some(domains) = field("domains") {
        item.domains = domains
            .split([',', ' '])
            .filter(|d| !d.is_empty())
            .map(str::to_ascii_lowercase)
            .collect();
    }
    if args.get("trusted").is_some() {
        item.confirm = !trusted(args);
    }
    if args.get("hours").is_some() {
        item.expires = expiry(args);
    }
    item.check()?;
    Ok(())
}

fn change(keyring: &dyn Keyring, args: &Value) -> Answer {
    let (mut item, secret) = load(keyring, args)?;
    describe(&mut item, args)?;
    keyring.save(&item, &secret)?;
    log("change", &item.name, "saved");
    Ok(json!({ "item": tools::public(&item) }))
}

/// Take every saved secret out of `texts`. `place` says where they were, for
/// the record, and `reached` that a model had them already.
fn scrub(keyring: &dyn Keyring, args: &Value) -> Answer {
    let texts: Vec<&str> = args
        .get("texts")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let all = keyring.all()?;
    let scrubbers = Scrubbers::of(&all);
    let found = scrubbers.holding(&texts);
    let clean: Vec<String> = if found.is_empty() {
        vec![]
    } else {
        texts.iter().map(|t| scrubbers.named(t, &all)).collect()
    };
    let items: Vec<&Item> = found
        .iter()
        .filter_map(|at| all.get(*at).map(|(item, _)| item))
        .collect();
    let place = text(args, "place");
    if !place.is_empty() {
        let reached = args.get("reached").and_then(Value::as_bool) == Some(true);
        exposure::record(&items, place, reached)?;
    }
    let names: Vec<Value> = items
        .iter()
        .map(|i| json!({ "name": i.name, "label": i.label }))
        .collect();
    Ok(json!({ "found": names, "texts": clean }))
}

/// Is the program at this path the app?
#[must_use]
pub fn is_app(program: &std::path::Path) -> bool {
    let name = program.file_name().and_then(|n| n.to_str()).unwrap_or("");
    // An update replaces the file under a running app.
    let name = name.trim_end_matches(" (deleted)");
    ["omarchycode", "omarchycode-desktop", "omarchycode-remote"].contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::fake::Fake;

    const VALUE: &str = "ghp_app_test_secret_0001";

    fn ring() -> Fake {
        Fake::with(&[(Item::new("app-token", "App token"), VALUE)])
    }

    fn ask(ring: &Fake, request: &Value) -> Answer {
        answer(ring, &request.to_string(), true)
    }

    #[test]
    fn a_secret_leaves_a_text_by_name_and_is_noted() {
        let ring = ring();
        let base64 = "Z2hwX2FwcF90ZXN0X3NlY3JldF8wMDAx";
        let done = answer(
            &ring,
            &json!({ "op": "scrub", "place": "a message",
                "texts": [format!("push with {VALUE} now"), format!("x {base64}"), "nothing"] })
            .to_string(),
            false,
        )
        .unwrap();
        assert_eq!(done["found"][0]["name"], "app-token");
        assert_eq!(done["texts"][0], "push with [saved secret: app-token] now");
        assert!(!done.to_string().contains(base64), "{done}");
        assert_eq!(done["texts"][2], "nothing");
        assert!(exposure::list().iter().any(|e| e.name == "app-token"));
        ask(&ring, &json!({ "op": "settle", "name": "app-token" })).unwrap();
        assert!(!exposure::list().iter().any(|e| e.name == "app-token"));
    }

    #[test]
    fn only_the_app_may_do_more_than_ask() {
        let ring = ring();
        for op in [
            "list",
            "answer",
            "forget",
            "copy",
            "change",
            "save",
            "import",
            "export",
            "settings",
            "configure",
        ] {
            let raw = json!({ "op": op, "name": "app-token" }).to_string();
            assert!(matches!(answer(&ring, &raw, false), Err(Error::NotTheApp)));
        }
        assert!(is_app(std::path::Path::new("/x/omarchycode-desktop")));
        assert!(is_app(std::path::Path::new("/x/omarchycode (deleted)")));
        assert!(!is_app(std::path::Path::new("/usr/bin/bash")));
    }

    #[test]
    fn the_person_saves_changes_and_forgets() {
        let ring = Fake::default();
        let new = json!({ "op": "save", "name": "wifi", "label": "Wi-Fi", "value": "correct-horse-1",
            "hours": 2, "trusted": true });
        let done = ask(&ring, &new).unwrap();
        assert!(!done.to_string().contains("correct-horse"));
        let (item, secret) = ring.load("wifi").unwrap().unwrap();
        assert_eq!(secret.expose(), b"correct-horse-1");
        assert!(!item.confirm && item.expires.is_some());
        assert!(matches!(ask(&ring, &new), Err(Error::Taken(_))));
        ask(
            &ring,
            &json!({ "op": "change", "name": "wifi", "hours": 0, "trusted": false }),
        )
        .unwrap();
        let (item, secret) = ring.load("wifi").unwrap().unwrap();
        assert!(item.confirm && item.expires.is_none());
        assert_eq!(secret.expose(), b"correct-horse-1");
        ask(&ring, &json!({ "op": "forget", "name": "wifi" })).unwrap();
        assert!(ring.load("wifi").unwrap().is_none());
    }

    #[test]
    fn an_app_is_told_what_it_can_ask_for() {
        let said = answer(&ring(), r#"{"op":"hello"}"#, false).unwrap();
        assert_eq!(said["protocol"], 1);
        assert_eq!(said["features"], json!(["import", "export", "settings"]));
    }

    #[test]
    fn settings_are_read_changed_and_obeyed() {
        let ring = Fake::default();
        let get = json!({ "op": "settings" });
        let first = ask(&ring, &get).unwrap();
        assert_eq!(
            first["settings"],
            json!({ "ask_each_use": true, "agent_hours": 0, "clipboard_seconds": 45,
                "request_minutes": 5, "agents_generate": true, "agents_forget": true,
                "agents_list_usernames": true })
        );
        let change = json!({ "op": "configure", "settings": { "ask_each_use": false } });
        let changed = ask(&ring, &change).unwrap();
        assert_eq!(changed["settings"]["ask_each_use"], false);
        assert_eq!(ask(&ring, &get).unwrap(), changed);
        let bad = json!({ "op": "configure", "settings": { "clipboard_seconds": 5 } });
        assert!(ask(&ring, &bad)
            .unwrap_err()
            .to_string()
            .contains("10 to 300"));
        ask(&ring, &json!({ "op": "generate", "name": "free" })).unwrap();
        assert!(!ring.load("free").unwrap().unwrap().0.confirm);
        let asks = json!({ "op": "generate", "name": "asks", "trusted": false });
        ask(&ring, &asks).unwrap();
        assert!(ring.load("asks").unwrap().unwrap().0.confirm);
    }

    #[test]
    fn a_generated_password_is_saved_and_never_answered() {
        let ring = Fake::default();
        let done = ask(&ring, &json!({ "op": "generate", "name": "site" })).unwrap();
        let (_, secret) = ring.load("site").unwrap().unwrap();
        let value = String::from_utf8_lossy(secret.expose()).into_owned();
        assert_eq!(value.len(), 24);
        assert!(!done.to_string().contains(&value));
    }
}
