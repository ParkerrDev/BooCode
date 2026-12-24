//! The person's two-factor codes, in [twofa](https://github.com/ParkerrDev/twofa)
//! when it is installed. This is the window onto its vault: accounts, which of
//! them agents may use, and what was used. A code or a secret never comes back.
use crate::{
    Error, Result, check,
    companion::{self, LONG, SOON},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use zeroize::Zeroizing;

const PROTOCOL: u64 = 1;

/// Whether the vault can be used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lock {
    /// Its service does not run.
    #[default]
    Stopped,
    /// No vault was made yet.
    Missing,
    Locked,
    Unlocked,
}

/// A site's two-factor account, without its secret.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Account {
    pub id: String,
    pub issuer: String,
    pub label: String,
    pub domains: Vec<String>,
    /// Agents may fill in its codes.
    pub agent: bool,
}

impl Account {
    #[must_use]
    pub fn title(&self) -> &str {
        if self.issuer.is_empty() {
            &self.label
        } else {
            &self.issuer
        }
    }
}

/// Which ways of getting texted and emailed codes are set up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each source is there or not by itself"
)]
pub struct Sources {
    pub phone: bool,
    pub mac: bool,
    pub relay: bool,
    pub mail: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Vault {
    pub state: Lock,
    /// What the service said when it runs and does not answer.
    pub error: Option<String>,
    /// The login keyring opens it at sign-in.
    pub remember: bool,
    /// Agents may use texted and emailed codes.
    pub texts: Option<bool>,
    pub autofill: Option<bool>,
    pub accounts: Vec<Account>,
    pub sources: Sources,
}

/// A code that was used.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Use {
    pub at: i64,
    pub account: String,
    /// "code" or "text".
    pub what: String,
    pub by: String,
}

/// An account in a file, and whether it is new here.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Incoming {
    pub issuer: String,
    pub label: String,
    pub state: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Skipped {
    pub label: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Found {
    pub locked: bool,
    pub entries: Vec<Incoming>,
    pub added: u64,
    pub skipped: Vec<Skipped>,
}

/// A switch of the vault's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    Texts,
    Autofill,
    Remember,
}

/// What a new account is made from, besides its secret.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub issuer: String,
    pub label: String,
    pub domains: Vec<String>,
    pub agent: bool,
}

fn list(sites: &str) -> Vec<String> {
    let sites = sites.split([',', ' ', '\n']).map(str::trim);
    let sites = sites.filter(|s| !s.is_empty());
    sites.take(32).map(str::to_owned).collect()
}

impl Entry {
    #[must_use]
    pub fn new(issuer: &str, label: &str, sites: &str, agent: bool) -> Self {
        Self {
            issuer: issuer.trim().to_owned(),
            label: label.trim().to_owned(),
            domains: list(sites),
            agent,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Twofa {
    program: PathBuf,
}

impl Twofa {
    /// The installed twofa. An older one that does not answer an app says so.
    /// # Errors
    /// Reports one that has to be updated.
    pub fn find() -> Result<Option<Self>> {
        let Some(program) = companion::find("twofa", "OMARCHYCODE_TWOFA") else {
            return Ok(None);
        };
        let said = companion::hello("twofa", &program);
        let speaks = said.and_then(|s| s.get("protocol")?.as_u64());
        check(
            speaks.is_some_and(|v| v >= PROTOCOL),
            "Update twofa: this one is too old to answer BooCode.",
        )?;
        Ok(Some(Self { program }))
    }

    fn ask(&self, request: Zeroizing<String>, limit: Duration) -> Result<Value> {
        companion::exchange("twofa", &self.program, request, limit)
    }

    fn call(&self, request: &Value) -> Result<Value> {
        self.ask(Zeroizing::new(request.to_string()), SOON)
    }

    /// # Errors
    /// Reports a service that does not answer.
    pub fn vault(&self) -> Result<Vault> {
        Ok(serde_json::from_value(self.call(&json!({"op": "state"}))?)?)
    }

    /// Make the vault or open it. Says why the login keyring could not keep
    /// the password, when it was asked to.
    /// # Errors
    /// Reports a wrong or short password.
    pub fn open(&self, new: bool, password: &Zeroizing<String>) -> Result<Option<String>> {
        let request = json!({"op": if new { "init" } else { "unlock" }});
        let said = self.ask(companion::sealed(&request, "password", password)?, SOON)?;
        Ok(said
            .get("keyring")
            .and_then(Value::as_str)
            .map(str::to_owned))
    }

    /// Start its service, which the installer normally does at every login.
    /// # Errors
    /// Reports a service that does not start.
    pub fn start(&self) -> Result<()> {
        let started = std::process::Command::new("systemctl")
            .args(["--user", "start", "twofa.service"])
            .status()?;
        check(
            started.success(),
            "twofa's service did not start. Run its installer again.",
        )
    }

    /// # Errors
    /// Reports a service that does not answer.
    pub fn lock(&self) -> Result<()> {
        self.call(&json!({"op": "lock"})).map(drop)
    }

    /// Whether agents may use this account's codes.
    /// # Errors
    /// Reports a locked vault.
    pub fn grant(&self, id: &str, on: bool) -> Result<()> {
        self.call(&json!({"op": "grant", "id": id, "on": on}))
            .map(drop)
    }

    /// Turn a switch. Keeping the password needs it while the vault is open.
    /// # Errors
    /// Reports a missing password and a locked vault.
    pub fn turn(&self, switch: Switch, on: bool, password: &Zeroizing<String>) -> Result<()> {
        let op = match switch {
            Switch::Texts => "texts",
            Switch::Autofill => "autofill",
            Switch::Remember => "remember",
        };
        let request = json!({"op": op, "on": on});
        if password.is_empty() {
            return self.call(&request).map(drop);
        }
        self.ask(companion::sealed(&request, "password", password)?, SOON)
            .map(drop)
    }

    /// Add an account from its `otpauth://` link or its secret.
    /// # Errors
    /// Reports a secret that is not one and a locked vault.
    pub fn add(&self, entry: &Entry, secret: &Zeroizing<String>) -> Result<Account> {
        let link = secret.trim_start().starts_with("otpauth");
        let mut request = serde_json::to_value(entry)?;
        if let Some(map) = request.as_object_mut() {
            map.insert("op".into(), "add".into());
            if link {
                // A link brings its own names.
                map.remove("issuer");
                map.remove("label");
            }
        }
        let key = if link { "uri" } else { "secret" };
        let mut said = self.ask(companion::sealed(&request, key, secret)?, SOON)?;
        let made = said.get_mut("account").map(Value::take);
        Ok(serde_json::from_value(made.unwrap_or_default())?)
    }

    /// Change what an account is called and where its codes go.
    /// # Errors
    /// Reports an empty name and a locked vault.
    pub fn change(&self, account: &Account, entry: &Entry) -> Result<()> {
        let names = (&entry.issuer, &entry.label);
        if names != (&account.issuer, &account.label) {
            check(
                !entry.issuer.is_empty() || !entry.label.is_empty(),
                "Give it a name",
            )?;
            self.call(&json!({"op": "rename", "id": account.id,
                "issuer": entry.issuer, "label": entry.label}))?;
        }
        if entry.domains != account.domains {
            self.call(&json!({"op": "site", "id": account.id, "domains": entry.domains}))?;
        }
        if entry.agent != account.agent {
            self.grant(&account.id, entry.agent)?;
        }
        Ok(())
    }

    /// # Errors
    /// Reports a locked vault.
    pub fn remove(&self, id: &str) -> Result<()> {
        self.call(&json!({"op": "remove", "id": id})).map(drop)
    }

    /// Put the code on the clipboard. Returns the seconds it stays there.
    /// # Errors
    /// Reports a locked vault and a missing clipboard.
    pub fn copy(&self, id: &str) -> Result<u64> {
        let said = self.call(&json!({"op": "copy", "id": id}))?;
        Ok(said.get("seconds").and_then(Value::as_u64).unwrap_or(0))
    }

    /// What another authenticator's export holds, or bring it in.
    /// # Errors
    /// Reports a file that is not one and a wrong password.
    pub fn import(&self, path: &Path, password: &Zeroizing<String>, look: bool) -> Result<Found> {
        let request = json!({"op": "import", "path": path, "check": look});
        let request = if password.is_empty() {
            Zeroizing::new(request.to_string())
        } else {
            companion::sealed(&request, "password", password)?
        };
        Ok(serde_json::from_value(self.ask(request, LONG)?)?)
    }

    /// Which codes were used, the newest first.
    /// # Errors
    /// Reports a locked vault.
    pub fn uses(&self) -> Result<Vec<Use>> {
        let mut said = self.call(&json!({"op": "activity"}))?;
        let uses = said.get_mut("uses").map(Value::take);
        let uses = uses.ok_or_else(|| Error::Invalid("twofa has no record of uses".into()))?;
        Ok(serde_json::from_value(uses)?)
    }
}

#[cfg(test)]
mod tests;
