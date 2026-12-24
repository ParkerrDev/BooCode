//! Local notification metadata only, in a fresh synthetic store.
use anyhow::{Context, Result, bail, ensure};
use omarchycode::{Store, incidents::Destination};
use rusqlite::{Connection, types::ValueRef};
use std::{fmt::Write, io::Write as _};

// Emit the exact Kern table row, replacing only fresh wall times with zero.
fn snapshot(db: &Connection, id: i64) -> Result<String> {
    let mut stmt = db.prepare("SELECT * FROM incidents WHERE id=?")?;
    ensure!(stmt.column_count() == 13);
    let mut rows = stmt.query([id])?;
    let Some(row) = rows.next()? else {
        bail!("missing incident")
    };
    let mut fields = Vec::with_capacity(13);
    for column in 0..13 {
        fields.push(match row.get_ref(column)? {
            ValueRef::Text(value) => serde_json::to_string(std::str::from_utf8(value)?)?,
            ValueRef::Integer(n) if (8..=9).contains(&column) && n > 1_000_000_000 => "0".into(),
            ValueRef::Integer(n) => n.to_string(),
            ValueRef::Null => "~".into(),
            _ => bail!("unexpected incident cell"),
        });
    }
    Ok(fields.join(" "))
}

fn result(out: &mut String, db: &Connection, value: omarchycode::Result<i64>) -> Result<()> {
    match value {
        Ok(id) => writeln!(out, "\t{}", snapshot(db, id)?)?,
        Err(error) => writeln!(out, "\t!{error}")?,
    }
    Ok(())
}

fn seed(out: &mut String, store: &Store, db: &Connection) -> Result<()> {
    store.capture_crash(40, "p3code", "11")?;
    store.capture_crash(41, "cap", "-")?;
    store.capture_crash(42, "editor", "SIGABRT")?;
    store.capture_crash(43, "editor", "6")?;
    db.execute(
        "INSERT INTO threads(id,project,provider) VALUES(1,1,'Claude')",
        [],
    )?;
    store.capture_fault("Provider", "Turn failed", Some(1))?;
    db.execute_batch(
        "UPDATE incidents SET first_seen=100,last_seen=101;
         UPDATE incidents SET source='Tasto' WHERE id=1;
         UPDATE incidents SET occurrences=2147483647 WHERE id=2;
         UPDATE incidents SET status='submitting' WHERE id=3;
         UPDATE incidents SET status='published' WHERE id=4;
         UPDATE incidents SET status='unconfirmed',repository='example/project',issue=87 WHERE id=5;",
    )?;
    for id in 1..=5 {
        writeln!(out, "seed\t{}", snapshot(db, id)?)?;
    }
    Ok(())
}

fn capture(out: &mut String, store: &Store, db: &Connection) -> Result<()> {
    let wide = "𐐀".repeat(64) + "tail";
    let clipped = " ".repeat(63) + "éextra";
    for (pid, exe, signal) in [
        (57, "/synthetic/private/editor", "SIGABRT"),
        (58, "editor", "SIGABRT"),
        (59, "/usr/share/omarchy/p3code", "11"),
        (60, "/synthetic/cap", "-"),
        (61, "/usr/bin/omarchy-menu", "64"),
        (62, "/usr/share/omarchy/tools/my() tool/", "SIG123"),
        (63, "/a/🦀  👋\nΔЖ.數_7-\t\u{202e}a", "-"),
        (64, "🚲", "01"),
        (65, "/a/../", "+1"),
        (66, "/a/editor//./", "SIGABRT"),
        (67, "", "1"),
        (68, "/usr/bin/omarchy", "11"),
        (69, "omarchycode-browser", "11"),
        (70, "mcp-lazy", "11"),
        (71, "tasto-desktop", "11"),
        (72, "pbraincode-remote", "11"),
        (73, wide.as_str(), "SIGABCDEFGHIJKL"),
        (i32::MAX.unsigned_abs(), clipped.as_str(), "00011"),
        (0, "invalid", "11"),
        (2_147_483_648, "invalid", "11"),
    ] {
        writeln_capture(out, store, db, (pid, exe, signal))?;
    }
    for signal in [
        "",
        "0",
        "65",
        "256",
        " 1",
        "SIG",
        "SIGABRT\nrun",
        "SIGa",
        "SIGABCDEFGHIJKLM",
    ] {
        writeln_capture(out, store, db, (90, "invalid", signal))?;
    }
    Ok(())
}

fn writeln_capture(
    out: &mut String,
    store: &Store,
    db: &Connection,
    (pid, exe, signal): (u32, &str, &str),
) -> Result<()> {
    write!(
        out,
        "capture-crash\t{pid}\t{}\t{}",
        serde_json::to_string(exe)?,
        serde_json::to_string(signal)?
    )?;
    result(out, db, store.capture_crash(pid, exe, signal))
}

fn cases() -> Result<String> {
    let tmp = tempfile::tempdir()?;
    let store = Store::at(tmp.path())?;
    let db = Connection::open(tmp.path().join("state.db"))?;
    let mut out = String::new();
    seed(&mut out, &store, &db)?;
    capture(&mut out, &store, &db)?;
    for (id, count) in [(6, 1), (6, 3), (6, 3), (3, 1), (4, 1), (5, 1), (99, 1)] {
        write!(out, "dismiss-incident\t{id}\t{count}")?;
        result(
            &mut out,
            &db,
            store.dismiss_incident(id, count).map(|()| id),
        )?;
    }
    writeln_capture(&mut out, &store, &db, (99, "editor", "SIGABRT"))?;
    for (dest, name) in [
        ("omarchy", " Panel\t!? "),
        ("p3code", "panel"),
        ("tasto", "panel"),
        ("boocode", "panel"),
        ("p3code", " \u{a0}"),
    ] {
        let target = if dest == "omarchy" {
            Destination::Omarchy
        } else {
            Destination::Code
        };
        write!(
            out,
            "suggest-incident\t{dest}\t{}",
            serde_json::to_string(name)?
        )?;
        result(&mut out, &db, store.suggest(target, name))?;
    }
    for (pid, exe) in [
        (100, "boocode"),
        (101, "/usr/share/omarchy/boocode-desktop"),
        (102, "/synthetic/boocode-remote"),
        (103, "boocode-desktop.old"),
        (104, "/usr/share/omarchy/boocode-helper"),
    ] {
        writeln_capture(&mut out, &store, &db, (pid, exe, "11"))?;
    }
    Ok(out)
}

// Four ranges per row keep the native table below Kern's 256-row limit.
fn alphanumeric() -> Result<String> {
    let mut out = String::from("table incident_write_alnum {\n  a b c d\n");
    let mut first = None;
    let mut ranges = Vec::with_capacity(1024);
    for code in 0..=0x10_ffff {
        let next = char::from_u32(code).is_some_and(char::is_alphanumeric);
        if next && first.is_none() {
            first = Some(code);
        } else if !next && let Some(start) = first.take() {
            let length = code.checked_sub(start).context("invalid Unicode range")?;
            let packed = u64::from(start).checked_shl(16).context("invalid offset")?;
            ensure!(ranges.len() < 1024);
            ranges.push(packed | u64::from(u16::try_from(length)?));
        }
    }
    for group in ranges.chunks(4).take(256) {
        let mut row = [0x11_0000_u64 << 16; 4];
        for (value, range) in row.iter_mut().zip(group) {
            *value = *range;
        }
        let [a, b, c, d] = row;
        writeln!(out, "  {a} {b} {c} {d}")?;
    }
    writeln!(out, "}}")?;
    Ok(out)
}

fn main() -> Result<()> {
    let out = if std::env::args().nth(1).as_deref() == Some("alphanumeric") {
        alphanumeric()?
    } else {
        cases()?
    };
    std::io::stdout().lock().write_all(out.as_bytes())?;
    Ok(())
}
