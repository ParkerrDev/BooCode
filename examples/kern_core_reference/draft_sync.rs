//! Import an actual peer page, then observe the committed rows even on rejection.
use crate::{
    Cases,
    workspace::{Workspace, observe},
};
use anyhow::{Context, Result, ensure};
use omarchycode::drafts::Change;
use rusqlite::params;
use std::{fmt::Write, path::Path};

const ID: &str = "0123456789abcdef0123456789ABCDEF";
const OTHER: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const FAMILY: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
type Row<'a> = [&'a str; 5];

fn state(w: &Workspace, out: &mut String) -> Result<()> {
    let mut stmt=w.db.prepare("SELECT seq,project,draft,body,family FROM project_drafts LEFT JOIN draft_families USING(draft) ORDER BY seq LIMIT 35")?;
    let mut rows = stmt.query([])?;
    for _ in 0..35 {
        let Some(row) = rows.next()? else { break };
        let body: Option<String> = row.get(3)?;
        let family: Option<String> = row.get(4)?;
        write!(
            out,
            "\n{} {} {} {} ",
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
            family.as_deref().unwrap_or("-")
        )?;
        match body {
            Some(text) => write!(out, "{}:{text}", text.len())?,
            None => out.push('-'),
        }
    }
    Ok(())
}

fn page(w: &Workspace, cases: &mut Cases, header: Row<'_>, rows: &[Row<'_>]) -> Result<()> {
    let [after, owner, id, body, family] = header;
    w.db.execute_batch(
        "DELETE FROM project_drafts; DELETE FROM sqlite_sequence WHERE name='project_drafts';",
    )?;
    if owner != "0" {
        w.db.execute(
            "INSERT INTO project_drafts(project,draft,body) VALUES(?,?,?)",
            params![owner.parse::<i64>()?, id, body.strip_prefix('=')],
        )?;
        if family != "-" {
            w.db.execute("INSERT INTO draft_families VALUES(?,?)", [id, family])?;
        }
    }
    let shared = w.store.draft_projects()?;
    let mut changes = Vec::<Change>::new();
    ensure!(rows.len() <= 33);
    let mut input = [""; 170];
    input
        .get_mut(..5)
        .context("header")?
        .copy_from_slice(&header);
    for (row, slot) in rows
        .iter()
        .zip(input.as_chunks_mut::<5>().0.iter_mut().skip(1))
    {
        let [seq, project, key, text, parent] = *row;
        slot.copy_from_slice(row);
        let name = match project {
            "1" => "Alpha",
            "2" => "Beta",
            _ => "Missing",
        };
        // Change has private fields. Use the peer's actual wire decoder.
        changes.push(serde_json::from_value(serde_json::json!({
            "seq":seq.parse::<i64>()?, "project":blake3::hash(name.as_bytes()).to_hex().to_string(),
            "id":key, "body":text.strip_prefix('='), "family":(parent!="-").then_some(parent)
        }))?);
    }
    let mut result = observe(
        w.store.import_drafts(&shared, after.parse()?, &changes),
        |next| Ok(next.to_string()),
    )?;
    state(w, &mut result)?;
    cases.observed(input, &result)
}

const EMPTY: Row<'static> = ["0", "0", "", "-", "-"];

fn limits(w: &Workspace, cases: &mut Cases) -> Result<()> {
    let keys: Vec<_> = (1..=33).map(|n| format!("{n:032x}")).collect();
    let seq: Vec<_> = (1..=33).map(|n| n.to_string()).collect();
    for n in [0, 1, 16, 31, 32, 33] {
        let rows: Vec<_> = seq
            .iter()
            .zip(&keys)
            .take(n)
            .map(|(s, id)| [s.as_str(), "1", id.as_str(), "=x", FAMILY])
            .collect();
        page(w, cases, EMPTY, &rows)?;
    }
    let big = format!("={}", "🦀".repeat(32768));
    for tail in ["-", "=a", "=", "=\0"] {
        page(
            w,
            cases,
            EMPTY,
            &[
                ["1", "1", ID, &big, "-"],
                ["2", "1", OTHER, &big, "-"],
                ["3", "1", FAMILY, &big, "-"],
                ["4", "1", ID, tail, "-"],
            ],
        )?;
    }
    page(w, cases, EMPTY, &[["1", "1", ID, &format!("{big}x"), "-"]])?;
    Ok(())
}

pub fn freeze(dir: &Path) -> Result<()> {
    let w = Workspace::new()?;
    let mut cases = Cases::default();
    let row = ["2", "1", ID, "=old", "-"];
    for old in [
        EMPTY,
        ["0", "1", ID, "=old", "-"],
        ["0", "1", ID, "=old", FAMILY],
        ["0", "1", ID, "-", "-"],
        ["0", "2", ID, "=old", "-"],
    ] {
        for body in ["-", "=old", "=new", "=", "=\u{3000}", "=x\0"] {
            for family in ["-", ID, OTHER, FAMILY, "", "bad"] {
                page(&w, &mut cases, old, &[["2", "1", ID, body, family]])?;
            }
        }
    }
    for after in ["-1", "0", "1", "2", "3"] {
        page(&w, &mut cases, [after, "0", "", "-", "-"], &[row])?;
    }
    for key in [
        "",
        &"a".repeat(31),
        &"a".repeat(33),
        &"g".repeat(32),
        &"é".repeat(16),
        OTHER,
    ] {
        page(&w, &mut cases, EMPTY, &[["1", "1", key, "=old", "-"]])?;
        page(&w, &mut cases, EMPTY, &[["1", "1", ID, "=old", key]])?;
    }
    for last in [
        row,
        ["1", "1", OTHER, "=next", "-"],
        ["3", "1", ID, "=old", OTHER],
        ["3", "1", ID, "-", "-"],
        ["3", "1", ID, "=conflict", "-"],
        ["3", "2", ID, "-", "-"],
        ["3", "3", OTHER, "=next", "-"],
        ["3", "1", OTHER, "=next", "-"],
    ] {
        page(&w, &mut cases, EMPTY, &[row, last])?;
    }
    limits(&w, &mut cases)?;
    cases.invalid([""; 170])?;
    cases.save(dir, "draft_sync")?;
    Ok(())
}
