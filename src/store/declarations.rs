use super::{SCHEMA_VERSION, schema_version};
use crate::{Error, Result};
use rusqlite::Connection;

const OBJECTS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/declarations.rs"));

// The earlier name action list is the only CHECK constraint that the
// upgrader rebuilds. Never copy an unknown extra column out of existence.
const V3_FORMATS: &str =
    "CREATE TABLE name_formats(revision INTEGER PRIMARY KEY, project INTEGER, root TEXT,
         identity TEXT, action TEXT CHECK(action IN ('name-file','name-branch','name-identifier')),
         parent INTEGER, model TEXT, source TEXT, created INTEGER)";

fn legacy(version: i64, name: &str, actual: &str, expected: &str) -> bool {
    if version < 4 && name == "name_formats" {
        return actual == V3_FORMATS || actual == expected.replace(",'name-release'", "");
    }
    if version >= 3 || !matches!(name, "remember" | "remember_edit") {
        return false;
    }
    let guard = match version {
        0 => "",
        1 => " AND length(trim(NEW.body))>0",
        _ => " AND reusable(NEW.body)",
    };
    let original = expected.replace(" AND coalesce(NEW.source,'') NOT GLOB 'fork:*'", "");
    actual == original.replace(" AND reusable(NEW.body)", guard)
}

fn position(name: &str) -> Option<usize> {
    OBJECTS.binary_search_by_key(&name, |&(key, _)| key).ok()
}

/// Missing objects can be added by the Rust upgrader. Unknown objects or
/// changed definitions must never reach migrations or native conversion.
pub(super) fn inspect(db: &Connection, version: i64) -> Result<bool> {
    let mut query =
        db.prepare("SELECT name, sql FROM main.sqlite_schema WHERE name NOT GLOB 'sqlite_*'")?;
    let mut rows = query.query([])?;
    let mut seen = [false; OBJECTS.len()];
    for _ in 0..=OBJECTS.len() {
        let Some(row) = rows.next()? else {
            return Ok(seen.iter().all(|&present| present));
        };
        let name = row.get_ref(0)?.as_str().map_err(|_| Error::Incompatible)?;
        let sql = row.get_ref(1)?.as_str().map_err(|_| Error::Incompatible)?;
        let index = position(name).ok_or(Error::Incompatible)?;
        let &(_, expected) = OBJECTS.get(index).ok_or(Error::Incompatible)?;
        let present = seen.get_mut(index).ok_or(Error::Incompatible)?;
        if *present || (sql != expected && !legacy(version, name, sql, expected)) {
            return Err(Error::Incompatible);
        }
        *present = true;
    }
    Err(Error::Incompatible)
}

pub(crate) fn current(db: &Connection) -> Result<()> {
    if schema_version(db)? != SCHEMA_VERSION || !inspect(db, SCHEMA_VERSION)? {
        return Err(Error::Incompatible);
    }
    Ok(())
}

/// Require a complete, upgraded schema before discarding SQLite declarations.
/// The generic table converter also accepts databases without workspace names.
///
/// # Errors
/// Rejects incompatible workspaces. Supply the complete table list read in
/// the same transaction as the subsequent export.
pub fn check_import_schema(db: &Connection, tables: &[String]) -> Result<()> {
    if tables
        .iter()
        .any(|name| position(&name.to_ascii_lowercase()).is_some())
    {
        current(db)?;
    }
    Ok(())
}
