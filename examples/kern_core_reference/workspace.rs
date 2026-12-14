//! Disposable Rust reference state. Setup errors must stop the freeze.
use anyhow::{Result, bail};
use omarchycode::{Error, Store};
use rusqlite::{Connection, functions::FunctionFlags};

pub struct Workspace {
    pub store: Store,
    pub db: Connection,
    _dir: tempfile::TempDir,
}

impl Workspace {
    pub fn new() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let db = Connection::open(dir.path().join("state.db"))?;
        db.create_scalar_function("reusable", 1, FunctionFlags::SQLITE_UTF8, |ctx| {
            Ok(ctx
                .get_raw(0)
                .as_str()
                .is_ok_and(|body| omarchycode::validate_body(body).is_ok()))
        })?;
        db.execute_batch(
            "PRAGMA foreign_keys=ON;
            UPDATE projects SET name='Alpha' WHERE id=1;
            INSERT INTO projects(id,name,roots) VALUES(2,'Beta','[]');",
        )?;
        Ok(Self {
            store,
            db,
            _dir: dir,
        })
    }
}

pub fn observe<T>(
    result: omarchycode::Result<T>,
    success: impl FnOnce(T) -> Result<String>,
) -> Result<String> {
    match result {
        Ok(value) => success(value),
        Err(Error::Invalid(message)) => Ok(message),
        Err(other) => bail!(other),
    }
}
