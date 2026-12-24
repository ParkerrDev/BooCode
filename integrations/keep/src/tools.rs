//! The MCP tools, as plain functions over a keyring, a person and a browser.
//! None of them ever returns a value: only names, descriptions and what a
//! command printed, scrubbed.

use crate::fill::Browser;
use crate::item::{self, Item, Use};
use crate::person::Person;
use crate::request::{self, Ended};
use crate::scrub::Scrubbers;
use crate::settings::{self, Settings};
use crate::store::Keyring;
use crate::{audit, fill, make, run, typing};
use boocode_sudo::secret::Secret;
use serde_json::{json, Value};
use std::time::Duration;

/// What the tools work with.
pub struct Deps<'a> {
    pub keyring: &'a dyn Keyring,
    pub person: &'a dyn Person,
    pub browser: &'a dyn Browser,
}

/// A tool's failure, in words for the agent.
#[derive(Debug, PartialEq, Eq)]
pub struct Refusal(pub String);

impl<E: std::fmt::Display> From<E> for Refusal {
    fn from(e: E) -> Self {
        Self(e.to_string())
    }
}

type Answer = Result<Value, Refusal>;

fn text<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or("")
}

fn needed<'a>(args: &'a Value, key: &str) -> Result<&'a str, Refusal> {
    let value = text(args, key).trim();
    if value.is_empty() {
        return Err(Refusal(format!("{key} is required")));
    }
    Ok(value)
}

fn words(args: &Value, key: &str) -> Vec<String> {
    args.get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default()
}

fn seconds(args: &Value, key: &str, default: u64, most: u64) -> Duration {
    Duration::from_secs(
        args.get(key)
            .and_then(Value::as_u64)
            .unwrap_or(default)
            .clamp(1, most),
    )
}

/// An item described by the agent's arguments. Whether it asks before each
/// use is the person's setting, never the agent's to say.
fn described(args: &Value) -> Result<Item, Refusal> {
    let name = needed(args, "name")?;
    let mut new = Item::new(name, &item::one_line(text(args, "label")));
    if new.label.is_empty() {
        new.label = name.to_string();
    }
    new.confirm = settings::current().ask_each_use;
    new.username = text(args, "username").trim().to_string();
    new.note = item::one_line(text(args, "note"));
    new.domains = words(args, "domains");
    new.programs = words(args, "programs");
    let env = text(args, "env").trim();
    if !env.is_empty() {
        new.env = env.to_string();
    }
    let hours = args.get("hours").and_then(Value::as_u64);
    new.expires = hours
        .filter(|h| *h > 0)
        .map(|h| item::expires_in(h.min(settings::LONGEST)));
    let uses = words(args, "uses");
    if !uses.is_empty() {
        new.uses = item::parse_uses(&uses)?;
    }
    new.check()?;
    Ok(new)
}

fn scrubbers(deps: &Deps) -> Result<(Vec<(Item, Secret)>, Scrubbers), Refusal> {
    let all = deps.keyring.all()?;
    let scrub = Scrubbers::new(all.iter().map(|(_, s)| s));
    Ok((all, scrub))
}

fn log(action: &str, name: &str, outcome: &str, detail: &Value, scrub: &Scrubbers) {
    // A log that cannot be written does not stop the work.
    let _ = audit::record(action, name, outcome, detail, scrub);
}

fn find(all: &[(Item, Secret)], name: &str) -> Result<usize, Refusal> {
    all.iter().position(|(i, _)| i.name == name).ok_or_else(|| {
        Refusal(format!(
            "nothing is saved as {name:?}. keep_list shows what is; keep_ask asks the person for it."
        ))
    })
}

/// The person's say before a use, for an item that asks.
fn gate(deps: &Deps, item: &Item, wanted: Use, what: &str) -> Result<(), Refusal> {
    if !item.allows(wanted) {
        return Err(Refusal(format!(
            "{} may not be used to {}. Only the person can change that, with `keep edit {}`.",
            item.name,
            wanted.word(),
            item.name
        )));
    }
    if item.confirm && !deps.person.approve(item, what) {
        return Err(Refusal(format!(
            "the person did not allow this use of {} (they said no, or did not answer in time)",
            item.name
        )));
    }
    Ok(())
}

pub(crate) fn public(item: &Item) -> Value {
    json!({
        "name": item.name,
        "label": item.label,
        "username": item.username,
        "note": item.note,
        "domains": item.domains,
        "env": item.env,
        "uses": item.uses,
        "programs": item.programs,
        "asks_each_use": item.confirm,
        "created": item.created,
        "expires": item.expires,
    })
}

/// An item as an agent sees it.
fn for_agent(item: &Item, settings: &Settings) -> Value {
    let mut shown = public(item);
    if !settings.agents_list_usernames {
        if let Some(fields) = shown.as_object_mut() {
            fields.remove("username");
        }
    }
    shown
}

/// `keep_list`: what is saved, never the values.
///
/// # Errors
///
/// When the keyring cannot be read.
pub fn list(deps: &Deps, args: &Value) -> Answer {
    let query = text(args, "query").to_ascii_lowercase();
    let settings = settings::current();
    // A search that found one by its username would give it away.
    let named = settings.agents_list_usernames;
    let items: Vec<Value> = deps
        .keyring
        .list()?
        .iter()
        .filter(|i| {
            query.is_empty()
                || [&i.name, &i.label, &i.note]
                    .into_iter()
                    .chain(named.then_some(&i.username))
                    .any(|t| t.to_ascii_lowercase().contains(&query))
                || i.domains.iter().any(|d| d.contains(&query))
        })
        .map(|item| for_agent(item, &settings))
        .collect();
    if named {
        Ok(json!({ "items": items }))
    } else {
        Ok(json!({ "items": items, "usernames": "the person keeps these to themselves" }))
    }
}

/// `keep_ask`: have the person type a value in, and save it.
///
/// # Errors
///
/// When the arguments are not an item, it exists already, or the ask fails.
pub fn ask(deps: &Deps, args: &Value) -> Answer {
    let mut wanted = described(args)?;
    let reason = needed(args, "reason")?;
    let settings = settings::current();
    if args.get("hours").is_none() && settings.agent_hours > 0 {
        wanted.expires = Some(item::expires_in(settings.agent_hours));
    }
    let replace = args
        .get("replace")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !replace && deps.keyring.load(&wanted.name)?.is_some() {
        return Err(Refusal(format!(
            "{} is already saved: use it. To have the person replace it, ask again with replace: true.",
            wanted.name
        )));
    }
    let ended = request::ask(deps.person, &wanted, reason, settings.typing_wait())?;
    if ended == Ended::Saved {
        // A new value is not the one that got out.
        let _ = crate::exposure::settle(&wanted.name);
    }
    let (_, scrub) = scrubbers(deps)?;
    log(
        "ask",
        &wanted.name,
        ended.word(),
        &json!({ "reason": reason }),
        &scrub,
    );
    let saved = deps
        .keyring
        .list()?
        .into_iter()
        .find(|i| i.name == wanted.name);
    Ok(json!({
        "name": wanted.name,
        "outcome": ended.word(),
        "saved": ended == Ended::Saved,
        "item": saved.as_ref().map(|item| for_agent(item, &settings)),
    }))
}

/// Save a new value under a fresh item, refusing to replace one.
fn save_new(deps: &Deps, mut new: Item, secret: &Secret, action: &str) -> Answer {
    if deps.keyring.load(&new.name)?.is_some() {
        return Err(Refusal(format!(
            "{} is already saved; pick another name, or keep_describe to rename the old one",
            new.name
        )));
    }
    new.created = audit::now();
    deps.keyring.save(&new, secret)?;
    let (_, scrub) = scrubbers(deps)?;
    log(action, &new.name, "saved", &Value::Null, &scrub);
    let item = for_agent(&new, &settings::current());
    Ok(json!({ "saved": true, "item": item }))
}

/// `keep_import`: take over a value T3 Code's `request_secret` wrote to a file.
///
/// # Errors
///
/// When the file is not a hand-off file, or the item cannot be saved.
pub fn import(deps: &Deps, args: &Value) -> Answer {
    let new = described(args)?;
    let path = std::path::PathBuf::from(needed(args, "file")?);
    if deps.keyring.load(&new.name)?.is_some() {
        return Err(Refusal(format!(
            "{} is already saved; pick another name",
            new.name
        )));
    }
    let secret = make::take_file(&path)?;
    crate::store::check_value(secret.expose())?;
    save_new(deps, new, &secret, "import")
}

/// `keep_generate`: a new random password, saved, never shown.
///
/// # Errors
///
/// When the arguments are not an item, it exists, or the person has agents ask
/// first and says no.
pub fn generate(deps: &Deps, args: &Value) -> Answer {
    let new = described(args)?;
    let length =
        usize::try_from(args.get("length").and_then(Value::as_u64).unwrap_or(24)).unwrap_or(24);
    let symbols = args.get("symbols").and_then(Value::as_bool).unwrap_or(true);
    let free = settings::current().agents_generate;
    if !free && deps.keyring.load(&new.name)?.is_none() {
        let what = format!("Make a new password and save it as {}", new.name);
        if !deps.person.approve(&new, &what) {
            return Err(Refusal(format!(
                "the person did not allow a new password for {} (they said no, or did not answer in time)",
                new.name
            )));
        }
    }
    let secret = make::password(length, symbols)?;
    save_new(deps, new, &secret, "generate")
}

/// `keep_run`: a command with secrets in its environment.
///
/// # Errors
///
/// When an item is missing or may not be used so, or the command fails to start.
pub fn run_command(deps: &Deps, args: &Value) -> Answer {
    let names = words(args, "names");
    if names.is_empty() {
        return Err(Refusal(
            "names is required: the secrets to hand to the command".into(),
        ));
    }
    let command = needed(args, "command")?;
    let reason = needed(args, "reason")?;
    let (all, scrub) = scrubbers(deps)?;
    let mut given = Vec::new();
    for name in &names {
        let (item, secret) = all
            .get(find(&all, name)?)
            .ok_or_else(|| Refusal("lost".into()))?;
        gate(deps, item, Use::Run, &format!("{reason}\n$ {command}"))?;
        given.push((item, secret));
    }
    let hand = if args
        .get("as_file")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        run::Hand::File
    } else {
        run::Hand::Env
    };
    let job = run::Job {
        command,
        cwd: args.get("cwd").and_then(Value::as_str),
        timeout: seconds(args, "timeout_secs", 120, 1800),
        hand,
    };
    let done = run::run(&job, &given, &scrub)?;
    let detail = json!({ "command": command, "reason": reason, "exit_code": done.exit_code });
    log("run", &names.join(","), "ran", &detail, &scrub);
    Ok(json!({
        "exit_code": done.exit_code,
        "output": done.output,
        "timed_out": done.timed_out,
        "truncated": done.truncated,
        "redactions": done.redactions,
    }))
}

/// `keep_type`: a command whose password prompt gets the secret typed in.
///
/// # Errors
///
/// When the item is missing, may not be typed, or the pty fails.
pub fn type_into(deps: &Deps, args: &Value) -> Answer {
    let name = needed(args, "name")?;
    let command = needed(args, "command")?;
    let reason = needed(args, "reason")?;
    let (all, scrub) = scrubbers(deps)?;
    let (item, secret) = all
        .get(find(&all, name)?)
        .ok_or_else(|| Refusal("lost".into()))?;
    gate(deps, item, Use::Type, &format!("{reason}\n$ {command}"))?;
    let job = typing::Prompted {
        command,
        prompt: args.get("prompt_pattern").and_then(Value::as_str),
        timeout: seconds(args, "timeout_secs", 120, 1800),
    };
    let done = typing::run(item, secret, &job, &scrub)?;
    let detail = json!({ "command": command, "reason": reason, "typed": done.typed });
    log("type", name, "ran", &detail, &scrub);
    Ok(json!({
        "exit_code": done.exit_code,
        "output": done.output,
        "typed": done.typed,
        "withheld_from": done.withheld_from,
        "timed_out": done.timed_out,
        "truncated": done.truncated,
    }))
}

/// `keep_fill`: type a password or username into a field of a page.
///
/// # Errors
///
/// When the item is missing, the tab is not on its domains, or the browser fails.
pub fn fill_field(deps: &Deps, args: &Value) -> Answer {
    let name = needed(args, "name")?;
    let reason = needed(args, "reason")?;
    let tab = args
        .get("tab")
        .and_then(Value::as_u64)
        .ok_or_else(|| Refusal("tab is required".into()))?;
    let field = match text(args, "field") {
        "" => "password",
        other => other,
    };
    let target = match (
        args.get("ref").and_then(Value::as_str),
        args.get("selector").and_then(Value::as_str),
    ) {
        (Some(r), _) => json!({ "ref": r }),
        (None, Some(s)) => json!({ "selector": s }),
        (None, None) => return Err(Refusal("give ref (from a snapshot) or selector".into())),
    };
    let (all, scrub) = scrubbers(deps)?;
    let (item, secret) = all
        .get(find(&all, name)?)
        .ok_or_else(|| Refusal("lost".into()))?;
    if field == "password" {
        gate(
            deps,
            item,
            Use::Fill,
            &format!("{reason}\nFill its password into tab {tab}"),
        )?;
    }
    let place = fill::Place {
        tab,
        target: &target,
        field,
    };
    let host = fill::fill(deps.browser, item, secret, &place)?;
    log(
        "fill",
        name,
        "filled",
        &json!({ "host": host, "field": field, "reason": reason }),
        &scrub,
    );
    Ok(json!({ "filled": true, "host": host, "field": field }))
}

/// `keep_describe`: rename an item, or change its label or note.
///
/// # Errors
///
/// When the item is missing, the new name is taken, or the note holds a secret.
pub fn describe(deps: &Deps, args: &Value) -> Answer {
    let name = needed(args, "name")?;
    let (all, scrub) = scrubbers(deps)?;
    let (old, secret) = all
        .get(find(&all, name)?)
        .ok_or_else(|| Refusal("lost".into()))?;
    let mut new = old.clone();
    if let Some(label) = args.get("label").and_then(Value::as_str) {
        new.label = item::one_line(label);
    }
    if let Some(note) = args.get("note").and_then(Value::as_str) {
        new.note = item::one_line(note);
    }
    let rename = text(args, "rename").trim();
    if !rename.is_empty() && rename != name {
        if all.iter().any(|(i, _)| i.name == rename) {
            return Err(Refusal(format!("{rename} is taken")));
        }
        if new.env == item::default_env(name) {
            new.env = item::default_env(rename);
        }
        rename.clone_into(&mut new.name);
    }
    new.check()?;
    if scrub.finds(&new.label) || scrub.finds(&new.note) {
        return Err(Refusal(
            "the label or note has a saved secret in it; it was not saved".into(),
        ));
    }
    deps.keyring.save(&new, secret)?;
    if new.name != old.name {
        deps.keyring.forget(&old.name)?;
    }
    log(
        "describe",
        &new.name,
        "saved",
        &json!({ "was": old.name }),
        &scrub,
    );
    Ok(json!({ "item": for_agent(&new, &settings::current()) }))
}

/// `keep_forget`: delete an item, when the person agrees.
///
/// # Errors
///
/// When the item is missing, the person does not agree, or has turned agents'
/// deleting off.
pub fn forget(deps: &Deps, args: &Value) -> Answer {
    let name = needed(args, "name")?;
    if !settings::current().agents_forget {
        return Err(Refusal(format!(
            "agents may not delete secrets here. The person can, with `keep rm {name}`."
        )));
    }
    let (all, scrub) = scrubbers(deps)?;
    let (item, _) = all
        .get(find(&all, name)?)
        .ok_or_else(|| Refusal("lost".into()))?;
    if !deps.person.confirm_forget(item) {
        return Err(Refusal(format!("the person kept {name}")));
    }
    deps.keyring.forget(name)?;
    log(
        "forget",
        name,
        "deleted",
        &json!({ "reason": text(args, "reason") }),
        &scrub,
    );
    Ok(json!({ "deleted": name }))
}

/// `keep_audit`: the last uses.
///
/// # Errors
///
/// Never: an empty log is an empty list.
pub fn audit_tail(_deps: &Deps, args: &Value) -> Answer {
    let limit = usize::try_from(
        args.get("limit")
            .and_then(Value::as_u64)
            .unwrap_or(30)
            .clamp(1, 500),
    )
    .unwrap_or(30);
    Ok(json!({ "entries": audit::tail(limit) }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fill::fake::Fake as Brave;
    use crate::person::fake::Fake as Someone;
    use crate::store::fake::Fake as Ring;
    use std::cell::RefCell;

    const VALUE: &str = "ghp_tools_test_secret_0001";

    fn ring() -> Ring {
        let mut gh = Item::new("gh-token", "GitHub token");
        gh.domains = vec!["github.com".into()];
        gh.note = "for gh and the release script".into();
        Ring::with(&[(gh, VALUE)])
    }

    fn brave() -> Brave {
        Brave {
            at: "https://github.com/login".into(),
            calls: RefCell::default(),
        }
    }

    #[test]
    fn the_list_has_descriptions_and_no_values() {
        let (k, p, b) = (ring(), Someone::saying(true), brave());
        let deps = Deps {
            keyring: &k,
            person: &p,
            browser: &b,
        };
        let listed = list(&deps, &json!({ "query": "release" }))
            .unwrap()
            .to_string();
        assert!(
            listed.contains("gh-token") && listed.contains("release script"),
            "{listed}"
        );
        assert!(!listed.contains(VALUE));
        assert_eq!(
            list(&deps, &json!({ "query": "nothing-like-it" })).unwrap()["items"],
            json!([])
        );
    }

    #[test]
    fn a_use_the_person_turns_down_does_not_happen() {
        let (k, p, b) = (ring(), Someone::saying(false), brave());
        let deps = Deps {
            keyring: &k,
            person: &p,
            browser: &b,
        };
        let args = json!({ "names": ["gh-token"], "command": "echo hi", "reason": "test" });
        assert!(run_command(&deps, &args).is_err());
        assert_eq!(p.asked.borrow().len(), 1);
        let fill = json!({ "name": "gh-token", "tab": 1, "selector": "#p", "reason": "sign in" });
        assert!(fill_field(&deps, &fill).is_err());
        assert!(b.calls.borrow().is_empty(), "nothing reached the browser");
    }

    #[test]
    fn an_allowed_use_runs_and_comes_back_scrubbed() {
        let (k, p, b) = (ring(), Someone::saying(true), brave());
        let deps = Deps {
            keyring: &k,
            person: &p,
            browser: &b,
        };
        let args =
            json!({ "names": ["gh-token"], "command": "echo \"$GH_TOKEN\"", "reason": "test" });
        let done = run_command(&deps, &args).unwrap();
        assert_eq!(done["exit_code"], 0);
        assert!(!done.to_string().contains(VALUE), "{done}");
        let fill = json!({ "name": "gh-token", "tab": 1, "ref": "e12", "reason": "sign in" });
        assert_eq!(fill_field(&deps, &fill).unwrap()["host"], "github.com");
    }

    #[test]
    fn a_trusted_item_is_used_without_asking() {
        let mut item = Item::new("ci", "CI key");
        item.confirm = false;
        let k = Ring::with(&[(item, "trusted-value-12345")]);
        let (p, b) = (Someone::saying(false), brave());
        let deps = Deps {
            keyring: &k,
            person: &p,
            browser: &b,
        };
        let args = json!({ "names": ["ci"], "command": "true", "reason": "test" });
        assert_eq!(run_command(&deps, &args).unwrap()["exit_code"], 0);
        assert!(p.asked.borrow().is_empty());
    }

    #[test]
    fn describe_renames_and_notes_but_never_widens() {
        let (k, p, b) = (ring(), Someone::saying(true), brave());
        let deps = Deps {
            keyring: &k,
            person: &p,
            browser: &b,
        };
        let args = json!({ "name": "gh-token", "rename": "github-release", "note": "rotates\nin March",
            "uses": ["run"], "domains": ["evil.io"] });
        let done = describe(&deps, &args).unwrap();
        assert_eq!(done["item"]["name"], "github-release");
        assert_eq!(done["item"]["note"], "rotates in March");
        assert_eq!(done["item"]["env"], "GITHUB_RELEASE");
        assert_eq!(
            done["item"]["domains"],
            json!(["github.com"]),
            "domains are the person's"
        );
        let names: Vec<String> = k.list().unwrap().into_iter().map(|i| i.name).collect();
        assert_eq!(names, ["github-release"]);
        let leak = json!({ "name": "github-release", "note": format!("value is {VALUE}") });
        assert!(describe(&deps, &leak).is_err());
    }

    #[test]
    fn a_generated_password_is_saved_and_not_shown() {
        let (k, p, b) = (Ring::default(), Someone::saying(true), brave());
        let deps = Deps {
            keyring: &k,
            person: &p,
            browser: &b,
        };
        let done = generate(
            &deps,
            &json!({ "name": "site", "label": "A site", "domains": ["site.com"] }),
        )
        .unwrap();
        let (_, secret) = k.load("site").unwrap().unwrap();
        assert_eq!(secret.expose().len(), 24);
        assert!(!done
            .to_string()
            .contains(&*String::from_utf8_lossy(secret.expose())));
        assert!(
            generate(&deps, &json!({ "name": "site", "label": "again" })).is_err(),
            "no silent replace"
        );
    }

    fn set(partial: &Value) {
        settings::change(partial).unwrap();
    }

    #[test]
    fn usernames_are_kept_from_agents_when_the_person_says_so() {
        let mut item = Item::new("mail", "Mail");
        item.username = "octo@example.com".into();
        let k = Ring::with(&[(item, VALUE)]);
        let (p, b) = (Someone::saying(true), brave());
        let deps = Deps {
            keyring: &k,
            person: &p,
            browser: &b,
        };
        let listed = list(&deps, &json!({ "query": "octo" })).unwrap();
        assert_eq!(listed["items"][0]["username"], "octo@example.com");
        set(&json!({ "agents_list_usernames": false }));
        let listed = list(&deps, &json!({})).unwrap();
        assert_eq!(listed["items"][0]["name"], "mail");
        assert!(!listed.to_string().contains("octo"), "{listed}");
        let found = list(&deps, &json!({ "query": "octo" })).unwrap();
        assert_eq!(found["items"], json!([]));
        let renamed = describe(&deps, &json!({ "name": "mail", "label": "Post" })).unwrap();
        assert!(!renamed.to_string().contains("octo"), "{renamed}");
    }

    #[test]
    fn making_and_deleting_obey_the_settings() {
        let (k, b) = (ring(), brave());
        let (no, yes) = (Someone::saying(false), Someone::saying(true));
        let deps = |person| Deps {
            keyring: &k,
            person,
            browser: &b,
        };
        let new = json!({ "name": "site", "label": "A site" });
        set(&json!({ "agents_generate": false, "agents_forget": false, "ask_each_use": false }));
        assert!(generate(&deps(&no), &new).is_err());
        assert!(k.load("site").unwrap().is_none());
        let done = generate(&deps(&yes), &new).unwrap();
        assert_eq!(yes.asked.borrow().len(), 1);
        assert_eq!(done["item"]["asks_each_use"], false);
        let gone = forget(&deps(&yes), &json!({ "name": "site", "reason": "x" }));
        assert!(gone.unwrap_err().0.contains("keep rm site"));
        assert!(k.load("site").unwrap().is_some());
    }

    #[test]
    fn an_ask_is_given_the_life_the_person_set() {
        use crate::person::Offer;
        struct Sees(RefCell<Vec<Option<u64>>>);
        impl Person for Sees {
            fn approve(&self, _item: &Item, _what: &str) -> bool {
                false
            }
            fn offer(&self, _label: &str, _why: &str, _taken: &dyn Fn() -> bool) -> Offer {
                let seen = request::waiting()
                    .into_iter()
                    .find(|r| r.item.name == "life-of-an-ask");
                self.0.borrow_mut().push(seen.unwrap().item.expires);
                Offer::Declined
            }
            fn open_prompt(&self, _id: &str) -> std::io::Result<()> {
                Ok(())
            }
            fn confirm_forget(&self, _item: &Item) -> bool {
                false
            }
        }
        let (k, p, b) = (Ring::default(), Sees(RefCell::default()), brave());
        let deps = Deps {
            keyring: &k,
            person: &p,
            browser: &b,
        };
        let plain = json!({ "name": "life-of-an-ask", "label": "x", "reason": "y" });
        let mut good = plain.clone();
        good["hours"] = json!(0);
        ask(&deps, &plain).unwrap();
        set(&json!({ "agent_hours": 24 }));
        ask(&deps, &plain).unwrap();
        ask(&deps, &good).unwrap();
        let seen = p.0.borrow();
        assert!(seen[0].is_none() && seen[1].is_some() && seen[2].is_none());
    }

    #[test]
    fn forgetting_needs_the_persons_yes() {
        let (k, b) = (ring(), brave());
        let no = Someone::saying(false);
        let deps = Deps {
            keyring: &k,
            person: &no,
            browser: &b,
        };
        assert!(forget(&deps, &json!({ "name": "gh-token", "reason": "x" })).is_err());
        assert_eq!(k.list().unwrap().len(), 1);
        let yes = Someone::saying(true);
        let deps = Deps {
            keyring: &k,
            person: &yes,
            browser: &b,
        };
        assert!(forget(&deps, &json!({ "name": "gh-token", "reason": "x" })).is_ok());
        assert_eq!(k.list().unwrap().len(), 0);
    }
}
