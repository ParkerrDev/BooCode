//! The crate items `src/model.rs` names, so the example can compile that
//! file itself through `#[path]` and call its crate-private rules
//! (`apply_model`, `apply_effort`, `apply_speed`). Only the pure rules run.
//! The store methods here are never called and always fail.

use omarchycode::{Error, Result};
use rusqlite::Connection;
use std::path::PathBuf;

/// The fields of `omarchycode::Profile` the model rules read and change.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Profile {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub home: Option<PathBuf>,
    pub usage_file: Option<PathBuf>,
    pub usage_account: Option<String>,
}

/// The same check the crate uses: `Error::Invalid` with the reason.
pub fn check(ok: bool, reason: &str) -> Result<()> {
    if !ok {
        return Err(Error::Invalid(reason.into()));
    }
    Ok(())
}

pub mod rpc {
    /// As `crate::rpc::invalid`.
    pub fn invalid(message: &str) -> omarchycode::Error {
        omarchycode::Error::Invalid(message.to_owned())
    }
}

pub struct Variant {
    pub id: Option<String>,
    pub link: Option<crate::model::ModelLink>,
}

pub struct Comparison {
    pub variants: Vec<Variant>,
}

#[derive(Clone, Copy)]
pub struct Target {
    pub project: i64,
    pub thread: Option<i64>,
    pub parent: Option<i64>,
}

/// Never opened: the model rules under test do not touch the store.
pub struct Store;

#[expect(clippy::unused_self, reason = "signatures of the crate's store")]
impl Store {
    pub fn write<T>(&self, _: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        Err(Error::Stopped)
    }

    pub fn profile(&self, _: &str) -> Result<Profile> {
        Err(Error::Stopped)
    }

    pub fn db(&self) -> Result<Connection> {
        Err(Error::Stopped)
    }

    pub fn create_thread(_: &Connection, _: i64, _: &str, _: Option<i64>) -> Result<i64> {
        Err(Error::Stopped)
    }
}
