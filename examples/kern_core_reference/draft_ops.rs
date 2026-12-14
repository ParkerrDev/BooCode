//! Local draft decisions with explicit expiry and stale editor states.
use crate::{
    Cases,
    workspace::{Workspace, observe},
};
use anyhow::Result;
use omarchycode::drafts::DraftOp;
use rusqlite::params;
use std::{fmt::Write, path::Path};

type Input<'a> = [&'a str; 8];

fn seed(w: &Workspace, fields: Input<'_>) -> Result<()> {
    let [_, current, kind, prior, expiry, _, _, _] = fields;
    w.db.execute_batch(
        "DELETE FROM draft_undo; DELETE FROM project_drafts;
        DELETE FROM sqlite_sequence WHERE name='project_drafts';",
    )?;
    if !current.is_empty() {
        w.db.execute(
            "INSERT INTO project_drafts(project,draft,body) VALUES(1,'live',?)",
            [current],
        )?;
    }
    if kind != "none" {
        let replacement = (kind == "edit").then_some("live");
        w.db.execute(
            "INSERT INTO draft_undo(project,original,replacement,family,body,expires)
            VALUES(1,'retired',?,'family',?,unixepoch()+?)",
            params![replacement, prior, expiry.parse::<i64>()?],
        )?;
    }
    Ok(())
}

fn run(w: &Workspace, cases: &mut Cases, fields: Input<'_>) -> Result<()> {
    seed(w, fields)?;
    let [op, _, _, _, _, target, new, before] = fields;
    let id = target.to_owned();
    let body = new.to_owned();
    let command = match op {
        "save" => DraftOp::Save { body },
        "edit" => DraftOp::Edit { id, body },
        "remove" => DraftOp::Remove { id },
        "forget" => DraftOp::Forget { id },
        "undo" => DraftOp::Undo { id },
        _ => DraftOp::List {
            before: before.parse()?,
        },
    };
    let result = observe(w.store.manage_drafts(1, command), |page| {
        let mut out = match page.undo {
            None => "none".into(),
            Some(u) => format!("{} {}", u.id, u8::from(u.edit)),
        };
        for row in page.rows {
            write!(out, "\n{}:{}:{}", row.seq, row.body.len(), row.body)?;
        }
        Ok(out)
    })?;
    cases.observed(fields, &result)
}

pub fn freeze(dir: &Path) -> Result<()> {
    let w = Workspace::new()?;
    let mut cases = Cases::default();
    for (kind, current) in [
        ("none", ""),
        ("none", "live text"),
        ("edit", "live text"),
        ("remove", ""),
    ] {
        for expiry in ["-1", "0", "600"] {
            for target in ["retired", "live", "missing"] {
                for op in ["edit", "remove", "undo", "forget"] {
                    run(
                        &w,
                        &mut cases,
                        [op, current, kind, "before", expiry, target, "new", "0"],
                    )?;
                }
            }
            for op in ["save", "edit"] {
                for new in ["", " \u{a0}", "x\0", "live text", "  日\n", "/brain"] {
                    run(
                        &w,
                        &mut cases,
                        [op, current, kind, "before", expiry, "live", new, "0"],
                    )?;
                }
            }
            for before in ["-1", "0", "1", "2"] {
                run(
                    &w,
                    &mut cases,
                    ["list", current, kind, "before", expiry, "live", "", before],
                )?;
            }
        }
    }
    cases.invalid(["edit", "a", "none", "", "0", "live", "b", "0"])?;
    cases.save(dir, "draft_op")?;
    Ok(())
}
