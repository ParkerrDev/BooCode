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
    if !matches!(name, "remember" | "remember_edit") {
        return false;
    }
    let expected = &expected.replace(" AND coalesce(NEW.source,'') NOT GLOB 'away:*'", "");
    if version >= 3 {
        // Copies of threads on other computers were remembered too.
        return actual == expected;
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

/// Missing and earlier objects are replaced by the Rust upgrader. Unknown ones or
/// changed definitions must never reach migrations or native conversion.
pub(super) fn inspect(db: &Connection, version: i64) -> Result<bool> {
    let mut query =
        db.prepare("SELECT name, sql FROM main.sqlite_schema WHERE name NOT GLOB 'sqlite_*'")?;
    let mut rows = query.query([])?;
    let mut seen = [false; OBJECTS.len()];
    let mut complete = true;
    for _ in 0..=OBJECTS.len() {
        let Some(row) = rows.next()? else {
            return Ok(complete && seen.iter().all(|&present| present));
        };
        let name = row.get_ref(0)?.as_str().map_err(|_| Error::Incompatible)?;
        let sql = row.get_ref(1)?.as_str().map_err(|_| Error::Incompatible)?;
        let index = position(name).ok_or(Error::Incompatible)?;
        let &(_, expected) = OBJECTS.get(index).ok_or(Error::Incompatible)?;
        let present = seen.get_mut(index).ok_or(Error::Incompatible)?;
        let same = sql == expected;
        if *present || (!same && !legacy(version, name, sql, expected)) {
            return Err(Error::Incompatible);
        }
        *present = true;
        complete &= same;
    }
    Err(Error::Incompatible)
}

pub(crate) fn current(db: &Connection) -> Result<()> {
    if schema_version(db)? != SCHEMA_VERSION || !inspect(db, SCHEMA_VERSION)? {
        return Err(Error::Incompatible);
    }
    Ok(())
}

/// Check a source schema without classifying it for conversion.
///
/// # Errors
/// Rejects incompatible workspaces. Supply all names as for [`inspect_import_schema`].
pub fn check_import_schema(db: &Connection, tables: &[String]) -> Result<()> {
    inspect_import_schema(db, tables).map(|_| ())
}

/// Trusted application declaration for isolated constraint checks during export.
/// Definitions always come from this build, never from the source database.
#[must_use]
pub fn workspace_table_sql(name: &str) -> Option<&'static str> {
    let (_, sql) = OBJECTS.get(position(name)?)?;
    sql.starts_with("CREATE TABLE ").then_some(*sql)
}

/// Require a complete, upgraded schema before discarding SQLite declarations.
/// Returns true for a workspace. The generic converter also accepts databases
/// without workspace names and returns false for those.
///
/// # Errors
/// Rejects incompatible workspaces. Supply the complete table list read in
/// the same transaction as the subsequent export.
pub fn inspect_import_schema(db: &Connection, tables: &[String]) -> Result<bool> {
    if tables
        .iter()
        .any(|name| position(&name.to_ascii_lowercase()).is_some())
    {
        current(db)?;
        return Ok(true);
    }
    Ok(false)
}
