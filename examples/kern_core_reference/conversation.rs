//! Freeze decisions through the Rust API. No providers or live turns run.
use crate::{
    Cases,
    workspace::{Workspace, observe},
};
use anyhow::{Context, Result, ensure};
use omarchycode::{MAX_PROMPT_BYTES, MAX_REPLY_BYTES, SEND_GRACE, local_prompt, validate_body};
use rusqlite::params;
use std::{path::Path, time::Duration};

type Request<'a> = [&'a str; 8];

fn thread(w: &Workspace, title: &str, status: &str, project: i64) -> Result<i64> {
    w.db.execute(
        "INSERT INTO threads(project,provider,title,status) VALUES(?,'Example',?,?)",
        params![project, title, status],
    )?;
    Ok(w.db.last_insert_rowid())
}

fn message(w: &Workspace, owner: i64, role: &str, body: &str) -> Result<i64> {
    w.db.execute(
        "INSERT INTO messages(thread,role,body) VALUES(?,?,?)",
        params![owner, role, body],
    )?;
    Ok(w.db.last_insert_rowid())
}

fn request(w: &Workspace, cases: &mut Cases, fields: Request<'_>) -> Result<()> {
    decision(w, cases, fields, 0, "Original")
}

fn decision(
    w: &Workspace,
    cases: &mut Cases,
    fields: Request<'_>,
    current: i64,
    title: &str,
) -> Result<()> {
    let [op, status, role, expected, prior, old, new, stack] = fields;
    let (owner, id) = seed(w, fields, current, title)?;
    let version = if expected == "-" {
        None
    } else {
        Some(expected.parse::<i64>()?)
    };
    let replacement = new.strip_prefix('=');
    let result = if matches!(op, "branch" | "retry") {
        let fork = w.store.branch(id, version, replacement, op == "retry");
        observe(fork, |fork| describe_branch(w, owner, fork))?
    } else {
        let edit = match (op, version) {
            ("redo", _) => w.store.redo(id, version),
            (_, Some(v)) => w.store.revise_if_unchanged(id, v, replacement),
            (_, None) => match replacement {
                Some(text) => w.store.edit(id, text),
                None => w.store.undo(id),
            },
        };
        observe(edit, |()| {
            let row = w.store.messages(owner)?.pop().context("edited")?;
            ensure!(
                row.body == replacement.unwrap_or(if op == "redo" { "later" } else { "earlier" })
            );
            Ok(format!(
                "{} {} {}",
                row.version,
                u8::from(row.can_redo),
                w.store.thread_by_id(owner)?.title
            ))
        })?
    };
    let undo = if stack == "undo" { "earlier" } else { "" };
    let redo = if stack == "redo" { "later" } else { "" };
    cases.observed(
        [
            op,
            status,
            role,
            expected,
            prior,
            old,
            new,
            undo,
            redo,
            &current.to_string(),
            title,
        ],
        &result,
    )
}

fn describe_branch(w: &Workspace, owner: i64, fork: omarchycode::BranchStart) -> Result<String> {
    let action = w
        .store
        .branches(owner, owner)?
        .pop()
        .context("new branch")?
        .action;
    let rows = w.store.messages(fork.thread)?;
    let title = w.store.thread_by_id(fork.thread)?.title;
    Ok(format!(
        "{action} {} {title}\n{}",
        rows.len(),
        fork.prompt.unwrap_or_default()
    ))
}

fn edits(w: &Workspace, cases: &mut Cases) -> Result<()> {
    for role in ["user", "assistant", "error"] {
        for status in ["running", "idle", "failed", "stopped"] {
            for expected in ["-", "0", "1"] {
                for (op, new) in [
                    ("edit", "=changed"),
                    ("undo", "-"),
                    ("redo", "-"),
                    ("branch", "-"),
                    ("branch", "=old"),
                    ("branch", "=changed"),
                    ("retry", "-"),
                    ("retry", "=changed"),
                ] {
                    request(
                        w,
                        cases,
                        [op, status, role, expected, "prior", "old", new, "-"],
                    )?;
                }
            }
        }
        replacements(w, cases, role)?;
    }
    for op in ["branch", "edit", "retry"] {
        for expected in ["0", "-", "7", "8", "-1"] {
            decision(
                w,
                cases,
                [op, "idle", "user", expected, "-", "old", "=new", "-"],
                7,
                "Kept",
            )?;
        }
    }
    for (role, limit) in [("user", MAX_PROMPT_BYTES), ("assistant", MAX_REPLY_BYTES)] {
        let at = format!("={}", "🦀".repeat(limit.div_euclid(4)));
        for text in [&at, &format!("{at}a")] {
            request(
                w,
                cases,
                ["edit", "idle", role, "0", "-", "before", text, "-"],
            )?;
        }
    }
    Ok(())
}

fn titles(w: &Workspace, cases: &mut Cases) -> Result<()> {
    for title in [
        " \u{a0}hello  \r\nworld ",
        "a\rb",
        "a\r\r\nb",
        "a\u{2028}b",
        " \n\r\n日\u{3000}",
        "a  \nb  ",
        "a\u{0301}",
        "a\t \r",
        "\u{200b}",
    ] {
        request(
            w,
            cases,
            [
                "edit",
                "idle",
                "user",
                "-",
                "-",
                "before",
                &format!("={title}"),
                "-",
            ],
        )?;
    }
    for n in [71, 72, 73] {
        for c in ["a", "é", "日", "🦀", "e\u{301}"] {
            request(
                w,
                cases,
                [
                    "edit",
                    "idle",
                    "user",
                    "0",
                    "-",
                    "before",
                    &format!("=  {}\r\nz", c.repeat(n)),
                    "-",
                ],
            )?;
        }
    }
    Ok(())
}

fn snapshots(w: &Workspace, dir: &Path) -> Result<()> {
    let mut cases = Cases::default();
    for mode in [
        "single", "same", "other", "project", "folder", "empty", "missing",
    ] {
        for n in [1, 90, 93, 94, 95, 96, 97] {
            let left = "日".repeat(n);
            let right = "🦀x\nend";
            let a = thread(w, &left, "running", 1)?;
            let b = thread(w, right, "idle", if mode == "project" { 2 } else { 1 })?;
            if mode != "empty" {
                message(w, a, "user", "a")?;
            }
            if mode != "missing" {
                message(w, b, "user", "b")?;
            }
            if mode == "folder" {
                w.db.execute(
                    "INSERT INTO thread_folders(thread,path) VALUES(?,'different')",
                    [b],
                )?;
            }
            let second = match mode {
                "single" => None,
                "same" => Some(a),
                _ => Some(b),
            };
            let result = observe(w.store.snapshot_branch(a, second), |fork| {
                Ok(w.store.thread_by_id(fork.thread)?.title)
            })?;
            cases.observed([mode, &left, right], &result)?;
        }
    }
    cases.invalid(["other", "a", "b"])?;
    cases.save(dir, "snapshot_title")?;
    Ok(())
}

// Deterministic projection of submit_draft, release_due and escape_turn.
// Time is elapsed since submission. No sleeps, persistence or dispatch.
fn grace(dir: &Path) -> Result<()> {
    let mut cases = Cases::default();
    for body in [
        "",
        "\u{3000}",
        "a\0b",
        "go",
        " /brain\tgo",
        "/github",
        "/githubx",
        "\u{a0}/brain\u{85}ok",
    ] {
        for files in ["0", "1"] {
            for event in ["tick", "escape", "submit", "closed"] {
                for ms in [0, 2999, 3000, 3001, u64::MAX] {
                    let result = observe(validate_body(body), |()| {
                        if local_prompt(body) {
                            return Ok(if files == "0" {
                                "local"
                            } else {
                                "Clear attachments with Ctrl+C first"
                            }
                            .into());
                        }
                        let left = SEND_GRACE.saturating_sub(Duration::from_millis(ms));
                        Ok(match event {
                            "escape" => "restore".into(),
                            "closed" => "paused".into(),
                            "submit" => "dispatch".into(),
                            _ if left.is_zero() => "dispatch".into(),
                            _ => format!("hold {}", left.as_millis()),
                        })
                    })?;
                    cases.observed([body, files, event, &ms.to_string()], &result)?;
                }
            }
        }
    }
    cases.invalid(["go", "0", "tick", "2999"])?;
    cases.save(dir, "send_grace")?;
    Ok(())
}

pub fn freeze(dir: &Path) -> Result<()> {
    let w = Workspace::new()?;
    let mut cases = Cases::default();
    titles(&w, &mut cases)?;
    edits(&w, &mut cases)?;
    cases.invalid([
        "edit", "idle", "user", "0", "-", "old", "=new", "", "", "0", "old",
    ])?;
    cases.save(dir, "message_action")?;
    snapshots(&w, dir)?;
    grace(dir)
}

fn replacements(w: &Workspace, cases: &mut Cases, role: &str) -> Result<()> {
    for op in ["undo", "redo", "edit"] {
        for stack in ["undo", "redo"] {
            request(
                w,
                cases,
                [
                    op,
                    "idle",
                    role,
                    "0",
                    "-",
                    "old",
                    if op == "edit" { "=new" } else { "-" },
                    stack,
                ],
            )?;
        }
    }
    for op in ["edit", "branch", "retry"] {
        for new in [
            "=",
            "=old",
            "=\u{2003}",
            "=ab\0",
            "= /brain\nrun",
            "=/githubX",
            "=a\r\nb",
        ] {
            request(w, cases, [op, "idle", role, "0", "-", "old", new, "-"])?;
        }
    }
    for prior in [
        "-",
        "",
        " \u{3000}",
        "/github go",
        "\u{85}/brain",
        "a\0b",
        "ok",
    ] {
        for new in ["-", "=old", "=other"] {
            request(
                w,
                cases,
                ["retry", "idle", role, "0", prior, "old", new, "-"],
            )?;
        }
    }
    Ok(())
}

fn seed(w: &Workspace, fields: Request<'_>, current: i64, title: &str) -> Result<(i64, i64)> {
    let [_, status, role, _, prior, old, _, stack] = fields;
    let owner = thread(w, title, status, 1)?;
    if prior != "-" {
        message(w, owner, "user", prior)?;
    }
    let id = message(w, owner, role, old)?;
    if current > 0 {
        w.db.execute(
            "INSERT INTO message_versions(message,version) VALUES(?,?)",
            [id, current],
        )?;
    }
    if stack == "undo" {
        w.db.execute(
            "INSERT INTO revisions(message,body) VALUES(?,'earlier')",
            [id],
        )?;
    }
    if stack == "redo" {
        w.db.execute(
            "INSERT INTO redo_edits(message,body) VALUES(?,'later')",
            [id],
        )?;
    }
    Ok((owner, id))
}
