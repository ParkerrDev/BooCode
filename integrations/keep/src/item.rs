//! What is known about a saved secret, apart from the secret itself.
//!
//! An item's description lives beside its value in the login keyring, as the
//! item's attributes. The keyring is the only record: there is no index file
//! an agent could edit to widen what a secret may be used for.

use serde::{Deserialize, Serialize};

/// The keyring attribute that marks an item as keep's.
pub const SERVICE: &str = "dev.keep.secret";

/// The longest label or username accepted.
const MAX_FIELD: usize = 512;

/// The longest note accepted.
pub const MAX_NOTE: usize = 2000;

/// What may be done with a secret. An agent can only do what its item lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Use {
    /// Given to a command as an environment variable or a file.
    Run,
    /// Typed into a command's password prompt.
    Type,
    /// Typed into a field of a web page.
    Fill,
}

impl Use {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Type => "type",
            Self::Fill => "fill",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "run" => Some(Self::Run),
            "type" => Some(Self::Type),
            "fill" => Some(Self::Fill),
            _ => None,
        }
    }
}

/// Why a description of an item was refused.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error(
        "{0:?} is not a name: use 1 to 64 lowercase letters, digits, dots, dashes \
         or underscores, starting with a letter or digit"
    )]
    Name(String),
    #[error("{0:?} is not an environment variable name")]
    Env(String),
    #[error("{0:?} is not a domain")]
    Domain(String),
    #[error("{0:?} is not a program name")]
    Program(String),
    #[error("{0} is longer than {1} characters")]
    TooLong(&'static str, usize),
    #[error("the {0} has a line break or another control character in it")]
    Control(&'static str),
    #[error("{0:?} is not a use: say run, type or fill")]
    Use(String),
}

/// One saved secret, described.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    /// What it is for, in the person's words: shown when an agent asks to use it.
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub username: String,
    /// Context an agent or the person attached: where it is used, when it
    /// rotates, what it unlocks. Never the secret.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The sites it may be filled into, and any subdomain of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub domains: Vec<String>,
    /// The environment variable `keep_run` puts it in.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub env: String,
    pub uses: Vec<Use>,
    /// When not empty, the only programs it may be given to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub programs: Vec<String>,
    /// Ask the person before every use.
    pub confirm: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub created: String,
    /// When a temporary secret ends, in seconds since 1970. None keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<u64>,
}

impl Item {
    /// A new item with the defaults: every use, asked each time.
    #[must_use]
    pub fn new(name: &str, label: &str) -> Self {
        Self {
            name: name.to_string(),
            label: label.to_string(),
            username: String::new(),
            note: String::new(),
            domains: Vec::new(),
            env: default_env(name),
            uses: vec![Use::Run, Use::Type, Use::Fill],
            programs: Vec::new(),
            confirm: true,
            created: String::new(),
            expires: None,
        }
    }

    /// Has a temporary secret had its time?
    #[must_use]
    pub fn is_over(&self, now: u64) -> bool {
        self.expires.is_some_and(|end| end <= now)
    }

    #[must_use]
    pub fn allows(&self, wanted: Use) -> bool {
        self.uses.contains(&wanted)
    }

    /// Check every field, so nothing odd reaches the keyring or a command.
    ///
    /// # Errors
    ///
    /// Names the first field that is not acceptable.
    pub fn check(&self) -> Result<(), Error> {
        check_name(&self.name)?;
        for (what, text) in [("label", &self.label), ("username", &self.username)] {
            if text.chars().count() > MAX_FIELD {
                return Err(Error::TooLong(what, MAX_FIELD));
            }
        }
        if self.note.chars().count() > MAX_NOTE {
            return Err(Error::TooLong("note", MAX_NOTE));
        }
        for (what, text) in [
            ("label", &self.label),
            ("username", &self.username),
            ("note", &self.note),
        ] {
            if text.chars().any(char::is_control) {
                return Err(Error::Control(what));
            }
        }
        if !self.env.is_empty() && !is_env_name(&self.env) {
            return Err(Error::Env(self.env.clone()));
        }
        if let Some(bad) = self.domains.iter().find(|d| !is_domain(d)) {
            return Err(Error::Domain(bad.clone()));
        }
        if let Some(bad) = self.programs.iter().find(|p| !is_program(p)) {
            return Err(Error::Program(bad.clone()));
        }
        Ok(())
    }

    /// The keyring attributes that describe it, as name and value pairs.
    #[must_use]
    pub fn attributes(&self) -> Vec<(&'static str, String)> {
        let uses: Vec<&str> = self.uses.iter().map(|u| u.word()).collect();
        let mut pairs = vec![
            ("service", SERVICE.to_string()),
            ("name", self.name.clone()),
            ("label", self.label.clone()),
            ("username", self.username.clone()),
            ("note", self.note.clone()),
            ("domains", self.domains.join(",")),
            ("env", self.env.clone()),
            ("uses", uses.join(",")),
            ("programs", self.programs.join(",")),
            (
                "confirm",
                if self.confirm { "ask" } else { "trusted" }.into(),
            ),
            ("created", self.created.clone()),
        ];
        if let Some(end) = self.expires {
            pairs.push(("expires", end.to_string()));
        }
        pairs
    }

    /// Read an item back from its attributes. `None` when it is not keep's.
    #[must_use]
    pub fn from_attributes(get: &dyn Fn(&str) -> Option<String>) -> Option<Self> {
        if get("service").as_deref() != Some(SERVICE) {
            return None;
        }
        let name = get("name").filter(|n| check_name(n).is_ok())?;
        let field = |key: &str| get(key).unwrap_or_default();
        Some(Self {
            label: field("label"),
            username: field("username"),
            note: field("note"),
            domains: list(&field("domains")),
            env: field("env"),
            uses: list(&field("uses"))
                .iter()
                .filter_map(|u| Use::parse(u))
                .collect(),
            programs: list(&field("programs")),
            // Anything but the word for trusted asks: an unreadable item is
            // treated as the cautious kind.
            confirm: field("confirm") != "trusted",
            created: field("created"),
            expires: field("expires").parse().ok(),
            name,
        })
    }

    /// Does `host` belong to one of the item's domains?
    #[must_use]
    pub fn covers_host(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        self.domains.iter().any(|domain| {
            host == *domain
                || host
                    .strip_suffix(domain.as_str())
                    .is_some_and(|rest| rest.ends_with('.'))
        })
    }
}

/// Now, in seconds since 1970.
#[must_use]
pub fn seconds_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The end of something that lives `hours` from now.
#[must_use]
pub fn expires_in(hours: u64) -> u64 {
    seconds_now().saturating_add(hours.saturating_mul(3600))
}

/// Put text on one line: a note written with line breaks keeps its words.
#[must_use]
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Parse the words of a list given as one string (`run,fill`).
///
/// # Errors
///
/// Names a word that is not a use.
pub fn parse_uses(words: &[String]) -> Result<Vec<Use>, Error> {
    words
        .iter()
        .map(|w| Use::parse(w.trim()).ok_or_else(|| Error::Use(w.clone())))
        .collect()
}

fn list(joined: &str) -> Vec<String> {
    joined
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// The environment variable a name gets when none is given: `github-token`
/// becomes `GITHUB_TOKEN`.
#[must_use]
pub fn default_env(name: &str) -> String {
    let upper: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if upper.starts_with(|c: char| c.is_ascii_digit()) {
        format!("KEEP_{upper}")
    } else {
        upper
    }
}

/// # Errors
///
/// When `name` is not a name keep accepts.
pub fn check_name(name: &str) -> Result<(), Error> {
    let ok = (1..=64).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c));
    if ok {
        Ok(())
    } else {
        Err(Error::Name(name.to_string()))
    }
}

fn is_env_name(name: &str) -> bool {
    (1..=128).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(crate) fn is_domain(domain: &str) -> bool {
    (1..=253).contains(&domain.len())
        && domain.contains('.')
        && domain.split('.').all(|label| {
            !label.is_empty()
                && label
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

fn is_program(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn an_item_survives_the_trip_through_its_attributes() {
        let mut item = Item::new("github-token", "GitHub token for gh");
        item.domains = vec!["github.com".into()];
        item.programs = vec!["gh".into(), "git".into()];
        item.confirm = false;
        item.uses = vec![Use::Run];
        item.note = "for the release workflow, rotates in March".into();
        let map: HashMap<&str, String> = item.attributes().into_iter().collect();
        let back = Item::from_attributes(&|k| map.get(k).cloned()).unwrap();
        assert_eq!(back, item);
    }

    #[test]
    fn someone_elses_keyring_item_is_not_read_as_ours() {
        let map: HashMap<&str, String> = [
            ("service", "dev.elevate.credential".to_string()),
            ("name", "x".into()),
        ]
        .into();
        assert!(Item::from_attributes(&|k| map.get(k).cloned()).is_none());
    }

    #[test]
    fn an_unreadable_confirm_asks() {
        let map: HashMap<&str, String> = [
            ("service", SERVICE.to_string()),
            ("name", "x".into()),
            ("confirm", "yes?".into()),
        ]
        .into();
        assert!(
            Item::from_attributes(&|k| map.get(k).cloned())
                .unwrap()
                .confirm
        );
    }

    #[test]
    fn names_are_plain() {
        assert!(check_name("github-token").is_ok());
        assert!(check_name("db.prod_2").is_ok());
        for bad in ["", "Upper", "-lead", "has space", "a;b", &"x".repeat(65)] {
            assert!(check_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_domain_covers_itself_and_its_subdomains_only() {
        let mut item = Item::new("gh", "x");
        item.domains = vec!["github.com".into()];
        assert!(item.covers_host("github.com"));
        assert!(item.covers_host("gist.github.com"));
        assert!(item.covers_host("GitHub.com."));
        assert!(!item.covers_host("evilgithub.com"));
        assert!(!item.covers_host("github.com.evil.io"));
    }

    #[test]
    fn the_default_variable_is_the_name_in_capitals() {
        assert_eq!(default_env("github-token"), "GITHUB_TOKEN");
        assert_eq!(default_env("1pass"), "KEEP_1PASS");
    }

    #[test]
    fn odd_fields_are_refused() {
        let mut item = Item::new("ok", "x");
        item.env = "BAD-NAME".into();
        assert_eq!(item.check(), Err(Error::Env("BAD-NAME".into())));
        let mut item = Item::new("ok", "x");
        item.domains = vec!["no spaces.com x".into()];
        assert!(matches!(item.check(), Err(Error::Domain(_))));
        let mut item = Item::new("ok", "x");
        item.programs = vec!["/bin/sh".into()];
        assert!(matches!(item.check(), Err(Error::Program(_))));
    }
}
