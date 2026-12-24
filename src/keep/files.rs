//! Passwords from and to files, and keep's own settings. keep reads and
//! writes the files itself: names and reasons come back, never a value.
use super::{
    Keep,
    companion::{self, LONG},
};
use crate::{Result, check};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use zeroize::Zeroizing;

/// How keep behaves for every password.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one independent switch in Settings"
)]
pub struct Options {
    /// A new password asks before every use.
    pub ask_each_use: bool,
    /// How long one lives that an agent asked for without saying. Zero is for good.
    pub agent_hours: u32,
    pub clipboard_seconds: u16,
    /// How long an agent's request waits.
    pub request_minutes: u16,
    pub agents_generate: bool,
    pub agents_forget: bool,
    pub agents_list_usernames: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            ask_each_use: true,
            agent_hours: 0,
            clipboard_seconds: 45,
            request_minutes: 5,
            agents_generate: true,
            agents_forget: true,
            agents_list_usernames: true,
        }
    }
}

/// How something in a file compares with what is saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Standing {
    #[default]
    New,
    /// Saved already, with this very value.
    Same,
    /// The name is taken by another value.
    Taken,
}

/// Something a file holds, without its value.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Incoming {
    pub id: u64,
    pub name: String,
    pub title: String,
    /// "password", "note", "card", "ssh-key" and so on.
    pub kind: String,
    pub username: String,
    pub sites: Vec<String>,
    pub group: String,
    pub state: Standing,
    /// A two-factor code comes with it.
    pub totp: bool,
}

/// Something that cannot come along, and why.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Skipped {
    pub title: String,
    pub reason: String,
}

/// What an export holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Found {
    /// The password manager that wrote it.
    pub source: String,
    /// It opens with a password.
    pub locked: bool,
    /// The password given was not the file's.
    pub wrong: bool,
    pub entries: Vec<Incoming>,
    pub skipped: Vec<Skipped>,
}

impl Found {
    /// keep wrote it, so each one says itself whether agents have to ask.
    #[must_use]
    pub fn own(&self) -> bool {
        self.source == "keep"
    }
}

/// What to do about a name that another value has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Taken {
    #[default]
    Skip,
    Rename,
    Replace,
}

/// What to bring in, and how.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Job {
    pub ids: Vec<u64>,
    pub taken: Taken,
    /// Agents ask before each use of what comes in.
    pub ask: bool,
    /// Two-factor codes go to twofa.
    pub twofa: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Imported {
    pub added: u64,
    pub replaced: u64,
    pub kept: u64,
    pub totp: u64,
    pub failed: Vec<Skipped>,
}

fn joined(mut request: Value, more: Value) -> Value {
    if let (Some(all), Value::Object(more)) = (request.as_object_mut(), more) {
        all.extend(more);
    }
    request
}

impl Keep {
    fn with_file(&self, request: &Value, password: &Zeroizing<String>) -> Result<Value> {
        let request = if password.is_empty() {
            Zeroizing::new(request.to_string())
        } else {
            companion::sealed(request, "password", password)?
        };
        self.ask(request, LONG)
    }

    /// What a file from another password manager holds. Nothing is saved.
    /// # Errors
    /// Reports a file that keep cannot read.
    pub fn look(&self, path: &Path, password: &Zeroizing<String>) -> Result<Found> {
        let request = json!({"op": "import", "path": path, "check": true});
        Ok(serde_json::from_value(self.with_file(&request, password)?)?)
    }

    /// # Errors
    /// Reports a wrong password and a locked keyring.
    pub fn bring_in(
        &self,
        path: &Path,
        password: &Zeroizing<String>,
        job: &Job,
    ) -> Result<Imported> {
        check(!job.ids.is_empty(), "Choose what to import")?;
        let request = joined(
            json!({"op": "import", "path": path}),
            serde_json::to_value(job)?,
        );
        Ok(serde_json::from_value(self.with_file(&request, password)?)?)
    }

    /// Write every password to a new file: sealed with `password`, or plain
    /// for a spreadsheet when there is none. Returns how many.
    /// # Errors
    /// Reports a short password and a file that is there already.
    pub fn export(&self, path: &Path, password: &Zeroizing<String>) -> Result<u64> {
        let format = if password.is_empty() {
            "csv"
        } else {
            "encrypted"
        };
        let request = json!({"op": "export", "path": path, "format": format});
        let said = self.with_file(&request, password)?;
        Ok(super::number(&said, "written"))
    }

    /// # Errors
    /// Reports settings that cannot be read.
    pub fn options(&self) -> Result<Options> {
        settings(self.call(&json!({"op": "settings"}))?)
    }

    /// # Errors
    /// Reports a value out of range.
    pub fn configure(&self, options: &Options) -> Result<Options> {
        settings(self.call(&json!({"op": "configure", "settings": options}))?)
    }
}

fn settings(mut said: Value) -> Result<Options> {
    let given = said.get_mut("settings").map(Value::take);
    Ok(serde_json::from_value(given.unwrap_or_default())?)
}

#[cfg(test)]
mod tests;
