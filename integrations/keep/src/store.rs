//! The login keyring, through `secret-tool`.
//!
//! A value only ever crosses to `secret-tool` on its standard input or comes
//! back on its standard output, never on a command line. Every buffer that
//! held a value is wiped once read.

use crate::item::{Item, SERVICE};
use boocode_sudo::secret::Secret;
use boocode_sudo::util::run_capture;
use zeroize::Zeroizing;

/// Why the keyring could not be used.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("secret-tool is not installed (package: libsecret)")]
    NotInstalled,
    #[error("cannot run secret-tool: {0}")]
    Spawn(std::io::Error),
    #[error("the keyring refused: {0}")]
    Refused(String),
    #[error("the value has a line break in it, and it has to be one line")]
    Newline,
    #[error("the value is empty")]
    Empty,
    #[error("the value has a zero byte in it, which no command or form takes")]
    Zero,
    #[error(transparent)]
    Secret(#[from] boocode_sudo::secret::Error),
}

/// Somewhere items are kept. The tests use a fake.
pub trait Keyring {
    /// Save `secret` under `item`, replacing any item of the same name.
    ///
    /// # Errors
    ///
    /// When the keyring cannot be reached or refuses.
    fn save(&self, item: &Item, secret: &Secret) -> Result<(), Error>;
    /// Every item and its value.
    ///
    /// # Errors
    ///
    /// When the keyring cannot be reached or refuses.
    fn all(&self) -> Result<Vec<(Item, Secret)>, Error>;
    /// Remove the item called `name`. Removing one that is not there is fine.
    ///
    /// # Errors
    ///
    /// When the keyring cannot be reached or refuses.
    fn forget(&self, name: &str) -> Result<(), Error>;

    /// As [`Keyring::save`], for a caller that has read the keyring: `old` is
    /// what is saved under the same name, if anything is. Saving hundreds of
    /// items would otherwise read all of them again for each.
    ///
    /// # Errors
    ///
    /// As [`Keyring::save`].
    fn put(
        &self,
        item: &Item,
        secret: &Secret,
        _old: Option<&(Item, Secret)>,
    ) -> Result<(), Error> {
        self.save(item, secret)
    }

    /// The item called `name` and its value.
    ///
    /// # Errors
    ///
    /// As [`Keyring::all`].
    fn load(&self, name: &str) -> Result<Option<(Item, Secret)>, Error> {
        Ok(self.all()?.into_iter().find(|(item, _)| item.name == name))
    }

    /// Every item, without values.
    ///
    /// # Errors
    ///
    /// As [`Keyring::all`].
    fn list(&self) -> Result<Vec<Item>, Error> {
        Ok(self.all()?.into_iter().map(|(item, _)| item).collect())
    }
}

/// The login keyring, as `secret-tool` reaches it.
pub struct SecretTool;

fn tool() -> Result<String, Error> {
    boocode_sudo::util::which("secret-tool").ok_or(Error::NotInstalled)
}

fn stderr_of(out: &boocode_sudo::util::Output) -> String {
    String::from_utf8_lossy(&out.stderr).trim().to_string()
}

impl Keyring for SecretTool {
    fn save(&self, item: &Item, secret: &Secret) -> Result<(), Error> {
        check_held(secret.expose())?;
        let old = self.load(&item.name)?;
        self.put(item, secret, old.as_ref())
    }

    fn put(&self, item: &Item, secret: &Secret, old: Option<&(Item, Secret)>) -> Result<(), Error> {
        check_held(secret.expose())?;
        let Some((old_item, old_secret)) = old else {
            return store_one(item, secret);
        };
        // An item with other attributes would be stored beside the old one,
        // so the old one goes first, and comes back if the new one is refused.
        self.forget(&item.name)?;
        let stored = store_one(item, secret);
        if stored.is_err() {
            // The first failure is the one worth reporting.
            let _ = store_one(old_item, old_secret);
        }
        stored
    }

    fn all(&self) -> Result<Vec<(Item, Secret)>, Error> {
        let bin = tool()?;
        let args = ["search", "--all", "--unlock", "service", SERVICE];
        let mut out = run_capture(&bin, &args, None).map_err(Error::Spawn)?;
        let listing = Zeroizing::new(std::mem::take(&mut out.stdout));
        // Exit 1 with nothing to say is "no items".
        if out.status != 0 && !out.stderr.is_empty() {
            return Err(Error::Refused(stderr_of(&out)));
        }
        // secret-tool writes each item's path, label and value to stdout, and
        // its attributes to stderr.
        let found = parse_search(&listing, &String::from_utf8_lossy(&out.stderr))?;
        let now = crate::item::seconds_now();
        let (over, kept): (Vec<_>, Vec<_>) = found.into_iter().partition(|(i, _)| i.is_over(now));
        for (item, _) in over {
            // One that cannot be removed now is over all the same.
            let _ = self.forget(&item.name);
        }
        Ok(kept)
    }

    fn forget(&self, name: &str) -> Result<(), Error> {
        let bin = tool()?;
        let args = ["clear", "service", SERVICE, "name", name];
        let out = run_capture(&bin, &args, None).map_err(Error::Spawn)?;
        if out.status != 0 && !out.stderr.is_empty() {
            return Err(Error::Refused(stderr_of(&out)));
        }
        Ok(())
    }
}

fn store_one(item: &Item, secret: &Secret) -> Result<(), Error> {
    let bin = tool()?;
    let label = format!("keep: {}", item.name);
    let mut args: Vec<String> = vec!["store".into(), "--label".into(), label];
    for (key, value) in item.attributes() {
        args.push(key.to_string());
        args.push(value);
    }
    let lines = escaped(secret.expose());
    if lines.is_some() {
        args.extend([FORM.to_string(), ESCAPED.to_string()]);
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let value = lines.as_ref().map_or(secret.expose(), |l| l.as_slice());
    let out = run_capture(&bin, &refs, Some(value)).map_err(Error::Spawn)?;
    if out.status != 0 {
        return Err(Error::Refused(stderr_of(&out)));
    }
    Ok(())
}

/// The attribute that says how a value is written, and the one way besides
/// plainly: `secret-tool` lists one value a line, so a value of several lines
/// has its line breaks written as `\n` and `\r`, and `\` as `\\`.
const FORM: &str = "form";
const ESCAPED: &str = "escaped";

fn is_break(byte: u8) -> bool {
    byte == b'\n' || byte == b'\r'
}

/// Has `value` more than one line, or a line break at its end?
#[must_use]
pub fn has_lines(value: &str) -> bool {
    value.bytes().any(is_break)
}

/// A value of several lines, on one. `None` when it has only one.
fn escaped(value: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    if !value.iter().copied().any(is_break) {
        return None;
    }
    let mut out = Zeroizing::new(Vec::with_capacity(value.len().saturating_mul(2)));
    for byte in value {
        match byte {
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\\' => out.extend_from_slice(b"\\\\"),
            other => out.push(*other),
        }
    }
    Some(out)
}

/// The value [`escaped`] was given.
fn unescaped(line: &[u8]) -> Zeroizing<Vec<u8>> {
    let mut out = Zeroizing::new(Vec::with_capacity(line.len()));
    let mut bytes = line.iter().copied();
    while let Some(byte) = bytes.next() {
        out.push(match byte {
            b'\\' => match bytes.next() {
                Some(b'n') => b'\n',
                Some(b'r') => b'\r',
                Some(other) => other,
                None => b'\\',
            },
            plain => plain,
        });
    }
    out
}

/// A value typed by hand or made to be typed: one line, not empty.
///
/// # Errors
///
/// Says which it is not.
pub fn check_value(value: &[u8]) -> Result<(), Error> {
    if value.iter().copied().any(is_break) {
        return Err(Error::Newline);
    }
    check_held(value)
}

/// A value keep will hold. Notes and keys brought over from another password
/// manager have several lines.
///
/// # Errors
///
/// Says what is wrong with it.
pub fn check_held(value: &[u8]) -> Result<(), Error> {
    if value.is_empty() {
        return Err(Error::Empty);
    }
    if value.contains(&0) {
        return Err(Error::Zero);
    }
    Ok(())
}

/// One item's lines from standard output: its label and value.
struct Shown {
    label: String,
    secret: Option<Zeroizing<Vec<u8>>>,
}

fn read_shown(listing: &[u8]) -> Vec<Shown> {
    let mut shown: Vec<Shown> = Vec::new();
    for line in listing.split(|b| *b == b'\n') {
        if line.starts_with(b"[") {
            shown.push(Shown {
                label: String::new(),
                secret: None,
            });
        } else if let Some(last) = shown.last_mut() {
            if let Some(value) = line.strip_prefix(b"secret = ") {
                last.secret = Some(Zeroizing::new(value.to_vec()));
            } else if let Some(label) = line.strip_prefix(b"label = ") {
                last.label = String::from_utf8_lossy(label).into_owned();
            }
        }
    }
    shown
}

/// The attribute lines from standard error, one group per item. Items have
/// no header there, so a group ends where a key comes round again.
fn read_attributes(text: &str) -> Vec<Vec<(String, String)>> {
    let mut groups: Vec<Vec<(String, String)>> = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("attribute.") else {
            continue;
        };
        let (key, value) = rest
            .split_once(" = ")
            .or_else(|| rest.strip_suffix(" =").map(|k| (k, "")))
            .unwrap_or((rest, ""));
        let repeat = groups
            .last()
            .is_none_or(|g| g.iter().any(|(k, _)| k == key));
        if repeat {
            groups.push(Vec::new());
        }
        if let Some(group) = groups.last_mut() {
            group.push((key.to_string(), value.to_string()));
        }
    }
    groups
}

/// Pair each item's value with its attributes, in the order secret-tool
/// gave them, keeping a pair only when the label agrees with the name.
fn parse_search(listing: &[u8], attributes: &str) -> Result<Vec<(Item, Secret)>, Error> {
    let mut found = Vec::new();
    for (shown, group) in read_shown(listing)
        .into_iter()
        .zip(read_attributes(attributes))
    {
        let get = |key: &str| group.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
        let (Some(item), Some(secret)) = (Item::from_attributes(&get), shown.secret) else {
            continue;
        };
        if shown.label != format!("keep: {}", item.name) {
            continue;
        }
        let secret = if get(FORM).as_deref() == Some(ESCAPED) {
            unescaped(&secret)
        } else {
            secret
        };
        let mut bytes = secret.to_vec();
        found.push((item, Secret::new(&mut bytes)?));
    }
    Ok(found)
}

#[cfg(test)]
pub mod fake {
    //! A keyring in memory.
    use super::{check_held, Error, Item, Keyring, Secret};
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct Fake {
        pub items: RefCell<Vec<(Item, Vec<u8>)>>,
    }

    impl Fake {
        #[must_use]
        pub fn with(items: &[(Item, &str)]) -> Self {
            let fake = Self::default();
            for (item, value) in items {
                fake.items
                    .borrow_mut()
                    .push((item.clone(), value.as_bytes().to_vec()));
            }
            fake
        }
    }

    impl Keyring for Fake {
        fn save(&self, item: &Item, secret: &Secret) -> Result<(), Error> {
            check_held(secret.expose())?;
            self.forget(&item.name)?;
            self.items
                .borrow_mut()
                .push((item.clone(), secret.expose().to_vec()));
            Ok(())
        }
        fn all(&self) -> Result<Vec<(Item, Secret)>, Error> {
            let mut out = Vec::new();
            for (item, value) in self.items.borrow().iter() {
                out.push((item.clone(), Secret::new(&mut value.clone())?));
            }
            Ok(out)
        }
        fn forget(&self, name: &str) -> Result<(), Error> {
            self.items.borrow_mut().retain(|(i, _)| i.name != name);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_output_is_paired_item_by_item() {
        let stdout = b"[/59]\nlabel = keep: gh\nsecret = s3cret-value\ncreated = x\n\
[/60]\nlabel = keep: db\nsecret = db-value-1\n[/61]\nlabel = keep: mislabelled\nsecret = nope\n";
        let stderr =
            "attribute.name = gh\nattribute.service = dev.keep.secret\nattribute.note = a = b\n\
attribute.username = \nattribute.service = dev.keep.secret\nattribute.name = db\n\
attribute.name = other\nattribute.service = dev.keep.secret\n";
        let found = parse_search(stdout, stderr).unwrap();
        let names: Vec<&str> = found.iter().map(|(i, _)| i.name.as_str()).collect();
        assert_eq!(names, ["gh", "db"]);
        assert_eq!(found[0].0.note, "a = b");
        assert_eq!(found[0].1.expose(), b"s3cret-value");
        assert_eq!(found[1].1.expose(), b"db-value-1");
    }

    #[test]
    fn a_value_of_several_lines_is_kept_on_one() {
        let key = b"-----BEGIN-----\nab\\nc\r\n-----END-----\n";
        let line = escaped(key).unwrap();
        assert!(!line.iter().copied().any(is_break));
        assert_eq!(unescaped(&line).as_slice(), key);
        assert!(escaped(b"a\\nb").is_none(), "one line stays as it is");
        let mut stdout = b"[/1]\nlabel = keep: k\nsecret = ".to_vec();
        stdout.extend_from_slice(&line);
        stdout.push(b'\n');
        let stderr = "attribute.name = k\nattribute.service = dev.keep.secret\n\
attribute.form = escaped\n";
        let found = parse_search(&stdout, stderr).unwrap();
        assert_eq!(found[0].1.expose(), key);
        assert!(check_held(key).is_ok());
        assert!(matches!(check_held(b"a\0b"), Err(Error::Zero)));
    }

    #[test]
    fn values_are_one_line() {
        assert!(check_value(b"ok").is_ok());
        assert!(matches!(check_value(b""), Err(Error::Empty)));
        assert!(matches!(check_value(b"a\nb"), Err(Error::Newline)));
    }
}
