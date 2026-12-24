//! 1Password's `.1pux`: `export.data`, as 1Password's format page describes
//! it, with the value types and category numbers its own exports have.

use super::draft::{finish, Draft};
use super::{list, text, Contents, Error, Kind, Skipped, Source, MAX_ENTRIES};
use serde_json::Value;

/// Category numbers that change how an item is read.
mod category {
    pub const CARD: &str = "002";
    pub const NOTE: &str = "003";
    pub const PASSWORD: &str = "005";
    pub const DOCUMENT: &str = "006";
    pub const SERVER: &str = "110";
    pub const API: &str = "112";
    pub const SSH: &str = "114";
}

/// Plain fields that are secrets in the category they belong to, by field id:
/// 1Password does not hide them, but they are what the item is for.
const PLAIN_SECRETS: &[(&str, &[&str])] = &[
    ("100", &["reg_code"]),
    ("101", &["accountNo", "routingNo", "iban"]),
    ("103", &["number"]),
    ("106", &["number"]),
    ("108", &["number"]),
];

fn login_fields(draft: &mut Draft, details: &Value) {
    for field in list(details, "loginFields") {
        let value = text(field, "value");
        match text(field, "designation") {
            "username" => {
                if draft.username.is_empty() {
                    draft.username = value.to_string();
                }
            }
            "password" => draft.set_main(value),
            _ => {
                // The page says `type`, the files say `fieldType`.
                let kind = match text(field, "fieldType") {
                    "" => text(field, "type"),
                    kind => kind,
                };
                // A checkbox or a button of the form it was saved from.
                if !["C", "B", "I", "S"].contains(&kind) {
                    draft.field(text(field, "name"), value, kind == "P");
                }
            }
        }
    }
}

/// A key's file ends with a line break, or ssh does not read it.
fn ssh_key(draft: &mut Draft, value: &Value) {
    let inner = value.get("metadata").map_or("", |m| text(m, "privateKey"));
    let key = match text(value, "privateKey") {
        "" => inner,
        key => key,
    };
    if key.is_empty() {
        return;
    }
    let mut key = super::kept(key);
    if !key.ends_with('\n') {
        key.push('\n');
    }
    if draft.main.is_none() {
        draft.main = Some(key);
    } else {
        draft.field("ssh key", &key, true);
    }
}

/// One field of a section, whose name falls back to its section's.
fn section_field(draft: &mut Draft, kind: &str, section: &str, field: &Value) {
    let id = text(field, "id");
    let name = [text(field, "title"), section, id]
        .into_iter()
        .find(|n| !n.trim().is_empty())
        .unwrap_or("field");
    let is = |words: &[&str]| {
        words.contains(&id) || words.contains(&name.trim().to_lowercase().as_str())
    };
    let Some((sort, value)) = field
        .get("value")
        .and_then(Value::as_object)
        .and_then(|v| v.iter().find(|(_, v)| !v.is_null()))
    else {
        return;
    };
    let plain = value.as_str().unwrap_or("");
    match sort.as_str() {
        "concealed" if is(&["password", "credential"]) && draft.main.is_none() => {
            draft.set_main(plain);
        }
        "concealed" | "creditCardNumber" => draft.field(name, plain, true),
        "totp" => draft.code(plain),
        "sshKey" => ssh_key(draft, value),
        "file" => draft.lost.push("it has a file"),
        "reference" => {}
        "string" if is(&["username"]) && draft.username.is_empty() => {
            draft.username = plain.to_string();
        }
        "string" | "url"
            if (kind == category::SERVER && id == "url")
                || (kind == category::API && is(&["hostname"]))
                || (sort == "url" && is(&["url", "website"])) =>
        {
            draft.urls.push(plain.to_string());
        }
        "string" => {
            let secret = PLAIN_SECRETS
                .iter()
                .any(|(of, ids)| *of == kind && ids.contains(&id));
            draft.field(name, plain, secret);
        }
        // Dates, menus, addresses and the like are objects and numbers.
        _ => draft.plain.push(name.to_string()),
    }
}

fn draft_of(vault: &str, item: &Value) -> Draft {
    let empty = Value::Null;
    let overview = item.get("overview").unwrap_or(&empty);
    let details = item.get("details").unwrap_or(&empty);
    let kind = text(item, "categoryUuid");
    let mut draft = Draft {
        title: text(overview, "title").to_string(),
        group: vault.to_string(),
        kind: match kind {
            category::NOTE => Kind::Note,
            category::API => Kind::ApiKey,
            category::SSH => Kind::SshKey,
            category::CARD => Kind::Card,
            _ => Kind::Password,
        },
        ..Draft::default()
    };
    draft.urls.push(text(overview, "url").to_string());
    for url in list(overview, "urls") {
        draft.urls.push(text(url, "url").to_string());
    }
    if kind == category::PASSWORD {
        draft.set_main(text(details, "password"));
    }
    login_fields(&mut draft, details);
    for section in list(details, "sections") {
        let title = text(section, "title");
        for field in list(section, "fields") {
            section_field(&mut draft, kind, title, field);
        }
    }
    let document = details
        .get("documentAttributes")
        .is_some_and(Value::is_object);
    if document || kind == category::DOCUMENT {
        draft.lost.push("it is a document");
    }
    let notes = text(details, "notesPlain");
    if kind == category::NOTE {
        draft.set_main(notes);
    } else {
        draft.notes = super::kept(notes);
    }
    draft
}

fn gone(item: &Value) -> Option<&'static str> {
    if item.get("trashed").and_then(Value::as_bool) == Some(true) {
        return Some("it is in the trash");
    }
    match text(item, "state") {
        "" | "active" => None,
        "archived" => Some("it is archived"),
        _ => Some("it was deleted"),
    }
}

/// The entries of `export.data`.
///
/// # Errors
///
/// When it is not that, or holds too much.
pub fn read(doc: &Value) -> Result<Contents, Error> {
    if !doc.get("accounts").is_some_and(Value::is_array) {
        return Err(Error::Unknown);
    }
    let (mut drafts, mut skipped) = (Vec::new(), Vec::new());
    let vaults = list(doc, "accounts").iter().flat_map(|a| list(a, "vaults"));
    for vault in vaults {
        let name = vault.get("attrs").map_or("", |a| text(a, "name"));
        for item in list(vault, "items") {
            if drafts.len().saturating_add(skipped.len()) >= MAX_ENTRIES {
                return Err(Error::TooMany);
            }
            if let Some(why) = gone(item) {
                let title = item.get("overview").map_or("", |o| text(o, "title"));
                skipped.push(Skipped {
                    title: crate::item::one_line(title),
                    reason: why.to_string(),
                });
            } else {
                drafts.push(draft_of(name, item));
            }
        }
    }
    finish(Source::OnePassword, drafts, skipped)
}
