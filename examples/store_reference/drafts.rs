//! Explicit saves only. Record the page returned inside each Rust transaction.
use super::checkpoint;
use crate::{connect, text};
use anyhow::{Context, Result, ensure};
use omarchycode::{
    Store,
    drafts::{DraftOp, DraftPage},
};
use std::{collections::BTreeMap, fmt::Write as _, fs};

type Ids = BTreeMap<&'static str, String>;
// Command, project, target name or cursor, text, name for the newest save.
type Case = (&'static str, i64, &'static str, &'static str, &'static str);

const CASES: &[Case] = &[
    ("list", 1, "0", "", ""),
    ("list", 1, "3", "", ""),
    ("list", 1, "-1", "", ""),
    ("list", 9999, "0", "", ""),
    ("edit", 1, "root", "stale", ""),
    ("remove", 1, "left", "", ""),
    ("undo", 1, "left", "", "restored"),
    ("edit", 1, "restored", "split", "branch"),
    ("remove", 1, "right", "", ""),
    ("undo", 1, "restored", "", ""),
    ("forget", 1, "right", "", ""),
    ("undo", 1, "right", "", ""),
    ("save", 1, "", "", ""),
    ("save", 1, "", "\u{3000}\t", ""),
    ("save", 1, "", "nul\0", ""),
    ("save", 9999, "", "no project", ""),
    ("save", 1, "", "  note 😀\n", "one"),
    ("save", 1, "", "  note 😀\n", ""),
    ("save", 2, "", "  note 😀\n", "other"),
    ("edit", 2, "one", "wrong project", ""),
    ("remove", 2, "one", "", ""),
    ("edit", 1, "one", "  note 😀\n", ""),
    ("edit", 1, "one", " ", ""),
    ("edit", 1, "one", "replacement", "two"),
    ("edit", 1, "one", "stale", ""),
    ("undo", 2, "one", "", ""),
    ("save", 1, "", "another", "extra"),
    ("undo", 1, "one", "", "three"),
    ("undo", 1, "one", "", ""),
    ("remove", 1, "two", "", ""),
    ("remove", 1, "three", "", ""),
    ("remove", 1, "three", "", ""),
    ("remove", 2, "other", "", ""),
    ("undo", 1, "three", "", "four"),
    ("undo", 2, "other", "", "elsewhere"),
    ("edit", 1, "four", "another", "five"),
    ("edit", 1, "five", "again", "six"),
    ("undo", 1, "four", "", ""),
    ("forget", 1, "five", "", ""),
    ("forget", 1, "five", "", ""),
    ("list", 1, "0", "", ""),
];

fn page(out: &mut String, value: DraftPage) -> Result<()> {
    out.push_str("table drafts {\nseq id body parallel\n");
    ensure!(value.rows.len() <= 16);
    for row in value.rows.iter().take(16) {
        writeln!(
            out,
            "{} {} {} {}",
            row.seq,
            text(&row.id)?,
            text(&row.body)?,
            u8::from(row.parallel)
        )?;
    }
    out.push_str("}\ntable undo {\nid edit\n");
    if let Some(undo) = value.undo {
        writeln!(out, "{} {}", text(&undo.id)?, u8::from(undo.edit))?;
    }
    out.push_str("}\n");
    Ok(())
}

fn run(
    store: &Store,
    case: Case,
    ids: &mut Ids,
    calls: &mut String,
    pages: &mut String,
) -> Result<bool> {
    let (op, project, target, body, alias) = case;
    let id = ids
        .get(target)
        .map_or_else(|| target.to_owned(), Clone::clone);
    write!(calls, "drafts {project} {op}")?;
    if !id.is_empty() {
        write!(calls, " {id}")?;
    }
    calls.push('\t');
    for byte in body.bytes().take(131_073) {
        write!(calls, "{byte:02x}")?;
    }
    let action = match op {
        "list" => DraftOp::List {
            before: id.parse()?,
        },
        "save" => DraftOp::Save { body: body.into() },
        "edit" => DraftOp::Edit {
            id,
            body: body.into(),
        },
        "remove" => DraftOp::Remove { id },
        "undo" => DraftOp::Undo { id },
        "forget" => DraftOp::Forget { id },
        _ => anyhow::bail!("unknown fixture operation"),
    };
    match store.manage_drafts(project, action) {
        Ok(value) => {
            if !alias.is_empty() {
                let row = value.rows.first().context("expected a new draft")?;
                ensure!(ids.insert(alias, row.id.clone()).is_none());
            }
            page(pages, value)?;
            writeln!(calls, "\tok")?;
            Ok(true)
        }
        Err(error) => {
            ensure!(alias.is_empty(), "{error}");
            writeln!(calls, "\t{error}")?;
            Ok(false)
        }
    }
}

pub(super) fn freeze(store: &Store) -> Result<()> {
    let home = store.directory();
    let db = connect(home)?;
    let mut ids = Ids::new();
    // Two offline siblings have already replaced the same immutable save.
    for (key, name, body) in [
        (1, "root", None),
        (2, "left", Some("Linux")),
        (3, "right", Some("Mac")),
    ] {
        let id = format!("{key:032x}");
        db.execute(
            "INSERT INTO project_drafts(project,draft,body) VALUES(1,?,?)",
            rusqlite::params![id, body],
        )?;
        if body.is_some() {
            db.execute(
                "INSERT INTO draft_families VALUES(?,?)",
                [&id, ids.get("root").context("root")?],
            )?;
        }
        ids.insert(name, id);
    }
    checkpoint(home, &db, "draft-00.db")?;
    let mut calls = String::new();
    let mut pages = String::new();
    for (i, case) in CASES.iter().copied().enumerate() {
        let version = || db.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0));
        let before = version()?;
        if run(store, case, &mut ids, &mut calls, &mut pages)? {
            let index = i.checked_add(1).context("case index")?;
            checkpoint(home, &db, &format!("draft-{index:02}.db"))?;
        } else {
            ensure!(before == version()?, "rejected draft operation committed");
        }
    }
    fs::write(home.join("draft-calls"), calls)?;
    fs::write(home.join("draft-pages"), pages)?;
    Ok(())
}
