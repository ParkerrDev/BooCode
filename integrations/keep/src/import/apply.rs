//! What an import would do, and doing it.

use super::draft::{fit, Names};
use super::twofa::{Adder, Codes};
use super::{Contents, Entry, Error};
use crate::item::{self, Item};
use crate::scrub::Scrubbers;
use crate::store::Keyring;
use crate::{audit, exposure};
use boocode_sudo::secret::Secret;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use zeroize::Zeroizing;

/// What to do with an entry whose name holds another value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Taken {
    /// Leave what is saved.
    #[default]
    Skip,
    /// Save it beside, under another name.
    Rename,
    /// Put the new value in place of the saved one.
    Replace,
}

impl Taken {
    /// # Errors
    ///
    /// When `word` is not one of the three. Nothing is the first.
    pub fn named(word: &str) -> Result<Self, Error> {
        match word {
            "" | "skip" => Ok(Self::Skip),
            "rename" => Ok(Self::Rename),
            "replace" => Ok(Self::Replace),
            other => Err(Error::Taken(other.into())),
        }
    }
}

/// How an import is to be done.
pub struct Job {
    /// The entries wanted, by their place in the file. None is all.
    pub ids: Option<Vec<u64>>,
    pub taken: Taken,
    /// Every entry asks the person before each use. When not, what keep wrote
    /// asks as it did before, and the rest does not.
    pub ask: bool,
    pub codes: Codes,
}

/// An entry that did not make it, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub title: String,
    pub reason: String,
}

#[derive(Debug, Default)]
pub struct Done {
    pub added: usize,
    pub replaced: usize,
    /// Left alone: the same value was saved, or the name was taken.
    pub kept: usize,
    pub totp: usize,
    pub failed: Vec<Failure>,
}

type Saved = HashMap<String, (Item, Secret)>;

fn saved(keyring: &dyn Keyring) -> Result<Saved, Error> {
    let all = keyring.all()?;
    Ok(all
        .into_iter()
        .map(|(i, s)| (i.name.clone(), (i, s)))
        .collect())
}

fn holds(saved: &Saved, name: &str, value: &str) -> bool {
    saved
        .get(name)
        .is_some_and(|(_, secret)| secret.expose() == value.as_bytes())
}

/// How each entry stands against what is saved: `new`, `same` or `taken`.
///
/// # Errors
///
/// When the keyring cannot be read.
pub fn check(keyring: &dyn Keyring, contents: &Contents) -> Result<Vec<&'static str>, Error> {
    let saved = saved(keyring)?;
    let state = |entry: &Entry| match &entry.value {
        Some(value) if holds(&saved, &entry.item.name, value) => "same",
        Some(_) if saved.contains_key(&entry.item.name) => "taken",
        _ => "new",
    };
    Ok(contents.entries.iter().map(state).collect())
}

/// What became of one entry's value.
enum Outcome {
    Added,
    Replaced,
    Kept,
}

struct Import<'a> {
    keyring: &'a dyn Keyring,
    saved: Saved,
    names: Names,
    job: &'a Job,
}

impl Import<'_> {
    fn save(&self, item: &Item, value: &str, old: Option<&(Item, Secret)>) -> Result<(), Error> {
        let mut bytes = value.as_bytes().to_vec();
        let secret = Secret::new(&mut bytes).map_err(crate::store::Error::from)?;
        self.keyring.put(item, &secret, old)?;
        // A new value is not the one that got out. A record that cannot be
        // written does not undo the save.
        let _ = exposure::settle(&item.name);
        let detail = json!({ "by": "the person" });
        let _ = audit::record(
            "import",
            &item.name,
            "saved",
            &detail,
            &Scrubbers::default(),
        );
        Ok(())
    }

    /// The name to save a second value under, or nothing when one of the
    /// names it would have holds this value already.
    fn second_name(&mut self, name: &str, value: &str) -> Option<String> {
        for number in 2..=self.saved.len().saturating_add(1) {
            let next = fit(name, &format!("-{number}"));
            if holds(&self.saved, &next, value) {
                return None;
            }
            if !self.saved.contains_key(&next) {
                break;
            }
        }
        Some(self.names.unique(name))
    }

    fn place(&mut self, entry: &Entry, value: &str) -> Result<Outcome, Error> {
        let mut new = entry.item.clone();
        new.confirm = new.confirm || self.job.ask;
        let Some(old) = self.saved.get(&new.name) else {
            self.save(&new, value, None)?;
            return Ok(Outcome::Added);
        };
        if old.1.expose() == value.as_bytes() || self.job.taken == Taken::Skip {
            return Ok(Outcome::Kept);
        }
        if self.job.taken == Taken::Replace {
            // The rules on it are the person's, so they stay.
            let mut item = old.0.clone();
            item.confirm = item.confirm || self.job.ask;
            item.created = audit::now();
            self.save(&item, value, Some(old))?;
            return Ok(Outcome::Replaced);
        }
        let Some(name) = self.second_name(&new.name, value) else {
            return Ok(Outcome::Kept);
        };
        if new.env == item::default_env(&new.name) {
            new.env = item::default_env(&name);
        }
        new.name = name;
        self.save(&new, value, None)?;
        Ok(Outcome::Added)
    }
}

fn wanted(contents: &Contents, ids: Option<&Vec<u64>>) -> Result<Option<HashSet<usize>>, Error> {
    let Some(ids) = ids else { return Ok(None) };
    let mut found = HashSet::new();
    for id in ids {
        let at = usize::try_from(*id)
            .ok()
            .filter(|at| *at < contents.entries.len())
            .ok_or(Error::NoEntry(*id))?;
        found.insert(at);
    }
    Ok(Some(found))
}

/// Save the entries `job` wants. One that cannot be saved does not stop the
/// others.
///
/// # Errors
///
/// When the keyring cannot be read, or an entry is asked for that is not
/// there. Nothing is saved then.
pub fn apply(keyring: &dyn Keyring, contents: Contents, job: &Job) -> Result<Done, Error> {
    let wanted = wanted(&contents, job.ids.as_ref())?;
    let mut import = Import {
        keyring,
        saved: saved(keyring)?,
        names: Names::default(),
        job,
    };
    for name in import.saved.keys() {
        import.names.take(name);
    }
    for entry in &contents.entries {
        import.names.take(&entry.item.name);
    }
    let mut adder = Adder::new(job.codes.clone());
    let mut done = Done::default();
    for (at, entry) in contents.entries.into_iter().enumerate() {
        if wanted.as_ref().is_some_and(|w| !w.contains(&at)) {
            continue;
        }
        if let Some(value) = &entry.value {
            match import.place(&entry, value) {
                Ok(outcome) => done.count(&outcome),
                Err(why) => done.fail(&entry, why.to_string()),
            }
        }
        if let Some(code) = &entry.totp {
            pass_on(&mut adder, &entry, code, &mut done);
        }
    }
    Ok(done)
}

fn pass_on(adder: &mut Adder, entry: &Entry, code: &Zeroizing<String>, done: &mut Done) {
    let who = (entry.title.as_str(), entry.item.username.as_str());
    match adder.add(code, who, &entry.item.domains) {
        Ok(()) => done.totp = done.totp.saturating_add(1),
        Err(why) => done.fail(entry, why),
    }
}

impl Done {
    fn count(&mut self, outcome: &Outcome) {
        let count = match outcome {
            Outcome::Added => &mut self.added,
            Outcome::Replaced => &mut self.replaced,
            Outcome::Kept => &mut self.kept,
        };
        *count = count.saturating_add(1);
    }

    fn fail(&mut self, entry: &Entry, reason: String) {
        self.failed.push(Failure {
            title: entry.title.clone(),
            reason,
        });
    }
}
