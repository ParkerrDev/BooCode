//! What the person set for keep as a whole, in `~/.config/keep/settings.json`.
//!
//! No file means the defaults. A file that cannot be read means the cautious
//! end of every choice, so a damaged one never gives an agent more than the
//! person did.

use crate::paths;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::ops::RangeInclusive;
use std::path::Path;
use std::time::Duration;

/// The most a temporary secret may live, in hours: a year.
pub const LONGEST: u64 = 8760;

const CLIPBOARD: RangeInclusive<u64> = 10..=300;
const MINUTES: RangeInclusive<u64> = 1..=60;

/// A notification closes after this many minutes, until the person makes
/// requests wait longer than they do by default.
const NOTICE_MINUTES: u64 = 2;
const DEFAULT_MINUTES: u64 = 5;

/// The settings file is a few hundred bytes. More is not one.
const MAX_FILE: u64 = 64 << 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a switch of its own that the person sees"
)]
pub struct Settings {
    /// A newly saved secret asks the person before every use.
    pub ask_each_use: bool,
    /// How long a secret an agent asks for lives when the agent does not
    /// say, in hours. 0 keeps it for good.
    pub agent_hours: u64,
    /// How long a copied value stays on the clipboard.
    pub clipboard_seconds: u64,
    /// How long an agent's request waits for the person.
    pub request_minutes: u64,
    /// Agents may make a password and save it without asking.
    pub agents_generate: bool,
    /// Agents may ask the person to delete a secret.
    pub agents_forget: bool,
    /// Agents see the username beside each secret.
    pub agents_list_usernames: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ask_each_use: true,
            agent_hours: 0,
            clipboard_seconds: 45,
            request_minutes: DEFAULT_MINUTES,
            agents_generate: true,
            agents_forget: true,
            agents_list_usernames: true,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no setting {0:?}")]
    Unknown(String),
    #[error("{0} is either true or false")]
    Switch(String),
    #[error("{0} is a whole number from {1} to {2}")]
    Range(String, u64, u64),
    #[error("settings are an object, such as {{\"clipboard_seconds\": 30}}")]
    Shape,
    #[error("cannot save the settings: {0}")]
    Write(#[from] std::io::Error),
    #[error("cannot save the settings: {0}")]
    Json(#[from] serde_json::Error),
}

fn switch(name: &str, value: &Value) -> Result<bool, Error> {
    value.as_bool().ok_or_else(|| Error::Switch(name.into()))
}

fn number(name: &str, value: &Value, range: &RangeInclusive<u64>) -> Result<u64, Error> {
    value
        .as_u64()
        .filter(|n| range.contains(n))
        .ok_or_else(|| Error::Range(name.into(), *range.start(), *range.end()))
}

impl Settings {
    /// The cautious end of every choice.
    fn cautious() -> Self {
        Self {
            agents_generate: false,
            agents_forget: false,
            agents_list_usernames: false,
            ..Self::default()
        }
    }

    /// These settings with the ones in `partial` changed.
    ///
    /// # Errors
    ///
    /// Names the first setting that does not exist or cannot be that.
    pub fn changed(mut self, partial: &Value) -> Result<Self, Error> {
        for (name, value) in partial.as_object().ok_or(Error::Shape)? {
            match name.as_str() {
                "ask_each_use" => self.ask_each_use = switch(name, value)?,
                "agent_hours" => self.agent_hours = number(name, value, &(0..=LONGEST))?,
                "clipboard_seconds" => self.clipboard_seconds = number(name, value, &CLIPBOARD)?,
                "request_minutes" => self.request_minutes = number(name, value, &MINUTES)?,
                "agents_generate" => self.agents_generate = switch(name, value)?,
                "agents_forget" => self.agents_forget = switch(name, value)?,
                "agents_list_usernames" => self.agents_list_usernames = switch(name, value)?,
                _ => return Err(Error::Unknown(name.clone())),
            }
        }
        Ok(self)
    }

    /// A file edited by hand can say anything: hold it to the limits.
    fn held(mut self) -> Self {
        let within = |n: u64, r: &RangeInclusive<u64>| n.clamp(*r.start(), *r.end());
        self.agent_hours = self.agent_hours.min(LONGEST);
        self.clipboard_seconds = within(self.clipboard_seconds, &CLIPBOARD);
        self.request_minutes = within(self.request_minutes, &MINUTES);
        self
    }

    /// How long the person has to type a value in, once they began.
    #[must_use]
    pub fn typing_wait(&self) -> Duration {
        Duration::from_secs(self.request_minutes.saturating_mul(60))
    }

    /// How long a notification waits before no answer is no. It is the
    /// request's own time, but two minutes at most until the person makes
    /// requests wait longer than the default.
    #[must_use]
    pub fn notice_wait(&self) -> Duration {
        let minutes = if self.request_minutes > DEFAULT_MINUTES {
            self.request_minutes
        } else {
            self.request_minutes.min(NOTICE_MINUTES)
        };
        Duration::from_secs(minutes.saturating_mul(60))
    }
}

/// Read the settings in `dir`.
#[must_use]
pub fn read_from(dir: &Path) -> Settings {
    use std::io::Read as _;
    let mut text = String::new();
    let read = std::fs::File::open(dir.join("settings.json"))
        .and_then(|file| file.take(MAX_FILE).read_to_string(&mut text));
    match read {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
        Err(_) => Settings::cautious(),
        Ok(_) => serde_json::from_str::<Settings>(&text)
            .map_or_else(|_| Settings::cautious(), Settings::held),
    }
}

/// Write the settings in `dir`, whole or not at all.
///
/// # Errors
///
/// When the directory or the file cannot be written.
pub fn write_to(dir: &Path, settings: &Settings) -> Result<(), Error> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    paths::private_dir(dir)?;
    let tmp = dir.join(format!("settings.{}.tmp", std::process::id()));
    // One left by a keep that died has this name only if the number came round.
    let _ = std::fs::remove_file(&tmp);
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)?;
    let text = serde_json::to_string_pretty(settings)?;
    let written = writeln!(file, "{text}")
        .and_then(|()| file.sync_all())
        .and_then(|()| std::fs::rename(&tmp, dir.join("settings.json")));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(written?)
}

/// The settings as they are now. Read each time, so a server that has been
/// running for days obeys a change at once.
#[cfg(not(test))]
#[must_use]
pub fn current() -> Settings {
    read_from(&paths::config_dir())
}

/// Change the settings named in `partial`, and answer with all of them.
///
/// # Errors
///
/// When one does not exist, cannot be that, or cannot be saved.
#[cfg(not(test))]
pub fn change(partial: &Value) -> Result<Settings, Error> {
    let new = current().changed(partial)?;
    write_to(&paths::config_dir(), &new)?;
    Ok(new)
}

#[cfg(test)]
pub use fake::{change, current};

#[cfg(test)]
mod fake {
    //! Settings of the test's own thread, so no test reads the person's or
    //! changes another's.
    use super::{Error, Settings, Value};
    use std::cell::Cell;

    thread_local! {
        static HERE: Cell<Option<Settings>> = const { Cell::new(None) };
    }

    #[must_use]
    pub fn current() -> Settings {
        HERE.get().unwrap_or_default()
    }

    /// # Errors
    ///
    /// As the real one.
    pub fn change(partial: &Value) -> Result<Settings, Error> {
        let new = current().changed(partial)?;
        HERE.set(Some(new));
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt as _;

    #[test]
    fn settings_are_kept_privately_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("keep");
        assert_eq!(read_from(&at), Settings::default());
        let new = Settings::default()
            .changed(&json!({ "clipboard_seconds": 30, "agents_forget": false }))
            .unwrap();
        write_to(&at, &new).unwrap();
        assert_eq!(read_from(&at), new);
        let mode = std::fs::metadata(at.join("settings.json")).unwrap();
        assert_eq!(mode.permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read_dir(&at).unwrap().count(), 1, "no leftovers");
    }

    #[test]
    fn a_setting_out_of_range_or_unknown_is_refused_by_name() {
        for (bad, says) in [
            (json!({ "clipboard_seconds": 9 }), "from 10 to 300"),
            (json!({ "request_minutes": 0 }), "from 1 to 60"),
            (json!({ "request_minutes": 1.5 }), "whole number"),
            (json!({ "agent_hours": 9000 }), "from 0 to 8760"),
            (json!({ "ask_each_use": "yes" }), "true or false"),
            (json!({ "nope": 1 }), "no setting"),
            (json!([1]), "object"),
        ] {
            let why = Settings::default().changed(&bad).unwrap_err().to_string();
            assert!(why.contains(says), "{bad}: {why}");
        }
    }

    #[test]
    fn a_damaged_file_gives_agents_nothing_extra() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), "{ nope").unwrap();
        let read = read_from(dir.path());
        assert!(read.ask_each_use && !read.agents_generate && !read.agents_forget);
        std::fs::write(
            dir.path().join("settings.json"),
            r#"{"clipboard_seconds":99999,"request_minutes":0}"#,
        )
        .unwrap();
        let read = read_from(dir.path());
        assert_eq!((read.clipboard_seconds, read.request_minutes), (300, 1));
    }

    #[test]
    fn the_defaults_wait_as_long_as_keep_always_did() {
        let mut s = Settings::default();
        assert_eq!(s.typing_wait().as_secs(), 300);
        assert_eq!(s.notice_wait().as_secs(), 120);
        s.request_minutes = 1;
        assert_eq!(s.notice_wait().as_secs(), 60);
        s.request_minutes = 30;
        assert_eq!(s.notice_wait().as_secs(), 1800);
    }
}
