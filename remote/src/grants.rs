use crate::{
    Shared,
    api::blocking,
    link::{Claim, Grant, Scope},
    sync::identity,
};
use anyhow::{Context, Result, ensure};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
};
use omarchycode::Store;
use rusqlite::{Connection, OptionalExtension, params};
use std::{fs::File, io::Read, os::unix::fs::OpenOptionsExt};

/// What became of a code that was shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Waiting,
    /// A device paired with it.
    Used,
    /// Another window made a newer one.
    Replaced,
}

/// Names the computer that pairs. Older versions neither send nor read it.
pub const COMPUTER: &str = "x-boocode-computer";
/// Every grant of the computer that has grant `?1`. It may have paired twice.
pub(super) const SAME: &str = "SELECT ?1 UNION SELECT o.id FROM device_computers o
    JOIN device_computers c ON o.workspace=c.workspace WHERE c.id=?1";

/// A phone that stays away this long has to pair again.
const PHONE_ABSENCE: i64 = 90 * 24 * 60 * 60;

pub fn random() -> Result<String> {
    let mut bytes = [0u8; 32];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(blake3::Hash::from_bytes(bytes).to_hex().to_string())
}

pub fn fingerprint(value: &str) -> String {
    blake3::hash(value.as_bytes()).to_hex().to_string()
}

pub fn workspace(store: &Store) -> Result<String> {
    Ok(format!("{:032x}", u128::from_be_bytes(identity(store)?)))
}

pub(super) fn database(store: &Store) -> Result<Connection> {
    let path = store.directory().join("pairing.db");
    File::options()
        .mode(0o600)
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)?;
    let db = Connection::open(path)?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS invitations(
        issuer TEXT PRIMARY KEY, digest TEXT NOT NULL, scope TEXT NOT NULL, workspace TEXT NOT NULL, deadline INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS devices(
        id INTEGER PRIMARY KEY AUTOINCREMENT, issuer TEXT NOT NULL, digest TEXT NOT NULL UNIQUE, scope TEXT NOT NULL, workspace TEXT NOT NULL, created INTEGER DEFAULT(unixepoch()));
        CREATE TABLE IF NOT EXISTS device_notes(
        id INTEGER PRIMARY KEY, name TEXT, seen INTEGER, granted TEXT);
        CREATE TABLE IF NOT EXISTS device_uses(id INTEGER PRIMARY KEY);
        CREATE TABLE IF NOT EXISTS device_computers(id INTEGER PRIMARY KEY, workspace TEXT NOT NULL);")?;
    Ok(db)
}

/// A code for a phone and one for a computer may wait side by side.
fn slot(issuer: &str, scope: Scope) -> String {
    match scope {
        Scope::Sync => format!("{issuer} sync"),
        Scope::View | Scope::Control => issuer.to_owned(),
    }
}

pub fn issue(store: &Store, issuer: &str, scope: Scope, secret: &str) -> Result<()> {
    database(store)?.execute(
        "INSERT OR REPLACE INTO invitations VALUES(?,?,?,?,unixepoch()+300)",
        params![
            slot(issuer, scope),
            fingerprint(&format!("Bearer {secret}")),
            scope.name(),
            workspace(store)?
        ],
    )?;
    Ok(())
}

/// Take back a code nobody used.
pub(super) fn withdraw(store: &Store, secret: &str) -> Result<()> {
    database(store)?.execute(
        "DELETE FROM invitations WHERE digest=?",
        [fingerprint(&format!("Bearer {secret}"))],
    )?;
    Ok(())
}

/// Whether a code still waits to be scanned.
/// # Errors
/// Reports a failure to read the pairing database.
pub fn standing(store: &Store, code: &crate::Code) -> Result<Standing> {
    let secret = code.text.split('~').nth(3).unwrap_or_default();
    let mut newest = Standing::Used;
    let db = database(store)?;
    let mut stmt =
        db.prepare("SELECT digest FROM invitations WHERE scope=? AND deadline>unixepoch()")?;
    let wanted = fingerprint(&format!("Bearer {secret}"));
    for digest in stmt.query_map([code.scope], |r| r.get::<_, String>(0))? {
        if digest? == wanted {
            return Ok(Standing::Waiting);
        }
        newest = Standing::Replaced;
    }
    Ok(newest)
}

pub(super) fn expire_phones(db: &Connection) -> Result<()> {
    db.execute(
        "DELETE FROM devices WHERE scope!='sync' AND created<=unixepoch()-?1 AND id NOT IN
         (SELECT id FROM device_notes WHERE seen>unixepoch()-?1)",
        [PHONE_ABSENCE],
    )?;
    Ok(())
}

/// Returns the issued grant IDs, scopes and Unix creation times after expiring phone access.
/// # Errors
/// Reports failures reading or updating the local pairing database.
pub fn devices(store: &Store) -> Result<Vec<(i64, String, i64)>> {
    let db = database(store)?;
    expire_phones(&db)?;
    let mut stmt = db.prepare("SELECT id,scope,created FROM devices ORDER BY id DESC LIMIT 64")?;
    Ok(stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

/// Offer just one thread's GitHub URLs to a paired sync device.
/// # Errors
/// Fails for a revoked device, another workspace or a non-sync grant.
pub fn offer_links(store: &Store, id: i64, thread: i64) -> Result<String> {
    let mut db = database(store)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let digest: String = tx
        .query_row(
            "SELECT digest FROM devices WHERE id=? AND scope='sync' AND workspace=?",
            params![id, workspace(store)?],
            |r| r.get(0),
        )
        .context("Choose a paired sync device")?;
    let channel = store.offer_links(thread, id, &digest)?;
    tx.commit()?;
    Ok(channel)
}

fn named(db: &Connection, id: i64) -> Result<Option<String>> {
    let ask = "SELECT workspace FROM device_computers WHERE id=?";
    Ok(db.query_row(ask, [id], |r| r.get(0)).optional()?)
}

/// Revoke one grant, or clear outstanding invitations with ID zero. A computer
/// loses every grant it has here and is forgotten, so nothing is sent to it.
/// # Errors
/// Reports a missing grant or a failure to update the pairing database.
pub fn revoke(store: &Store, id: i64) -> Result<()> {
    let db = database(store)?;
    if id == 0 {
        ensure!(
            db.execute("DELETE FROM invitations", [])? > 0,
            "No matching invitation"
        );
    } else {
        let computer = named(&db, id)?;
        let peers = db
            .prepare(&format!(
                "DELETE FROM devices WHERE id IN ({SAME}) RETURNING digest"
            ))?
            .query_map([id], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        ensure!(!peers.is_empty(), "No matching device");
        tidy(&db)?;
        for peer in peers {
            store.revoke_links(&peer)?;
        }
        if let Some(computer) = computer {
            crate::computers::forget(store, &computer)?;
        }
    }
    Ok(())
}

/// Drop what was kept about grants that are gone.
pub(super) fn tidy(db: &Connection) -> Result<()> {
    Ok(db.execute_batch(
        "DELETE FROM device_notes WHERE id NOT IN (SELECT id FROM devices);
         DELETE FROM device_uses WHERE id NOT IN (SELECT id FROM devices);
         DELETE FROM device_computers WHERE id NOT IN (SELECT id FROM devices);",
    )?)
}

/// A computer that called, by the key it called with.
pub(super) struct Caller {
    /// It may use the threads here.
    pub uses: bool,
    /// Its workspace, as it said when it paired. Grants from before that was
    /// asked have none.
    pub computer: Option<String>,
}

pub(super) fn caller(store: &Store, digest: &str) -> Result<Caller> {
    let db = database(store)?;
    let id = db
        .query_row(
            "SELECT id FROM devices WHERE digest=? AND scope='sync'",
            [digest],
            |r| r.get(0),
        )
        .context("Unknown device")?;
    Ok(Caller {
        uses: crate::clients::uses(&db, id),
        computer: named(&db, id)?,
    })
}

fn redeem(
    store: &Store,
    (issuer, digest): (&str, &str),
    claim: Claim,
    computer: Option<&str>,
) -> Result<Grant> {
    let own = workspace(store)?;
    ensure!(claim.workspace == own, "Workspace changed");
    let mut db = database(store)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    ensure!(tx.execute("DELETE FROM invitations WHERE issuer=? AND digest=? AND scope=? AND workspace=? AND deadline>unixepoch()",
        params![slot(issuer,claim.scope),digest,claim.scope.name(),claim.workspace])?==1,"Invalid invitation");
    expire_phones(&tx)?;
    ensure!(
        tx.query_row("SELECT count(*) FROM devices", [], |r| r.get::<_, i64>(0))? < 64,
        "Remove an unused device"
    );
    let key = random()?;
    tx.execute(
        "INSERT INTO devices(issuer,digest,scope,workspace) VALUES(?,?,?,?)",
        params![
            issuer,
            fingerprint(&format!("Bearer {key}")),
            claim.scope.name(),
            claim.workspace
        ],
    )?;
    if claim.scope == Scope::Sync {
        // A computer that pairs from now on may use the threads here too. The
        // code says so where it is made, and Settings can take it back.
        tx.execute(
            "INSERT OR REPLACE INTO device_uses VALUES(last_insert_rowid())",
            [],
        )?;
        if let Some(computer) = computer.filter(|c| crate::home::hex(c, 32) && *c != own) {
            tx.execute(
                "INSERT OR REPLACE INTO device_computers SELECT max(id),? FROM devices",
                [computer],
            )?;
        }
    }
    tx.commit()?;
    Ok(Grant { claim, key })
}

pub fn digest(headers: &HeaderMap) -> Option<String> {
    let mut all = headers.get_all(header::AUTHORIZATION).iter();
    let value = all.next()?.to_str().ok()?;
    let raw = value.strip_prefix("Bearer ")?;
    (all.next().is_none() && raw.len() == 64 && raw.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| fingerprint(value))
}

pub async fn pair(
    State(s): State<Shared>,
    headers: HeaderMap,
    Json(claim): Json<Claim>,
) -> Result<Json<Grant>, StatusCode> {
    if (claim.scope == Scope::Control && !s.access.control)
        || (claim.scope == Scope::Sync && !s.access.sync)
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let token = digest(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let issuer = s.access.issuer();
    let computer = headers.get(COMPUTER).and_then(|v| v.to_str().ok());
    let computer = computer.map(str::to_owned);
    blocking(&s, move |store| {
        redeem(&store, (&issuer, &token), claim, computer.as_deref())
    })
    .await
    .map(Json)
    .map_err(|_| StatusCode::UNAUTHORIZED)
}

pub async fn unpair(
    State(s): State<Shared>,
    grant: Option<axum::Extension<Scope>>,
    headers: HeaderMap,
) -> Result<Json<()>, StatusCode> {
    if grant.is_none() {
        return Err(StatusCode::FORBIDDEN);
    }
    let digest = digest(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let issuer = s.access.issuer();
    blocking(&s, move |store| {
        database(&store)?.execute(
            "DELETE FROM devices WHERE issuer=? AND digest=? AND workspace=?",
            params![issuer, digest, workspace(&store)?],
        )?;
        store.revoke_links(&digest)?;
        Ok::<_, anyhow::Error>(())
    })
    .await
    .map(Json)
}

/// What a computer that may use the threads here can ask for. Pairing it with
/// more computers stays with the person's phone.
fn usable(path: &str) -> bool {
    allowed(Scope::Control, path) && !matches!(path, crate::home::INTRODUCE | crate::home::MEET)
}

fn allowed(grant: Scope, path: &str) -> bool {
    let visible = path == "/v1/workspace"
        || path.starts_with("/v1/messages/")
        || path.starts_with("/v1/history/")
        || path.starts_with("/v1/usage/")
        || path.starts_with("/v1/tasks/");
    path == crate::link::UNPAIR
        || match grant {
            Scope::Sync => matches!(
                path,
                "/v2/sync"
                    | crate::sync::receipt::PATH
                    | crate::sync::drafts::PATH
                    | "/v2/sync/prompts"
                    | "/v2/sync/alerts"
                    | crate::sync::threads::PATH
                    | crate::sync::links::PATH
                    | crate::sync::back::PATH
            ),
            Scope::View => visible,
            Scope::Control => {
                visible
                    || matches!(
                        path,
                        "/v1/thread"
                            | "/v1/drafts"
                            | "/v1/revision"
                            | "/v1/prompts"
                            | "/v1/undo"
                            | "/v1/branch"
                            | "/v1/branches"
                            | "/v1/redo"
                            | "/v1/stop"
                            | "/v1/decision"
                            | "/v1/rewind"
                            | "/v1/run"
                            | crate::upload::PATH
                            | "/v1/edit"
                            | "/v1/organize"
                            | "/v1/tasks"
                            | "/v1/models"
                            | "/v1/model"
                            | "/v1/pulls"
                            | crate::home::INTRODUCE
                            | crate::home::MEET
                    )
            }
        }
}

pub async fn scope(s: &Shared, headers: &HeaderMap, path: &str) -> Result<Scope> {
    let token = digest(headers).context("Missing key")?;
    let issuer = s.access.issuer();
    let (name, uses) = blocking(s, move |store| {
        let db = Connection::open_with_flags(
            store.directory().join("pairing.db"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        let (id, scope) = db.query_row(
            "SELECT id,scope FROM devices WHERE issuer=?1 AND digest=?2 AND workspace=?3
                AND (scope='sync' OR created>unixepoch()-?4 OR EXISTS(SELECT 1 FROM device_notes n
                WHERE n.id=devices.id AND n.seen>unixepoch()-?4))",
            params![issuer, token, workspace(&store)?, PHONE_ABSENCE],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )?;
        crate::clients::seen(&store, &db, id);
        Ok::<_, anyhow::Error>((scope, crate::clients::uses(&db, id)))
    })
    .await
    .map_err(|_| anyhow::anyhow!("Unknown device"))?;
    let grant = Scope::parse(&name)?;
    if grant == Scope::Sync && uses && s.access.control && !allowed(grant, path) {
        ensure!(usable(path), "Insufficient permissions");
        return Ok(Scope::Control);
    }
    ensure!(allowed(grant, path), "Insufficient permissions");
    Ok(grant)
}
