//! A desktop app's requests about files: what an export holds, bringing it in,
//! and writing one. Answers have titles, names and reasons, never a value.

use crate::app::{needed, Error};
use crate::export::{self, Format};
use crate::import::{self, twofa::Codes, Contents, Entry, Job, Opened, Source, Taken};
use crate::store::Keyring;
use crate::wipe::take;
use serde_json::{json, Value};
use std::path::PathBuf;

type Answer = Result<Value, Error>;

fn flag(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(Value::as_bool)
}

/// Look into a file, or bring it in.
pub fn import(keyring: &dyn Keyring, args: &mut Value) -> Answer {
    let password = take(args, "password");
    let path = PathBuf::from(needed(args, "path")?);
    let opened = import::open(&path, password.as_ref().map(|p| p.as_str()))?;
    if flag(args, "check") == Some(true) {
        return look(keyring, &opened);
    }
    match opened {
        Opened::Locked { wrong: true } => Err(import::Error::Wrong.into()),
        Opened::Locked { wrong: false } => Err(import::Error::Locked.into()),
        Opened::Read(contents) => bring_in(keyring, contents, args),
    }
}

fn look(keyring: &dyn Keyring, opened: &Opened) -> Answer {
    let contents = match opened {
        // Only Bitwarden's are sealed. One that keep wrote is one of those
        // until it is open.
        Opened::Locked { wrong } => {
            return Ok(json!({ "source": Source::Bitwarden.word(), "locked": true,
                "wrong": wrong, "entries": [], "skipped": [] }));
        }
        Opened::Read(contents) => contents,
    };
    let states = import::check(keyring, contents)?;
    let entries: Vec<Value> = contents
        .entries
        .iter()
        .zip(states)
        .enumerate()
        .map(|(id, (entry, state))| shown(id, entry, state))
        .collect();
    let skipped: Vec<Value> = contents
        .skipped
        .iter()
        .map(|s| json!({ "title": s.title, "reason": s.reason }))
        .collect();
    Ok(json!({ "source": contents.source.word(), "locked": false,
        "entries": entries, "skipped": skipped }))
}

fn shown(id: usize, entry: &Entry, state: &str) -> Value {
    json!({
        "id": id,
        "name": entry.item.name,
        "title": entry.title,
        "kind": entry.kind.word(),
        "username": entry.item.username,
        "sites": entry.item.domains,
        "group": entry.group,
        "state": state,
        "totp": entry.totp.is_some(),
    })
}

fn bring_in(keyring: &dyn Keyring, contents: Contents, args: &Value) -> Answer {
    let ids = match args.get("ids") {
        None | Some(Value::Null) => None,
        Some(Value::Array(ids)) => {
            let ids: Option<Vec<u64>> = ids.iter().map(Value::as_u64).collect();
            Some(ids.ok_or(Error::Missing("a list of whole numbers in ids"))?)
        }
        Some(_) => return Err(Error::Missing("a list of whole numbers in ids")),
    };
    let job = Job {
        ids,
        taken: Taken::named(args.get("taken").and_then(Value::as_str).unwrap_or(""))?,
        ask: flag(args, "ask") != Some(false),
        codes: Codes::wanted(flag(args, "twofa") == Some(true)),
    };
    let done = import::apply(keyring, contents, &job)?;
    let failed: Vec<Value> = done
        .failed
        .iter()
        .map(|f| json!({ "title": f.title, "reason": f.reason }))
        .collect();
    Ok(
        json!({ "added": done.added, "replaced": done.replaced, "kept": done.kept,
        "totp": done.totp, "failed": failed }),
    )
}

/// Write what is saved to a new file.
pub fn export(keyring: &dyn Keyring, args: &mut Value) -> Answer {
    let password = take(args, "password");
    let path = PathBuf::from(needed(args, "path")?);
    let format = Format::named(
        needed(args, "format")?,
        password.as_ref().map(|p| p.as_str()),
    )?;
    let names = match args.get("names") {
        None | Some(Value::Null) => None,
        Some(Value::Array(names)) => {
            let names: Option<Vec<String>> = names
                .iter()
                .map(|n| n.as_str().map(str::to_string))
                .collect();
            Some(names.ok_or(Error::Missing("a list of names"))?)
        }
        Some(_) => return Err(Error::Missing("a list of names")),
    };
    let written = export::export(keyring, &path, &format, names.as_deref())?;
    Ok(json!({ "written": written, "path": path }))
}
