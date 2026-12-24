//! Reading what other password managers export, and saving it.
//!
//! | file                            | told by                                  |
//! |---------------------------------|------------------------------------------|
//! | 1Password `.1pux`               | a zip with `export.data` in it           |
//! | Bitwarden JSON, plain or sealed | JSON with `encrypted` and `items`/`data` |
//! | Bitwarden zip                   | a zip with `data.json` in it             |
//! | CSV of 1Password, Bitwarden and others | the names of its columns          |
//!
//! Each reader makes [`draft::Draft`]s, one per entry of the file, and
//! [`draft::finish`] turns those into [`Entry`]s, one per secret, with names
//! keep takes. Nothing about an entry that anyone is shown holds a value: what
//! an entry has besides a title, a username and sites is a secret, or is
//! counted as left out by its field's name.

mod apply;
mod bitwarden;
mod draft;
mod onepassword;
pub mod sealed;
mod table;
pub mod twofa;

pub use apply::{apply, check, Done, Failure, Job, Taken};
pub use bitwarden::KEEP_FIELD;

use crate::item::Item;
use crate::wipe::Parsed;
use serde_json::Value;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

/// The largest file read, and the most unpacked from one.
pub const MAX_FILE: u64 = 64 << 20;

/// The most entries taken from one file.
pub const MAX_ENTRIES: usize = 10_000;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("give the file's whole path, starting with /")]
    Relative,
    #[error("cannot read {0}: {1}")]
    Read(PathBuf, std::io::Error),
    #[error("{0} is not an ordinary file")]
    NotAFile(PathBuf),
    #[error("the file holds more than 64 MiB, which is more than keep reads")]
    TooLarge,
    #[error("the file has more than {MAX_ENTRIES} entries, which is more than keep reads")]
    TooMany,
    #[error(
        "keep does not know this file. It reads 1Password's .1pux and CSV, Bitwarden's JSON \
         and CSV, and any CSV with a password column and a name, website or username column"
    )]
    Unknown,
    #[error(
        "this Bitwarden export is locked to the account it came from, and only that account \
         can open it. Export again, and choose the password-protected kind"
    )]
    AccountOnly,
    #[error(
        "the file asks for more work on its password than Bitwarden's own apps ever do, \
         or for a kind keep does not know"
    )]
    Kdf,
    #[error("the file is damaged: {0}")]
    Damaged(&'static str),
    #[error("the file is protected: give its password")]
    Locked,
    #[error("that is not the file's password")]
    Wrong,
    #[error("the file has no entry {0}")]
    NoEntry(u64),
    #[error("taken is skip, rename or replace, not {0:?}")]
    Taken(String),
    #[error("the system has no randomness to give: {0}")]
    Random(String),
    #[error(transparent)]
    Store(#[from] crate::store::Error),
}

/// Where a file came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    OnePassword,
    Bitwarden,
    Keep,
    Csv,
}

impl Source {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::OnePassword => "1Password",
            Self::Bitwarden => "Bitwarden",
            Self::Keep => "keep",
            Self::Csv => "CSV",
        }
    }
}

/// What sort of secret an entry is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Password,
    Note,
    ApiKey,
    SshKey,
    Card,
    /// Any other field its owner hid.
    Secret,
    /// Only a two-factor code, which keep passes on and does not hold.
    Code,
}

impl Kind {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Note => "note",
            Self::ApiKey => "api-key",
            Self::SshKey => "ssh-key",
            Self::Card => "card",
            Self::Secret => "secret",
            Self::Code => "code",
        }
    }
}

/// One secret found in a file, ready to be saved.
pub struct Entry {
    pub item: Item,
    pub title: String,
    pub group: String,
    pub kind: Kind,
    pub value: Option<Zeroizing<String>>,
    /// The two-factor secret beside it, as the file had it.
    pub totp: Option<Zeroizing<String>>,
}

/// Something in the file that is not brought over, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub title: String,
    pub reason: String,
}

/// All that was found in a file.
pub struct Contents {
    pub source: Source,
    pub entries: Vec<Entry>,
    pub skipped: Vec<Skipped>,
}

/// A file, opened as far as it goes.
pub enum Opened {
    /// It needs a password. `wrong` says one was given and is not it.
    Locked {
        wrong: bool,
    },
    Read(Contents),
}

fn read_file(path: &Path) -> Result<Zeroizing<Vec<u8>>, Error> {
    use std::os::unix::fs::OpenOptionsExt as _;
    if !path.is_absolute() {
        return Err(Error::Relative);
    }
    let fail = |e| Error::Read(path.to_path_buf(), e);
    // Without waiting: a pipe with nobody at its other end would hold keep up.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::fcntl::OFlag::O_NONBLOCK.bits())
        .open(path)
        .map_err(fail)?;
    let about = file.metadata().map_err(fail)?;
    if !about.is_file() {
        return Err(Error::NotAFile(path.to_path_buf()));
    }
    read_bounded(file, about.len()).map_err(|e| e.unwrap_or_else(fail))
}

/// Either keep's own error, or the system's, for the caller to name.
enum Stopped {
    TooLarge,
    Io(std::io::Error),
}

impl Stopped {
    fn unwrap_or_else(self, name: impl FnOnce(std::io::Error) -> Error) -> Error {
        match self {
            Self::TooLarge => Error::TooLarge,
            Self::Io(e) => name(e),
        }
    }
}

/// Everything `from` has, up to [`MAX_FILE`], in a buffer made for the size it
/// says, so it does not grow and leave copies behind.
fn read_bounded(from: impl std::io::Read, says: u64) -> Result<Zeroizing<Vec<u8>>, Stopped> {
    if says > MAX_FILE {
        return Err(Stopped::TooLarge);
    }
    let size = usize::try_from(says).map_err(|_| Stopped::TooLarge)?;
    let mut bytes = Zeroizing::new(Vec::with_capacity(size.saturating_add(32)));
    from.take(MAX_FILE.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(Stopped::Io)?;
    if u64::try_from(bytes.len()).map_or(true, |n| n > MAX_FILE) {
        return Err(Stopped::TooLarge);
    }
    Ok(bytes)
}

/// Open the export at `path`, with `password` when it was given.
///
/// # Errors
///
/// When the file cannot be read, is not one keep knows, or is damaged.
pub fn open(path: &Path, password: Option<&str>) -> Result<Opened, Error> {
    let bytes = read_file(path)?;
    if bytes.starts_with(b"PK\x03\x04") {
        return from_zip(&bytes);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| Error::Unknown)?;
    let text = text.trim_start_matches('\u{feff}');
    if text.trim_start().starts_with('{') {
        let doc = Parsed::read(text.as_bytes()).map_err(|_| Error::Unknown)?;
        return from_json(&doc.0, password);
    }
    table::read(text).map(Opened::Read)
}

fn from_zip(bytes: &[u8]) -> Result<Opened, Error> {
    let cursor = std::io::Cursor::new(bytes);
    let mut zip = zip::ZipArchive::new(cursor).map_err(|_| Error::Damaged("the zip"))?;
    for name in ["export.data", "data.json"] {
        let file = match zip.by_name(name) {
            Ok(file) => file,
            Err(zip::result::ZipError::FileNotFound) => continue,
            Err(_) => return Err(Error::Damaged("the zip")),
        };
        let says = file.size();
        let inside = read_bounded(file, says)
            .map_err(|e| e.unwrap_or_else(|_| Error::Damaged("the zip")))?;
        let doc = Parsed::read(&inside).map_err(|_| Error::Damaged("its contents"))?;
        return if name == "export.data" {
            onepassword::read(&doc.0).map(Opened::Read)
        } else {
            from_json(&doc.0, None)
        };
    }
    Err(Error::Unknown)
}

fn from_json(doc: &Value, password: Option<&str>) -> Result<Opened, Error> {
    if sealed::is_sealed(doc) {
        let given = password.unwrap_or("");
        return match sealed::open(doc, given)? {
            Some(inside) => bitwarden::read(&inside.0).map(Opened::Read),
            None => Ok(Opened::Locked {
                wrong: !given.is_empty(),
            }),
        };
    }
    if doc.get("encrypted").and_then(Value::as_bool) == Some(true) {
        return Err(Error::AccountOnly);
    }
    bitwarden::read(doc).map(Opened::Read)
}

/// The text at `key`, or nothing.
fn text<'a>(of: &'a Value, key: &str) -> &'a str {
    of.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The list at `key`, or an empty one.
fn list<'a>(of: &'a Value, key: &str) -> &'a [Value] {
    of.get(key).and_then(Value::as_array).map_or(&[], |l| l)
}

fn kept(value: &str) -> Zeroizing<String> {
    Zeroizing::new(value.to_string())
}

#[cfg(test)]
mod tests;
