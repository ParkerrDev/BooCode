//! One-time import of a P3 SQLite snapshot into Slop tables.
//!
//! OUT appears only after every table has been written and synced.
//!
//! Usage: `store_import STATE_DB OUT` writes one KTB1 file per table into
//! the new directory OUT. Rowid tables without an integer primary key gain
//! a leading `rowid` column so the original order survives. Columns keep
//! their SQLite storage classes: integers, text, bytes (KTB1 tag 6) and
//! binary64 (tag 7). A column whose present values mix classes is refused.
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, OpenFlags, types::Value};
use rustix::fs::{RenameFlags, renameat_with};
use std::{
    fs,
    io::Write as _,
    os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _},
    path::Path,
    process::ExitCode,
};

const NULLABLE: u8 = 0x80;
const MAX_TABLES: usize = 4096;
const MAX_COLUMNS: usize = 64;
// The native reader uses one cell slot for every row and column pair.
const MAX_CELLS: usize = 6_291_456;

fn varint(out: &mut Vec<u8>, mut n: u64) {
    for _ in 0..10 {
        if n < 128 {
            out.push(u8::try_from(n).unwrap_or(0));
            return;
        }
        out.push(0x80 | u8::try_from(n & 127).unwrap_or(0));
        n >>= 7;
    }
}

fn zigzag(out: &mut Vec<u8>, v: i64) {
    varint(out, (v.cast_unsigned() << 1) ^ (v >> 63).cast_unsigned());
}

/// The canonical integer payload: shortest of plain, fixed, delta and runs.
fn integers(values: &[i64]) -> (u8, Vec<u8>) {
    let mut plain = Vec::new();
    for &v in values {
        zigzag(&mut plain, v);
    }
    let fixed_len = values.len().saturating_mul(8);
    let mut best = if fixed_len < plain.len() {
        (3, values.iter().flat_map(|v| v.to_le_bytes()).collect())
    } else {
        (1, plain)
    };
    let (Some(&first), true) = (values.first(), values.len() > 1) else {
        return best;
    };
    let mut delta = Vec::new();
    zigzag(&mut delta, first);
    let mut runs = delta.clone();
    let (mut step, mut count, mut previous) = (None::<i64>, 0u64, first);
    for &v in values.iter().skip(1) {
        let Some(difference) = v.checked_sub(previous) else {
            return best;
        };
        zigzag(&mut delta, difference);
        if step != Some(difference) {
            if let Some(s) = step {
                varint(&mut runs, count);
                zigzag(&mut runs, s);
            }
            (step, count) = (Some(difference), 0);
        }
        previous = v;
        count = count.saturating_add(1);
    }
    varint(&mut runs, count);
    zigzag(&mut runs, step.unwrap_or(0));
    for candidate in [(4, delta), (5, runs)] {
        if candidate.1.len() < best.1.len() {
            best = candidate;
        }
    }
    best
}

/// Text (tag 2) and bytes (tag 6) share the per-column dictionary scheme.
fn literals(out: &mut Vec<u8>, values: &[&[u8]]) -> Result<()> {
    let mut seen: std::collections::HashMap<&[u8], u64> = std::collections::HashMap::new();
    for &value in values {
        if let Some(&index) = seen.get(value) {
            varint(
                out,
                index
                    .checked_mul(2)
                    .context("dictionary")?
                    .saturating_add(1),
            );
        } else {
            let next = u64::try_from(seen.len())?;
            seen.insert(value, next);
            varint(
                out,
                u64::try_from(value.len())?
                    .checked_mul(2)
                    .context("literal")?,
            );
            out.extend_from_slice(value);
        }
    }
    Ok(())
}

fn class(value: &Value) -> u8 {
    match value {
        Value::Null => 0,
        Value::Integer(_) => 1,
        Value::Text(_) => 2,
        Value::Blob(_) => 6,
        Value::Real(_) => 7,
    }
}

fn payload(tag: u8, present: &[&Value]) -> Result<(u8, Vec<u8>)> {
    let mut out = Vec::new();
    match tag {
        1 => {
            let ints: Vec<i64> = present
                .iter()
                .filter_map(|v| match v {
                    Value::Integer(i) => Some(*i),
                    _ => None,
                })
                .collect();
            return Ok(integers(&ints));
        }
        2 | 6 => {
            let bytes: Vec<&[u8]> = present
                .iter()
                .filter_map(|v| match v {
                    Value::Text(s) => Some(s.as_bytes()),
                    Value::Blob(b) => Some(b.as_slice()),
                    _ => None,
                })
                .collect();
            literals(&mut out, &bytes)?;
        }
        7 => {
            for v in present {
                if let Value::Real(f) = v {
                    out.extend_from_slice(&f.to_bits().to_le_bytes());
                }
            }
        }
        _ => bail!("unknown storage class"),
    }
    Ok((tag, out))
}

fn column(out: &mut Vec<u8>, table: &str, name: &str, cells: &[Value]) -> Result<()> {
    out.push(u8::try_from(name.len())?);
    out.extend_from_slice(name.as_bytes());
    let present: Vec<&Value> = cells.iter().filter(|v| class(v) != 0).collect();
    let Some(first) = present.first() else {
        out.push(0);
        return Ok(());
    };
    let tag = class(first);
    for v in &present {
        ensure!(class(v) == tag, "{table}.{name} mixes storage classes");
        if let Value::Text(s) = v {
            ensure!(!s.contains('\0'), "{table}.{name} holds text with NUL");
        }
    }
    let (tag, body) = payload(tag, &present)?;
    if present.len() == cells.len() {
        out.push(tag);
    } else {
        out.push(tag | NULLABLE);
        let mut bitmap = vec![0u8; cells.len().div_ceil(8)];
        for (row, cell) in cells.iter().enumerate() {
            if class(cell) != 0
                && let Some(byte) = bitmap.get_mut(row / 8)
            {
                *byte |= 1 << (row % 8);
            }
        }
        out.extend_from_slice(&bitmap);
    }
    out.extend_from_slice(&body);
    Ok(())
}

fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && name.len() <= 64
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

struct Shape {
    names: Vec<String>,
    select: String,
}

fn shape(db: &Connection, table: &str) -> Result<Shape> {
    let mut info = db.prepare(&format!(
        "SELECT name,type,pk,hidden FROM pragma_table_xinfo('{table}')"
    ))?;
    let cols: Vec<(String, String, i64)> = info
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)?))
        })?
        .take(MAX_COLUMNS)
        .map(|entry| {
            let (name, kind, pk, hidden) = entry?;
            ensure!(hidden == 0, "{table} has a hidden or generated column");
            Ok((name, kind, pk))
        })
        .collect::<Result<_>>()?;
    ensure!(
        !cols.is_empty() && cols.len() < MAX_COLUMNS,
        "{table} has an unsupported column count"
    );
    let keys: Vec<&(String, String, i64)> = cols.iter().filter(|c| c.2 > 0).collect();
    let rowid = db
        .prepare(&format!("SELECT rowid FROM \"{table}\" LIMIT 0"))
        .is_ok();
    let alias = keys.len() == 1 && keys.iter().all(|c| c.1.eq_ignore_ascii_case("INTEGER"));
    let mut names: Vec<String> = cols.iter().map(|c| c.0.clone()).collect();
    for name in &names {
        ensure!(
            valid_name(name),
            "{table} has a column name Slop tables refuse"
        );
    }
    let quoted: Vec<String> = names.iter().map(|n| format!("\"{n}\"")).collect();
    let mut sorted: Vec<&(String, String, i64)> = keys.clone();
    sorted.sort_by_key(|c| c.2);
    let order = if rowid {
        "rowid".to_owned()
    } else {
        sorted
            .iter()
            .map(|c| format!("\"{}\"", c.0))
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut fields = quoted.join(",");
    if rowid && !alias {
        ensure!(
            !names.iter().any(|n| n == "rowid"),
            "{table} already names a rowid column"
        );
        names.insert(0, "rowid".to_owned());
        fields = format!("rowid,{fields}");
    }
    let select = format!("SELECT {fields} FROM \"{table}\" ORDER BY {order}");
    Ok(Shape { names, select })
}

fn export(db: &Connection, table: &str) -> Result<Vec<u8>> {
    let shape = shape(db, table)?;
    let width = shape.names.len();
    let mut columns: Vec<Vec<Value>> = vec![Vec::new(); width];
    let mut stmt = db.prepare(&shape.select)?;
    let mut rows = stmt.query([])?;
    let limit = MAX_CELLS.checked_div(width).context("empty table schema")?;
    for i in 0..=limit {
        let Some(row) = rows.next()? else { break };
        ensure!(i < limit, "{table} exceeds the Slop cell limit");
        for (i, cells) in columns.iter_mut().enumerate() {
            cells.push(row.get::<_, Value>(i)?);
        }
    }
    let count = columns.first().map_or(0, Vec::len);
    let mut out = b"KTB1".to_vec();
    out.push(u8::try_from(width)?);
    varint(&mut out, u64::try_from(count)?);
    for (name, cells) in shape.names.iter().zip(&columns) {
        column(&mut out, table, name, cells)?;
    }
    let crc = crc32_table();
    let sum = crc32(&crc, &out);
    out.extend_from_slice(&sum.to_le_bytes());
    Ok(out)
}

fn crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    for (n, slot) in (0u32..).zip(table.iter_mut()) {
        let mut c = n;
        for _ in 0..8 {
            c = if c & 1 == 1 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *slot = c;
    }
    table
}

fn crc32(table: &[u32; 256], data: &[u8]) -> u32 {
    let mut c = u32::MAX;
    for &b in data {
        let index = usize::from(u8::try_from((c ^ u32::from(b)) & 0xff).unwrap_or(0));
        c = table.get(index).copied().unwrap_or(0) ^ (c >> 8);
    }
    !c
}

fn tables(db: &Connection) -> Result<Vec<String>> {
    let names = db
        .prepare(
            "SELECT name FROM sqlite_schema
             WHERE type='table' AND lower(name) NOT GLOB 'sqlite_*' ORDER BY name",
        )?
        .query_map([], |r| r.get(0))?
        .take(MAX_TABLES.saturating_add(1))
        .collect::<rusqlite::Result<Vec<String>>>()?;
    ensure!(names.len() <= MAX_TABLES, "too many tables to import");
    ensure!(!names.is_empty(), "no tables to import");
    Ok(names)
}

fn write_image(db: &Connection, dir: &Path, table: &str) -> Result<()> {
    ensure!(valid_name(table), "unsupported table name for Slop");
    let bytes = export(db, table)?;
    let path = dir.join(format!("{table}.ktb"));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    Ok(())
}

fn import(source: &Path, out: &Path) -> Result<()> {
    let mut db = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let snapshot = db.transaction()?;
    omarchycode::checked_workspace_version(&snapshot)?;
    let names = tables(&snapshot)?;
    omarchycode::check_import_schema(&snapshot, &names)?;
    let leaf = out.file_name().context("OUT must be a new directory")?;
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let directory = fs::File::open(parent)?;
    ensure!(
        matches!(out.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound),
        "OUT must be a new directory"
    );
    let stage = tempfile::Builder::new()
        .prefix(".p3-import-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(parent)?;
    for table in &names {
        write_image(&snapshot, stage.path(), table)?;
    }
    snapshot.commit()?;
    fs::File::open(stage.path())?.sync_all()?;
    let start = stage
        .path()
        .file_name()
        .context("missing staging directory")?;
    renameat_with(&directory, start, &directory, leaf, RenameFlags::NOREPLACE)
        .context("could not publish import without replacing OUT")?;
    let _ = stage.keep();
    directory
        .sync_all()
        .context("import published but parent sync failed")?;
    Ok(())
}

fn main() -> Result<ExitCode> {
    let mut args = std::env::args_os().skip(1);
    let (Some(source), Some(out), None) = (args.next(), args.next(), args.next()) else {
        bail!("usage: store_import STATE_DB OUT");
    };
    match import(Path::new(&source), Path::new(&out)) {
        Ok(()) => Ok(ExitCode::SUCCESS),
        Err(error) if matches!(error.downcast_ref(), Some(omarchycode::Error::Incompatible)) => {
            writeln!(std::io::stderr().lock(), "{error}")?;
            Ok(ExitCode::from(omarchycode::INCOMPATIBLE_EXIT))
        }
        Err(error) => Err(error),
    }
}
