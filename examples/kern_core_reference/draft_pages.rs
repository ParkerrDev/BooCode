//! Read a local page or select a peer batch from the same synthetic rows.
use crate::{
    Cases,
    workspace::{Workspace, observe},
};
use anyhow::{Context, Result};
use rusqlite::params;
use std::{fmt::Write, path::Path};

fn read(
    w: &Workspace,
    cases: &mut Cases,
    rows: &[[&str; 3]],
    mode: &str,
    cursor: i64,
) -> Result<()> {
    let mut input = [""; 104];
    let number = cursor.to_string();
    input
        .get_mut(..2)
        .context("header")?
        .copy_from_slice(&[mode, &number]);
    for (row, slot) in rows
        .iter()
        .zip(input.get_mut(2..).context("rows")?.as_chunks_mut::<3>().0)
    {
        slot.copy_from_slice(row);
    }
    let result = if mode == "list" {
        observe(w.store.project_drafts(1, cursor), |page| {
            let mut out = String::new();
            for draft in page {
                writeln!(out, "{} {}", draft.seq, u8::from(draft.parallel))?;
            }
            Ok(out)
        })?
    } else {
        let shared = [blake3::hash(b"Alpha").to_hex().to_string()];
        observe(w.store.draft_changes(&shared, cursor), |page| {
            let mut out = String::new();
            for change in page {
                writeln!(out, "{}", change.seq)?;
            }
            Ok(out)
        })?
    };
    cases.observed(input, &result)
}

fn seed(w: &Workspace, rows: &[[&str; 3]]) -> Result<()> {
    w.db.execute_batch(
        "DELETE FROM project_drafts; DELETE FROM sqlite_sequence WHERE name='project_drafts';",
    )?;
    for (i, [project, body, family]) in rows.iter().take(34).enumerate() {
        let key = format!("{i:032x}");
        w.db.execute(
            "INSERT INTO project_drafts(project,draft,body) VALUES(?,?,?)",
            params![project.parse::<i64>()?, key, body.strip_prefix('=')],
        )?;
        if *family != "-" {
            w.db.execute("INSERT INTO draft_families VALUES(?,?)", [&key, *family])?;
        }
    }
    Ok(())
}

pub fn freeze(dir: &Path) -> Result<()> {
    let w = Workspace::new()?;
    let mut cases = Cases::default();
    let mut mixed = [["1", "=live", "-"]; 34];
    for (index, row) in [
        (0, ["1", "=first", "a"]),
        (33, ["1", "=last", "a"]),
        (2, ["1", "-", "b"]),
        (3, ["1", "=text", "b"]),
        (4, ["2", "=text", "b"]),
    ] {
        *mixed.get_mut(index).context("mixed")? = row;
    }
    for rows in [mixed, [["1", "=live", "-"]; 34]] {
        seed(&w, &rows)?;
        for cursor in [-1, 0, 1, 2, 5, 16, 17, 18, 32, 33, 34, 35, i64::MAX] {
            for mode in ["list", "export"] {
                read(&w, &mut cases, &rows, mode, cursor)?;
            }
        }
    }
    let big = format!("={}", "a".repeat(131_072));
    let rows = [
        ["1", big.as_str(), "-"],
        ["1", &big, "-"],
        ["1", &big, "-"],
        ["1", "-", "-"],
        ["1", "=x", "-"],
        ["1", "-", "-"],
    ];
    seed(&w, &rows)?;
    for cursor in [0, 1, 3, 4] {
        read(&w, &mut cases, &rows, "export", cursor)?;
    }
    cases.save(dir, "draft_pages")?;
    Ok(())
}
