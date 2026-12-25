//! What this computer remembers about each device it gave access to: a name,
//! when it last called, and what it was first allowed. Kept beside the grants,
//! never sent anywhere.
use crate::grants::{SAME, database, expire_phones, tidy};
use anyhow::{Result, ensure};
use omarchycode::Store;
use rusqlite::{Connection, OptionalExtension, params};

/// How often a device's last call is written down, in seconds.
const EVERY: i64 = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Client {
    pub id: i64,
    pub scope: String,
    /// What it was first given. A phone can only use what it paired for.
    pub granted: String,
    pub name: Option<String>,
    pub created: i64,
    /// The computer it is, once it said so. Revoking it forgets it here too.
    pub computer: Option<String>,
    /// A computer that may use the threads here, not only sync.
    pub uses: bool,
    pub seen: Option<i64>,
}

/// Devices with access to this workspace, newest first, after expiring phones.
/// # Errors
/// Reports failures reading or updating the local pairing database.
pub fn clients(store: &Store) -> Result<Vec<Client>> {
    let db = database(store)?;
    expire_phones(&db)?;
    tidy(&db)?;
    let mut stmt = db.prepare(
        "SELECT d.id,d.scope,coalesce(n.granted,d.scope),n.name,d.created,n.seen,
         EXISTS(SELECT 1 FROM device_uses u WHERE u.id=d.id),
         (SELECT c.workspace FROM device_computers c WHERE c.id=d.id)
         FROM devices d LEFT JOIN device_notes n ON n.id=d.id ORDER BY d.id DESC LIMIT 64",
    )?;
    Ok(stmt
        .query_map([], |r| {
            Ok(Client {
                id: r.get(0)?,
                scope: r.get(1)?,
                granted: r.get(2)?,
                name: r.get(3)?,
                created: r.get(4)?,
                seen: r.get(5)?,
                uses: r.get(6)?,
                computer: r.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

/// Name a device. An empty name removes it.
/// # Errors
/// Rejects long names and unknown devices.
pub fn rename(store: &Store, id: i64, name: &str) -> Result<()> {
    let name = name.trim();
    ensure!(
        name.chars().count() <= 64 && !name.chars().any(char::is_control),
        "Use a name of at most 64 characters"
    );
    let db = database(store)?;
    let changed = db.execute(
        "INSERT INTO device_notes(id,name) SELECT id,nullif(?2,'') FROM devices WHERE id=?1
         ON CONFLICT(id) DO UPDATE SET name=excluded.name",
        params![id, name],
    )?;
    ensure!(changed == 1, "No matching device");
    Ok(())
}

/// Lower a phone from control to view, or give back the control it paired with.
/// # Errors
/// Rejects sync devices, unknown devices and access the phone never had.
pub fn set_scope(store: &Store, id: i64, scope: &str) -> Result<()> {
    ensure!(
        matches!(scope, "view" | "control"),
        "Choose view or control"
    );
    let mut db = database(store)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let granted: Option<String> = tx
        .query_row(
            "SELECT coalesce(n.granted,d.scope) FROM devices d
             LEFT JOIN device_notes n ON n.id=d.id WHERE d.id=? AND d.scope!='sync'",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(granted) = granted else {
        anyhow::bail!("No matching phone")
    };
    ensure!(
        scope == "view" || granted == "control",
        "Pair this phone again to give it control"
    );
    tx.execute(
        "INSERT INTO device_notes(id,granted) VALUES(?,?)
         ON CONFLICT(id) DO UPDATE SET granted=excluded.granted",
        params![id, granted],
    )?;
    tx.execute("UPDATE devices SET scope=? WHERE id=?", params![scope, id])?;
    tx.commit()?;
    Ok(())
}

/// Let a paired computer use the threads here, or only sync.
/// # Errors
/// Rejects phones and unknown devices.
pub fn set_uses(store: &Store, id: i64, on: bool) -> Result<()> {
    let db = database(store)?;
    let known: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM devices WHERE id=? AND scope='sync')",
        [id],
        |r| r.get(0),
    )?;
    ensure!(known, "No matching computer");
    if on {
        db.execute("INSERT OR IGNORE INTO device_uses VALUES(?)", [id])?;
    } else {
        // A key from an earlier pairing must not get around this.
        let all = format!("DELETE FROM device_uses WHERE id IN ({SAME})");
        db.execute(&all, [id])?;
    }
    Ok(())
}

/// A grant from before this existed only syncs.
pub(super) fn uses(db: &Connection, id: i64) -> bool {
    let ask = "SELECT EXISTS(SELECT 1 FROM device_uses WHERE id=?)";
    db.query_row(ask, [id], |r| r.get(0)).unwrap_or_default()
}

/// Note that a device called. A failure here never blocks its request.
pub(super) fn seen(store: &Store, db: &Connection, id: i64) {
    let recent = db.query_row(
        "SELECT seen>unixepoch()-? FROM device_notes WHERE id=?",
        [EVERY, id],
        |r| r.get::<_, Option<bool>>(0),
    );
    if matches!(recent, Ok(Some(true))) {
        return;
    }
    let _ = database(store).and_then(|db| {
        Ok(db.execute(
            "INSERT INTO device_notes(id,seen) VALUES(?,unixepoch())
             ON CONFLICT(id) DO UPDATE SET seen=excluded.seen",
            [id],
        )?)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_access_and_last_calls_belong_to_one_device_and_leave_with_it() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let db = database(&store)?;
        for (scope, digest) in [("control", "a"), ("view", "b"), ("sync", "c")] {
            db.execute(
                "INSERT INTO devices(issuer,digest,scope,workspace) VALUES('i',?,?,'w')",
                [digest, scope],
            )?;
        }
        rename(&store, 1, "  My phone ")?;
        assert!(rename(&store, 9, "Nobody").is_err());
        assert!(rename(&store, 1, &"x".repeat(65)).is_err());
        set_scope(&store, 1, "view")?;
        assert!(set_scope(&store, 2, "control").is_err());
        assert!(set_scope(&store, 3, "view").is_err());
        seen(&store, &db, 1);
        let all = clients(&store)?;
        let phone = all.iter().find(|c| c.id == 1);
        assert!(phone.is_some_and(|c| c.scope == "view"
            && c.granted == "control"
            && c.name.as_deref() == Some("My phone")
            && c.seen.is_some()));
        set_scope(&store, 1, "control")?;
        rename(&store, 1, "")?;
        assert!(
            clients(&store)?
                .iter()
                .any(|c| c.id == 1 && c.name.is_none())
        );
        crate::revoke(&store, 1)?;
        let left: i64 = db.query_row("SELECT count(*) FROM device_notes", [], |r| r.get(0))?;
        assert_eq!((clients(&store)?.len(), left), (2, 0));
        Ok(())
    }
}
