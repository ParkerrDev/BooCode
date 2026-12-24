//! The person's command line, as values: flags read into an item, and the
//! words shown about one. Printing is main.rs's.

use crate::import::{twofa::Codes, Contents, Done, Error as ImportError, Job, Taken};
use crate::item::{self, Item};
use crate::settings::Settings;
use serde_json::{json, Value};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("{0} needs a value")]
    Missing(String),
    #[error("unknown flag {0}")]
    Unknown(String),
    #[error("{0:?} is not a number of hours")]
    Hours(String),
    #[error("--taken is skip, rename or replace, not {0:?}")]
    Taken(String),
    #[error(transparent)]
    Item(#[from] item::Error),
}

/// How `keep import-file` is to go, from `--taken`, `--trusted` and `--twofa`.
///
/// # Errors
///
/// On a flag it does not have, or one missing its value.
pub fn import_job(flags: &[String]) -> Result<Job, Error> {
    let mut job = Job {
        ids: None,
        taken: Taken::Skip,
        ask: true,
        codes: Codes::Leave,
    };
    let mut rest = flags.iter();
    // Each pass takes at least one flag, so this ends with the flags.
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "--trusted" => job.ask = false,
            "--twofa" => job.codes = Codes::wanted(true),
            "--taken" => {
                let word = rest.next().ok_or_else(|| Error::Missing(flag.clone()))?;
                job.taken =
                    Taken::named(word).map_err(|_: ImportError| Error::Taken(word.clone()))?;
            }
            other => return Err(Error::Unknown(other.to_string())),
        }
    }
    Ok(job)
}

/// The lines that say what an export holds, without any value.
#[must_use]
pub fn found(contents: &Contents, states: &[&str]) -> Vec<String> {
    let mut lines = vec![format!("From {}:", contents.source.word())];
    for (entry, state) in contents.entries.iter().zip(states) {
        let more = match *state {
            "same" => "  (saved already)",
            "taken" => "  (this name holds another value)",
            _ => "",
        };
        let code = if entry.totp.is_some() {
            "  (with a two-factor code)"
        } else {
            ""
        };
        let kind = entry.kind.word();
        lines.push(format!(
            "  {}  {}  {kind}{more}{code}",
            entry.item.name, entry.title
        ));
    }
    if !contents.skipped.is_empty() {
        lines.push("Left out:".into());
    }
    for skipped in &contents.skipped {
        lines.push(format!("  {}: {}", skipped.title, skipped.reason));
    }
    lines
}

/// The lines that say how an import went.
#[must_use]
pub fn imported(done: &Done) -> Vec<String> {
    let mut lines = vec![format!(
        "{} added, {} replaced, {} left as they were, {} two-factor codes given to twofa",
        done.added, done.replaced, done.kept, done.totp
    )];
    for failed in &done.failed {
        lines.push(format!("  {}: {}", failed.title, failed.reason));
    }
    lines
}

/// One setting from the command line, as [`crate::settings::change`] takes it.
/// `value` is a switch or a number, or a word for it to refuse.
#[must_use]
pub fn setting(name: &str, value: &str) -> Value {
    let value = match value {
        "true" | "on" | "yes" => json!(true),
        "false" | "off" | "no" => json!(false),
        other => other
            .parse::<u64>()
            .map_or_else(|_| json!(other), |n| json!(n)),
    };
    json!({ name: value })
}

/// The lines that show every setting.
#[must_use]
pub fn settings(now: &Settings) -> Vec<String> {
    let value = json!(now);
    let known = [
        ("ask_each_use", "new secrets ask you before every use"),
        (
            "agent_hours",
            "hours a secret an agent asks for lives, 0 for good",
        ),
        (
            "clipboard_seconds",
            "seconds a copied value stays on the clipboard",
        ),
        (
            "request_minutes",
            "minutes an agent's request waits for you",
        ),
        (
            "agents_generate",
            "agents make and save passwords without asking",
        ),
        ("agents_forget", "agents may ask you to delete a secret"),
        ("agents_list_usernames", "agents see usernames"),
    ];
    known
        .iter()
        .map(|(name, says)| {
            let value = value.get(*name).map(Value::to_string).unwrap_or_default();
            format!("{name:<22} {value:<6} {says}")
        })
        .collect()
}

fn split(list: &str) -> Vec<String> {
    list.split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Apply `--label`, `--username`, `--note`, `--domains`, `--programs`,
/// `--env`, `--uses`, `--hours`, `--ask` and `--trusted` to `item`.
///
/// # Errors
///
/// On a flag keep does not know, one missing its value, or a result that is
/// not a valid item.
pub fn apply(item: &mut Item, flags: &[String]) -> Result<(), Error> {
    let mut rest = flags.iter();
    // Each pass takes at least one flag, so this ends with the flags.
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "--ask" => item.confirm = true,
            "--trusted" => item.confirm = false,
            "--hours" => {
                let value = rest.next().ok_or_else(|| Error::Missing(flag.clone()))?;
                let hours: u64 = value.parse().map_err(|_| Error::Hours(value.clone()))?;
                item.expires = (hours > 0).then(|| item::expires_in(hours));
            }
            "--label" | "--username" | "--note" | "--domains" | "--programs" | "--env"
            | "--uses" => {
                let value = rest.next().ok_or_else(|| Error::Missing(flag.clone()))?;
                set(item, flag, value)?;
            }
            other => return Err(Error::Unknown(other.to_string())),
        }
    }
    item.check()?;
    Ok(())
}

fn set(item: &mut Item, flag: &str, value: &str) -> Result<(), Error> {
    match flag {
        "--label" => item.label = item::one_line(value),
        "--username" => item.username = value.trim().to_string(),
        "--note" => item.note = item::one_line(value),
        "--domains" => item.domains = split(value),
        "--programs" => item.programs = split(value),
        "--env" => item.env = value.trim().to_string(),
        "--uses" => item.uses = item::parse_uses(&split(value))?,
        other => return Err(Error::Unknown(other.to_string())),
    }
    Ok(())
}

/// The lines that describe `item` to the person.
#[must_use]
pub fn describe(item: &Item) -> Vec<String> {
    let uses: Vec<&str> = item.uses.iter().map(|u| u.word()).collect();
    let or_none = |v: &[String]| {
        if v.is_empty() {
            "(any)".to_string()
        } else {
            v.join(", ")
        }
    };
    let mut lines = vec![
        format!("{}  {}", item.name, item.label),
        format!("  uses       {}", uses.join(", ")),
        format!(
            "  asks       {}",
            if item.confirm {
                "before every use"
            } else {
                "never (trusted)"
            }
        ),
        format!("  variable   {}", item.env),
        format!("  programs   {}", or_none(&item.programs)),
        format!(
            "  domains    {}",
            if item.domains.is_empty() {
                "(never filled)".into()
            } else {
                item.domains.join(", ")
            }
        ),
    ];
    if let Some(end) = item.expires {
        let left = end.saturating_sub(item::seconds_now()).div_ceil(3600);
        lines.push(format!("  temporary  gone in {left} hours"));
    }
    if !item.username.is_empty() {
        lines.push(format!("  username   {}", item.username));
    }
    if !item.note.is_empty() {
        lines.push(format!("  note       {}", item.note));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Use;

    fn flags(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    #[test]
    fn flags_change_an_item() {
        let mut item = Item::new("gh", "x");
        apply(
            &mut item,
            &flags(&[
                "--trusted",
                "--programs",
                "gh, git",
                "--uses",
                "run",
                "--note",
                "a\nb",
            ]),
        )
        .unwrap();
        assert!(!item.confirm);
        assert_eq!(item.programs, ["gh", "git"]);
        assert_eq!(item.uses, [Use::Run]);
        assert_eq!(item.note, "a b");
    }

    #[test]
    fn import_flags_are_cautious_until_told() {
        let job = import_job(&[]).unwrap();
        assert!(job.ask && job.taken == Taken::Skip && job.codes == Codes::Leave);
        let job = import_job(&flags(&["--taken", "rename", "--trusted"])).unwrap();
        assert!(!job.ask && job.taken == Taken::Rename);
        for bad in [&["--taken"][..], &["--taken", "burn"], &["--nope"]] {
            assert!(import_job(&flags(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn every_setting_is_shown_and_set_by_name() {
        let shown = settings(&Settings::default());
        let all = json!(Settings::default());
        for name in all.as_object().unwrap().keys() {
            assert!(shown.iter().any(|l| l.starts_with(name.as_str())), "{name}");
        }
        assert_eq!(shown.len(), all.as_object().unwrap().len());
        assert_eq!(setting("a", "on"), json!({ "a": true }));
        assert_eq!(setting("a", "45"), json!({ "a": 45 }));
        assert!(Settings::default()
            .changed(&setting("agent_hours", "x"))
            .is_err());
    }

    #[test]
    fn bad_flags_are_named() {
        let mut item = Item::new("gh", "x");
        assert_eq!(
            apply(&mut item, &flags(&["--nope"])),
            Err(Error::Unknown("--nope".into()))
        );
        assert_eq!(
            apply(&mut item, &flags(&["--label"])),
            Err(Error::Missing("--label".into()))
        );
    }
}
