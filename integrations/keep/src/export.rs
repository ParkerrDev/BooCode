//! Writing what is saved to a file: Bitwarden's password-protected JSON, which
//! Bitwarden, 1Password and keep open, or a plain CSV, which nearly everything
//! does and anyone can read.
//!
//! What keep knows about an item and others have no place for goes in one
//! custom field, so a file comes back into keep as it left.

use crate::import::{sealed, KEEP_FIELD};
use crate::item::Item;
use crate::store::{self, Keyring};
use crate::wipe::Parsed;
use boocode_sudo::secret::Secret;
use nix::fcntl::{renameat2, RenameFlags, AT_FDCWD};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

/// The shortest password a file is sealed with, in characters.
pub const MIN_PASSWORD: usize = 8;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("give the new file's whole path, starting with /")]
    Relative,
    #[error("{0} is there already, and keep does not write over a file")]
    Exists(PathBuf),
    #[error("cannot write {0}: {1}")]
    Write(PathBuf, std::io::Error),
    #[error("the file needs a password of at least {MIN_PASSWORD} characters")]
    Password,
    #[error("format is encrypted or csv, not {0:?}")]
    Format(String),
    #[error("nothing is saved as {0}")]
    NoItem(String),
    #[error("there is nothing saved to write")]
    Nothing,
    #[error("{0} is not text, which is all these files hold")]
    NotText(String),
    #[error(transparent)]
    Seal(#[from] crate::import::Error),
    #[error(transparent)]
    Store(#[from] store::Error),
    #[error("cannot write an item down: {0}")]
    Json(#[from] serde_json::Error),
}

/// How the file is written.
pub enum Format<'a> {
    Encrypted { password: &'a str },
    Csv,
}

impl<'a> Format<'a> {
    /// # Errors
    ///
    /// When `word` is neither, or the password is too short.
    pub fn named(word: &str, password: Option<&'a str>) -> Result<Self, Error> {
        match word {
            "csv" => Ok(Self::Csv),
            "encrypted" => {
                let long = |p: &&str| p.chars().count() >= MIN_PASSWORD;
                let password = password.filter(long).ok_or(Error::Password)?;
                Ok(Self::Encrypted { password })
            }
            other => Err(Error::Format(other.into())),
        }
    }

    fn word(&self) -> &'static str {
        match self {
            Self::Encrypted { .. } => "encrypted",
            Self::Csv => "csv",
        }
    }
}

/// All keep knows about `item`, for its field. In a table Bitwarden takes the
/// text after the last `: ` for the value, so none is left in it: `\u0020` is
/// a space to JSON.
fn about(item: &Item) -> Result<String, Error> {
    Ok(serde_json::to_string(item)?.replace(": ", ":\\u0020"))
}

fn value_of<'a>(item: &Item, secret: &'a Secret) -> Result<&'a str, Error> {
    std::str::from_utf8(secret.expose()).map_err(|_| Error::NotText(item.name.clone()))
}

fn or_null(text: &str) -> Value {
    if text.is_empty() {
        Value::Null
    } else {
        json!(text)
    }
}

fn addresses(item: &Item) -> Vec<String> {
    item.domains
        .iter()
        .map(|domain| format!("https://{domain}"))
        .collect()
}

/// An item as Bitwarden's. A value of several lines is a secure note, since a
/// password field holds one.
fn entry(item: &Item, secret: &Secret) -> Result<Value, Error> {
    let value = value_of(item, secret)?;
    let mut entry = json!({
        "id": sealed::uuid()?,
        "organizationId": null,
        "folderId": null,
        "collectionIds": null,
        "reprompt": 0,
        "favorite": false,
        "name": item.label,
        "fields": [{ "name": KEEP_FIELD, "value": about(item)?, "type": 0, "linkedId": null }],
    });
    let rest = if store::has_lines(value) {
        json!({ "type": 2, "notes": value, "secureNote": { "type": 0 } })
    } else {
        let uris: Vec<Value> = addresses(item)
            .iter()
            .map(|uri| json!({ "match": null, "uri": uri }))
            .collect();
        json!({ "type": 1, "notes": or_null(&item.note), "login": {
            "uris": uris, "username": or_null(&item.username), "password": value, "totp": null,
        } })
    };
    if let (Some(all), Value::Object(rest)) = (entry.as_object_mut(), rest) {
        all.extend(rest);
    }
    Ok(entry)
}

fn encrypted(all: &[(Item, Secret)], password: &str, rounds: u32) -> Result<Vec<u8>, Error> {
    // Wiped however this ends, so it is made before the first item goes in.
    let mut doc = Parsed(json!({ "encrypted": false, "folders": [], "items": [] }));
    for (item, secret) in all {
        let entry = entry(item, secret)?;
        if let Some(items) = doc.0.get_mut("items").and_then(Value::as_array_mut) {
            items.push(entry);
        }
    }
    Ok(sealed::seal(&doc, password, rounds)?)
}

/// Bitwarden's own columns, in its order.
const COLUMNS: &str = "folder,favorite,type,name,notes,fields,reprompt,archivedDate,\
login_uri,login_username,login_password,login_totp\r\n";

/// The row of an item, in the columns above.
fn row(item: &Item, secret: &Secret) -> Result<[Zeroizing<String>; 12], Error> {
    let value = value_of(item, secret)?;
    let field = format!("{KEEP_FIELD}: {}", about(item)?);
    let sites = addresses(item).join(",");
    let (kind, notes, login) = if store::has_lines(value) {
        ("note", value, ["", "", ""])
    } else {
        (
            "login",
            item.note.as_str(),
            [&*sites, &*item.username, value],
        )
    };
    let [sites, username, password] = login;
    Ok([
        "",
        "",
        kind,
        &*item.label,
        notes,
        &*field,
        "0",
        "",
        sites,
        username,
        password,
        "",
    ]
    .map(|text| Zeroizing::new(text.to_string())))
}

fn table(all: &[(Item, Secret)]) -> Result<Zeroizing<Vec<u8>>, Error> {
    let rows = all
        .iter()
        .map(|(item, secret)| row(item, secret))
        .collect::<Result<Vec<_>, _>>()?;
    // At most twice each field, when it is all quotes, and a few around it.
    let size = rows
        .iter()
        .flatten()
        .map(|field| field.len().saturating_mul(2).saturating_add(4))
        .fold(COLUMNS.len(), usize::saturating_add);
    let mut out = Zeroizing::new(Vec::with_capacity(size));
    out.extend_from_slice(COLUMNS.as_bytes());
    for row in &rows {
        for (at, field) in row.iter().enumerate() {
            if at > 0 {
                out.push(b',');
            }
            quoted(&mut out, field);
        }
        out.extend_from_slice(b"\r\n");
    }
    Ok(out)
}

fn quoted(out: &mut Vec<u8>, field: &str) {
    if field.is_empty() {
        return;
    }
    out.push(b'"');
    for byte in field.bytes() {
        if byte == b'"' {
            out.push(byte);
        }
        out.push(byte);
    }
    out.push(b'"');
}

/// Put a finished file at its place, unless something came to be there.
fn settle(from: &Path, to: &Path) -> std::io::Result<()> {
    let flags = RenameFlags::RENAME_NOREPLACE;
    match renameat2(AT_FDCWD, from, AT_FDCWD, to, flags) {
        Ok(()) => Ok(()),
        Err(nix::errno::Errno::EEXIST) => Err(std::io::ErrorKind::AlreadyExists.into()),
        // Some network drives cannot do that. A link is never made over a
        // file either.
        Err(_) => std::fs::hard_link(from, to).and_then(|()| std::fs::remove_file(from)),
    }
}

/// Write `bytes` to a new private file at `path`, whole or not at all.
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let fail = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::AlreadyExists => Error::Exists(path.to_path_buf()),
        _ => Error::Write(path.to_path_buf(), e),
    };
    let tmp = path.with_file_name(format!(".keep-{}.tmp", sealed::uuid()?));
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(fail)?;
    let done = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| settle(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done.map_err(fail)
}

/// Is `path` one a new file can be written to? A link counts as taken, even
/// one to nothing.
///
/// # Errors
///
/// Says why not.
pub fn check_path(path: &Path) -> Result<(), Error> {
    if !path.is_absolute() || path.file_name().is_none() {
        return Err(Error::Relative);
    }
    if std::fs::symlink_metadata(path).is_ok() {
        return Err(Error::Exists(path.to_path_buf()));
    }
    Ok(())
}

/// Write the items called `names`, or all of them, to a new file. How many.
///
/// # Errors
///
/// When the path is taken, a name is not saved, or the file cannot be written.
pub fn export(
    keyring: &dyn Keyring,
    path: &Path,
    format: &Format,
    names: Option<&[String]>,
) -> Result<usize, Error> {
    check_path(path)?;
    let mut all = keyring.all()?;
    if let Some(names) = names {
        let saved: HashSet<&str> = all.iter().map(|(i, _)| i.name.as_str()).collect();
        if let Some(missing) = names.iter().find(|n| !saved.contains(n.as_str())) {
            return Err(Error::NoItem(missing.clone()));
        }
        all.retain(|(item, _)| names.contains(&item.name));
    }
    if all.is_empty() {
        return Err(Error::Nothing);
    }
    match format {
        Format::Encrypted { password } => {
            write_new(path, &encrypted(&all, password, sealed::ROUNDS)?)?;
        }
        Format::Csv => write_new(path, &table(&all)?)?,
    }
    let names: Vec<&str> = all.iter().map(|(i, _)| i.name.as_str()).collect();
    let detail = json!({ "by": "the person", "format": format.word() });
    // The file is written. A log that cannot be does not undo that.
    let _ = crate::audit::record(
        "export",
        &names.join(","),
        "written",
        &detail,
        &crate::scrub::Scrubbers::default(),
    );
    Ok(all.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::{self, twofa::Codes, Opened, Taken};
    use crate::item::Use;
    use crate::store::fake::Fake;
    use std::os::unix::fs::PermissionsExt as _;

    fn ring() -> Fake {
        let mut gh = Item::new("github", "GitHub \"work\", main");
        gh.username = "octo@example.com".into();
        gh.note = "for gh: rotates in March".into();
        gh.domains = vec!["github.com".into(), "ghe.example.com".into()];
        gh.programs = vec!["gh".into()];
        gh.uses = vec![Use::Run];
        gh.env = "GH_TOKEN".into();
        gh.confirm = false;
        gh.created = "2026-12-01T00:00:00Z".into();
        gh.expires = Some(crate::item::expires_in(50));
        let key = Item::new("deploy-key", "Deploy key");
        Fake::with(&[
            (gh, "p\"a,s: s\\w'ord=1"),
            (key, "-----BEGIN KEY-----\nab,\"cd\r\n-----END KEY-----\n"),
        ])
    }

    fn sorted(ring: &Fake) -> Vec<(String, Vec<u8>)> {
        let mut all: Vec<_> = ring
            .items
            .borrow()
            .iter()
            .map(|(i, v)| (serde_json::to_string(i).unwrap(), v.clone()))
            .collect();
        all.sort();
        all
    }

    #[test]
    fn what_is_exported_comes_back_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let from = ring();
        for word in ["encrypted", "csv"] {
            let path = dir.path().join(word);
            let format = Format::named(word, Some("made-up-pass")).unwrap();
            assert_eq!(export(&from, &path, &format, None).unwrap(), 2);
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
            let text = std::fs::read_to_string(&path).unwrap();
            assert_eq!(text.contains("BEGIN KEY"), word == "csv");
            let opened = import::open(&path, Some("made-up-pass")).unwrap();
            let Opened::Read(contents) = opened else {
                panic!("locked");
            };
            assert_eq!(contents.source.word(), "keep");
            assert!(contents.skipped.is_empty(), "{:?}", contents.skipped);
            let to = Fake::default();
            let job = import::Job {
                ids: None,
                taken: Taken::Skip,
                ask: false,
                codes: Codes::Leave,
            };
            let done = import::apply(&to, contents, &job).unwrap();
            assert_eq!((done.added, done.failed.len()), (2, 0));
            assert_eq!(sorted(&to), sorted(&from), "{word}");
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn the_table_is_one_bitwarden_reads() {
        let all = ring().all().unwrap();
        let text = String::from_utf8(table(&all).unwrap().to_vec()).unwrap();
        assert!(text.starts_with("folder,favorite,type,name,notes,fields,"));
        assert!(text.contains(",\"login\",\"GitHub \"\"work\"\", main\","));
        assert!(text.contains("\"https://github.com,https://ghe.example.com\""));
        // Its importer splits a field at the last colon and space.
        let field = about(&all[0].0).unwrap();
        assert!(!field.contains(": "), "{field}");
    }

    #[test]
    fn nothing_is_written_over_or_out_of_place() {
        let dir = tempfile::tempdir().unwrap();
        let ring = ring();
        let there = dir.path().join("there");
        std::fs::write(&there, "mine").unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(dir.path().join("nowhere"), &link).unwrap();
        for path in [&there, &link] {
            let done = export(&ring, path, &Format::Csv, None);
            assert!(matches!(done, Err(Error::Exists(_))), "{path:?}");
        }
        // As when it appears after the first look.
        assert!(matches!(write_new(&there, b"x"), Err(Error::Exists(_))));
        assert!(matches!(write_new(&link, b"x"), Err(Error::Exists(_))));
        assert_eq!(std::fs::read_to_string(&there).unwrap(), "mine");
        let relative = export(&ring, Path::new("out.csv"), &Format::Csv, None);
        assert!(matches!(relative, Err(Error::Relative)));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn only_the_named_items_are_written() {
        let dir = tempfile::tempdir().unwrap();
        let ring = ring();
        let path = dir.path().join("one.csv");
        let names = ["github".to_string()];
        assert_eq!(export(&ring, &path, &Format::Csv, Some(&names)).unwrap(), 1);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("octo@") && !text.contains("BEGIN KEY"));
        let missing = ["nope".to_string()];
        let other = dir.path().join("two.csv");
        let done = export(&ring, &other, &Format::Csv, Some(&missing));
        assert!(matches!(done, Err(Error::NoItem(_))));
        assert!(!other.exists());
    }

    #[test]
    fn a_short_password_or_another_format_is_refused() {
        for short in [Some("1234567"), Some(""), None] {
            let format = Format::named("encrypted", short);
            assert!(matches!(format, Err(Error::Password)));
        }
        let format = Format::named("pdf", None);
        assert!(matches!(format, Err(Error::Format(_))));
    }
}
