//! The other computers this one syncs with, kept in `computers.json` beside
//! the workspace. The grants themselves stay in owner-only profile files.
//! A phone that knows two computers may introduce them to each other.
use crate::{Shared, SyncProfile, api::blocking, link::Scope, pairing, phone};
use anyhow::{Context, Result, ensure};
use axum::{Json, extract::State, http::StatusCode};
use omarchycode::Store;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Read, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const FILE: &str = "computers.json";
const LIMIT: u64 = 256 * 1024;
const MOST: usize = 32;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Computer {
    /// Its workspace, which also names it across addresses.
    pub id: String,
    pub path: PathBuf,
    pub name: String,
    pub local: String,
    pub fallback: Option<String>,
    pub auto: bool,
    /// When it last synced, in Unix seconds.
    pub synced: Option<i64>,
    /// Why the last attempt failed, until one works.
    pub error: Option<String>,
}

/// "desk" for `https://desk.local`, or the address itself.
fn name_of(local: &str) -> String {
    let host = local
        .split_once("://")
        .map_or(local, |(_, rest)| rest)
        .split(['/', ':'])
        .next()
        .unwrap_or(local);
    host.strip_suffix(".local").unwrap_or(host).to_owned()
}

impl Computer {
    /// The computer a pairing file leads to.
    #[must_use]
    pub fn of(path: PathBuf, profile: &SyncProfile) -> Self {
        let (local, fallback) = profile.routes();
        Self {
            id: profile.workspace().to_owned(),
            path,
            name: name_of(local),
            local: local.to_owned(),
            fallback: fallback.map(str::to_owned),
            ..Self::default()
        }
    }
}

/// # Errors
/// Reports a list that cannot be read or is damaged.
pub fn computers(folder: &Path) -> Result<Vec<Computer>> {
    let file = match fs::File::open(folder.join(FILE)) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut raw = String::new();
    file.take(LIMIT).read_to_string(&mut raw)?;
    let mut list: Vec<Computer> = serde_json::from_str(&raw)?;
    list.truncate(MOST);
    Ok(list)
}

/// Change the list as it is on disk now, so another window's edit survives.
/// # Errors
/// Reports a list that cannot be read or replaced.
pub fn change_computers(
    folder: &Path,
    edit: impl FnOnce(&mut Vec<Computer>),
) -> Result<Vec<Computer>> {
    let mut list = computers(folder)?;
    edit(&mut list);
    let mut next = tempfile::NamedTempFile::new_in(folder)?;
    next.write_all(&serde_json::to_vec_pretty(&list)?)?;
    next.as_file().sync_all()?;
    next.persist(folder.join(FILE))?;
    Ok(list)
}

/// Put a computer on the list. Pairing again with a known one keeps its name
/// and settings, and returns the pairing file it no longer needs.
/// # Errors
/// Reports a full list and one that cannot be saved.
pub fn add_computer(folder: &Path, mut next: Computer) -> Result<Option<PathBuf>> {
    let list = computers(folder)?;
    ensure!(
        list.len() < MOST || list.iter().any(|c| c.id == next.id),
        "Remove a computer before adding another."
    );
    let mut old = None;
    change_computers(folder, |list| {
        if let Some(known) = list.iter_mut().find(|c| c.id == next.id) {
            old = Some(known.path.clone()).filter(|p| *p != next.path);
            next.name.clone_from(&known.name);
            next.auto = known.auto;
            next.synced = known.synced;
            *known = next;
        } else {
            list.push(next);
        }
    })?;
    Ok(old)
}

/// Pair with the computer that made `code`. The list is left alone.
/// # Errors
/// Rejects used, expired and foreign codes.
pub fn join_computer(store: &Store, code: &str) -> Result<Computer> {
    let dir = store.directory().join("devices");
    fs::create_dir_all(&dir)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    // Nanoseconds, so a second try right after the first gets its own file.
    let moment = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = dir.join(format!("{moment}-{}.json", std::process::id()));
    let profile = pairing::join(store, code, &path)?;
    Ok(Computer::of(path, &profile))
}

/// How this computer stands with one it may already be paired with.
enum Tie {
    None,
    Works,
    /// It answers, but no longer lets this computer use its threads.
    Refused,
    Silent,
}

fn entry(store: &Store, workspace: &str) -> Result<Option<Computer>> {
    let all = computers(store.directory())?;
    Ok(all.into_iter().find(|c| c.id == workspace))
}

fn tie(store: &Store, workspace: &str) -> Result<Tie> {
    let known = entry(store, workspace)?;
    let Some(profile) = known.and_then(|c| SyncProfile::inspect(&c.path).ok()) else {
        return Ok(Tie::None);
    };
    Ok(match profile.admits() {
        Ok(true) => Tie::Works,
        Ok(false) => Tie::Refused,
        Err(_) => Tie::Silent,
    })
}

/// Delete a pairing file this app wrote. One the person made stays.
fn discard(store: &Store, path: &Path) -> Result<()> {
    if path.parent() != Some(store.directory().join("devices").as_path()) {
        return Ok(());
    }
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            Err(e).context("Could not delete an old pairing file")
        }
        _ => Ok(()),
    }
}

/// Forget a computer whose access was revoked: its place in the list, the key
/// this computer had for it and what it told.
pub(crate) fn forget(store: &Store, workspace: &str) -> Result<()> {
    if let Some(known) = entry(store, workspace)? {
        change_computers(store.directory(), |list| list.retain(|c| c.id != workspace))?;
        discard(store, &known.path)?;
    }
    crate::forget_elsewhere(store, workspace)
}

/// A code the computer with this workspace can pair with, unless this one
/// already syncs with it. A pairing that is refused there needs a new one.
fn invite(store: &Store, workspace: &str) -> Result<Option<String>> {
    if matches!(tie(store, workspace)?, Tie::Works | Tie::Silent) {
        return Ok(None);
    }
    ensure!(phone::door(store)?.on, "Phone access is off");
    let (home, _) = phone::invitation(store, Scope::Sync, phone::addresses(), None)?;
    Ok(Some(home.encode()))
}

/// Pair with the computer that made `code`, and keep syncing with it for
/// `auto`. A pairing that still works stays, any other one is replaced.
pub(crate) fn meet(store: &Store, code: &str, auto: bool) -> Result<()> {
    let tie = tie(store, &pairing::home(code)?.workspace)?;
    if matches!(tie, Tie::Works) {
        return Ok(());
    }
    let mut next = join_computer(store, code)?;
    next.auto = auto;
    let Some(old) = add_computer(store.directory(), next)? else {
        return Ok(());
    };
    if matches!(tie, Tie::Refused) {
        // The key may still sync. Without this it would stay in the list there.
        let _left = SyncProfile::inspect(&old).and_then(|profile| profile.leave());
    }
    discard(store, &old)
}

pub async fn introduce(
    State(s): State<Shared>,
    Json(workspace): Json<String>,
) -> Result<Json<Option<String>>, StatusCode> {
    blocking(&s, move |store| invite(&store, &workspace))
        .await
        .map(Json)
}

pub async fn met(
    State(s): State<Shared>,
    Json(code): Json<String>,
) -> Result<Json<()>, StatusCode> {
    blocking(&s, move |store| meet(&store, &code, true))
        .await
        .map(Json)
}

#[cfg(test)]
mod tests;
