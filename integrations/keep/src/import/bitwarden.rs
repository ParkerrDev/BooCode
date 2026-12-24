//! Bitwarden's JSON export, from its own `CipherExport` and what is in it,
//! and keep's, which is the same with one field more.

use super::draft::{finish, Draft};
use super::{kept, list, text, Contents, Error, Kind, Skipped, Source, MAX_ENTRIES};
use crate::item::Item;
use serde_json::Value;
use std::collections::HashMap;

/// The custom field in which keep writes all it knows about an item, as JSON.
/// Bitwarden shows it as text and keeps it.
pub const KEEP_FIELD: &str = "keep";

/// A custom field's type when its value was hidden.
const HIDDEN: u64 = 1;

/// The parts of an item that are secrets, by the object they are in, with
/// what each is called. Every other text in these objects is left out by name.
const SECRETS: &[(&str, &[(&str, &str)])] = &[
    ("card", &[("number", "number"), ("code", "security code")]),
    (
        "identity",
        &[
            ("ssn", "social security number"),
            ("passportNumber", "passport number"),
            ("licenseNumber", "license number"),
        ],
    ),
    (
        "bankAccount",
        &[
            ("accountNumber", "account number"),
            ("routingNumber", "routing number"),
            ("iban", "iban"),
            ("pin", "pin"),
        ],
    ),
    ("driversLicense", &[("licenseNumber", "license number")]),
    (
        "passport",
        &[
            ("passportNumber", "passport number"),
            ("nationalIdentificationNumber", "national id number"),
        ],
    ),
];

/// An item keep wrote about, if `text` is that and all of it is acceptable.
/// The file may come from anyone: `check` holds every field to what keep
/// itself would take, and `created`, which it does not look at, is a time.
pub fn whole(text: &str) -> Option<Item> {
    let mut item: Item = serde_json::from_str(text).ok()?;
    item.check().ok()?;
    let dated = item.created.len() <= 40 && !item.created.chars().any(char::is_control);
    if !dated {
        item.created = crate::audit::now();
    }
    Some(item)
}

fn groups(doc: &Value) -> HashMap<&str, &str> {
    ["folders", "collections"]
        .iter()
        .flat_map(|key| list(doc, key))
        .map(|g| (text(g, "id"), text(g, "name")))
        .filter(|(id, _)| !id.is_empty())
        .collect()
}

fn login(draft: &mut Draft, login: &Value) {
    draft.username = text(login, "username").to_string();
    draft.set_main(text(login, "password"));
    draft.code(text(login, "totp"));
    for uri in list(login, "uris") {
        draft.urls.push(text(uri, "uri").to_string());
    }
    if !list(login, "fido2Credentials").is_empty() {
        draft.lost.push("it has a passkey");
    }
}

/// The parts of a card, an identity and the like.
fn parts(draft: &mut Draft, item: &Value) {
    for (object, secrets) in SECRETS {
        let Some(fields) = item.get(object).and_then(Value::as_object) else {
            continue;
        };
        for (key, called) in *secrets {
            let value = fields.get(*key).and_then(Value::as_str);
            draft.field(called, value.unwrap_or(""), true);
        }
        let shown = fields
            .iter()
            .filter(|(key, value)| {
                let secret = secrets.iter().any(|(name, _)| name == key);
                !secret && value.as_str().is_some_and(|v| !v.is_empty())
            })
            .map(|(key, _)| key.clone());
        draft.plain.extend(shown);
    }
}

fn custom(draft: &mut Draft, item: &Value) {
    for field in list(item, "fields") {
        let (name, value) = (text(field, "name"), text(field, "value"));
        if name == KEEP_FIELD && draft.whole.is_none() {
            draft.whole = whole(value);
            if draft.whole.is_some() {
                continue;
            }
        }
        let hidden = field.get("type").and_then(Value::as_u64) == Some(HIDDEN);
        draft.field(name, value, hidden);
    }
}

fn draft_of(item: &Value, groups: &HashMap<&str, &str>) -> Draft {
    let in_group = |id: &str| groups.get(id).copied().unwrap_or("").to_string();
    let mut draft = Draft {
        title: text(item, "name").to_string(),
        group: in_group(text(item, "folderId")),
        ..Draft::default()
    };
    if draft.group.is_empty() {
        let first = list(item, "collectionIds").first().and_then(Value::as_str);
        draft.group = in_group(first.unwrap_or(""));
    }
    if let Some(part) = item.get("login").filter(|l| l.is_object()) {
        login(&mut draft, part);
    }
    if item.get("card").is_some_and(Value::is_object) {
        draft.kind = Kind::Card;
    }
    parts(&mut draft, item);
    if let Some(key) = item.get("sshKey").filter(|k| k.is_object()) {
        draft.kind = Kind::SshKey;
        draft.set_main(text(key, "privateKey"));
        if !text(key, "publicKey").is_empty() {
            draft.plain.push("public key".into());
        }
    }
    custom(&mut draft, item);
    let notes = text(item, "notes");
    let login = item.get("login").is_some_and(Value::is_object);
    match (&draft.whole, login) {
        // keep's own note is in its field too, so it is not a second secret.
        (Some(_), true) => {}
        (Some(_), false) => draft.set_main(notes),
        (None, _) if item.get("type").and_then(Value::as_u64) == Some(2) => {
            draft.kind = Kind::Note;
            draft.set_main(notes);
        }
        (None, _) => draft.notes = kept(notes),
    }
    draft
}

/// The entries of a Bitwarden export that is not sealed.
///
/// # Errors
///
/// When it is not one, or holds too much.
pub fn read(doc: &Value) -> Result<Contents, Error> {
    let items = doc
        .get("items")
        .and_then(Value::as_array)
        .ok_or(Error::Unknown)?;
    if items.len() > MAX_ENTRIES {
        return Err(Error::TooMany);
    }
    let groups = groups(doc);
    let (mut drafts, mut skipped) = (Vec::new(), Vec::new());
    for item in items {
        let gone = [
            ("deletedDate", "it is in the trash"),
            ("archivedDate", "it is archived"),
        ]
        .iter()
        .find(|(key, _)| item.get(key).is_some_and(|v| !v.is_null()));
        if let Some((_, why)) = gone {
            skipped.push(Skipped {
                title: crate::item::one_line(text(item, "name")),
                reason: (*why).to_string(),
            });
        } else {
            drafts.push(draft_of(item, &groups));
        }
    }
    finish(source_of(&drafts, Source::Bitwarden), drafts, skipped)
}

/// keep, when keep wrote every entry, and `other` when not.
pub fn source_of(drafts: &[Draft], other: Source) -> Source {
    if !drafts.is_empty() && drafts.iter().all(|d| d.whole.is_some()) {
        Source::Keep
    } else {
        other
    }
}

/// The custom fields of a CSV row: one `name: value` a line, and nothing that
/// says which were hidden.
pub fn csv_fields(draft: &mut Draft, joined: &str) {
    for line in joined.lines() {
        let Some((name, value)) = line.split_once(": ") else {
            continue;
        };
        if name == KEEP_FIELD && draft.whole.is_none() {
            draft.whole = whole(value);
            if draft.whole.is_some() {
                continue;
            }
        }
        // A hidden field looks like any other here. Only its name tells, and
        // one that does not is said to be left out.
        draft.field(name, value, false);
    }
}
