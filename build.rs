// Let the same SQLite library that creates workspaces render their stored
// declarations. Parsing CREATE statements ourselves would lose trigger bodies.
use rusqlite::Connection;
use std::{env, error::Error, fs::File, io::Write, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let mut log = std::io::stdout().lock();
    writeln!(log, "cargo:rerun-if-changed=src/schema.sql")?;
    writeln!(log, "cargo:rerun-if-changed=src/catalog.sql")?;
    let db = Connection::open_in_memory()?;
    db.execute_batch(include_str!("src/schema.sql"))?;
    db.execute_batch(include_str!("src/catalog.sql"))?;

    let path = PathBuf::from(env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?);
    let mut out = File::create(path.join("declarations.rs"))?;
    let mut query = db.prepare(
        "SELECT name, sql FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*' ORDER BY name",
    )?;
    let entries = query.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut previous = None;
    writeln!(out, "&[")?;
    for (i, entry) in entries.take(257).enumerate() {
        let (name, sql) = entry?;
        if i >= 256 || previous.as_ref() == Some(&name) || name != name.to_ascii_lowercase() {
            return Err("unexpected workspace declaration count or name".into());
        }
        writeln!(out, "({name:?}, {sql:?}),")?;
        previous = Some(name);
    }
    writeln!(out, "]")?;
    Ok(())
}
