//! Freeze decisions through the Rust API. No providers or live turns run.
use crate::{
    Cases,
    workspace::{Workspace, observe},
};
use anyhow::{Context, Result, ensure};
use omarchycode::{MAX_PROMPT_BYTES, MAX_REPLY_BYTES, local_prompt, validate_body};
use rusqlite::params;
use std::{path::Path, time::Duration};

/// The app sends at once now. The port keeps the old rule as a fixture.
const SEND_GRACE: Duration = Duration::from_secs(3);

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
    let full = "日".repeat(MAX_PROMPT_BYTES.div_euclid(3)) + "aa";
    ensure!(full.len() == MAX_PROMPT_BYTES);
    for text in [&full, &format!("{full}x")] {
        let result = if text.len() > MAX_PROMPT_BYTES {
            "Shorten the recovered draft to 128 KiB before sending".to_owned()
        } else {
            validate_body(text)?;
            format!("hold {}", SEND_GRACE.as_millis())
        };
        cases.observed([text, "0", "tick", "0"], &result)?;
    }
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
    rewinds(&w, dir)?;
    traces(&w, dir)?;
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

fn rewind_case(w: &Workspace, cases: &mut Cases, fields: [&str; 8]) -> Result<()> {
    let [prior, tail, status, live, stopping, permission, stale, body] = fields;
    let (owner, prompt, turn) = seed_rewind(w, fields)?;

    let expected = omarchycode::RewindPoint {
        thread: owner,
        prompt: if stale == "prompt" { 0 } else { prompt },
        turn: if stale == "turn" {
            "other".into()
        } else {
            turn
        },
        revision: i64::from(stale == "revision"),
    };
    let preview = w
        .store
        .rewind_preview(owner)?
        .map_or_else(|| "-".into(), |(_, text)| text);
    let result = observe(
        w.store.rewind_checked(&expected, permission == "1"),
        |fork| {
            Ok(format!(
                "{} {}",
                w.store.messages(fork.id)?.len(),
                fork.title
            ))
        },
    )?;
    let after = w.store.inspect(owner)?;
    cases.observed(
        [
            prior,
            tail,
            status,
            live,
            stopping,
            permission,
            body,
            "Original",
            &prompt.to_string(),
            &expected.prompt.to_string(),
            &format!("{owner:032x}"),
            &expected.turn,
            "0",
            &expected.revision.to_string(),
        ],
        &format!(
            "{preview}\n{result}\n{} {}",
            u8::from(after.stopping),
            u8::from(after.openair_stop)
        ),
    )
}

fn rewinds(w: &Workspace, dir: &Path) -> Result<()> {
    let mut cases = Cases::default();
    let long = "🦀".repeat(97);
    for prior in ["0", "1"] {
        for tail in ["missing", "prompt", "reply", "error", "user"] {
            for stale in ["-", "prompt", "turn", "revision"] {
                rewind_case(
                    w,
                    &mut cases,
                    [prior, tail, "idle", "-", "0", "0", stale, &long],
                )?;
            }
            for live in ["-", "match", "different"] {
                for stopping in ["0", "1"] {
                    if live == "-" && stopping == "1" {
                        continue;
                    }
                    for permission in ["0", "1"] {
                        rewind_case(
                            w,
                            &mut cases,
                            [
                                prior, tail, "running", live, stopping, permission, "-", "  a\nb",
                            ],
                        )?;
                    }
                }
            }
        }
    }
    cases.invalid([
        "1", "reply", "idle", "-", "0", "1", "go", "Original", "2", "2", "abc", "abc", "0", "0",
    ])?;
    cases.save(dir, "rewind")?;
    Ok(())
}

fn seed_rewind(w: &Workspace, fields: [&str; 8]) -> Result<(i64, i64, String)> {
    let [prior, tail, status, live, stopping, _, _, body] = fields;
    let owner = thread(w, "Original", status, 1)?;
    if prior == "1" {
        message(w, owner, "user", "prior")?;
    }
    let prompt = message(w, owner, "user", body)?;
    let turn = format!("{owner:032x}");
    let reply = if tail == "reply" {
        Some(message(w, owner, "assistant", "answer")?)
    } else {
        None
    };
    if tail != "missing" {
        w.db.execute(
            "INSERT INTO reply_turns(thread,prompt,turn,reply) VALUES(?,?,?,?)",
            params![owner, prompt, turn, reply],
        )?;
    }
    if matches!(tail, "error" | "user") {
        message(w, owner, tail, "extra")?;
    }
    if live != "-" {
        let token = if live == "match" {
            turn.clone()
        } else {
            format!("other{owner}")
        };
        w.db.execute(
            "INSERT INTO live_turns(thread,turn,stopping,openair_stop) VALUES(?,?,?,1)",
            params![owner, token, stopping == "1"],
        )?;
    }
    Ok((owner, prompt, turn))
}

// Preserve the state after rejected commands too. Inputs are bounded by
// the 16 action slots, so both revision stacks are bounded by 16.
fn trace(w: &Workspace, cases: &mut Cases, role: &str, commands: [&str; 16]) -> Result<()> {
    use std::fmt::Write;
    let owner = thread(w, "Initial", "idle", 1)?;
    let id = message(w, owner, role, "Initial")?;
    let mut fields = [""; 18];
    fields
        .get_mut(..2)
        .context("trace header")?
        .copy_from_slice(&[role, "Initial"]);
    fields
        .get_mut(2..)
        .context("commands")?
        .copy_from_slice(&commands);
    let mut result = String::new();
    for cmd in commands {
        let change = match cmd {
            "undo" => w.store.undo(id),
            "redo" => w.store.redo(id, None),
            "stale" => w.store.revise_if_unchanged(id, -1, Some("changed")),
            text => w.store.edit(id, text),
        };
        let status = observe(change, |()| Ok("ok".into()))?;
        let row = w.store.messages(owner)?.pop().context("edited row")?;
        let title = w.store.thread_by_id(owner)?.title;
        let body = row.body;
        writeln!(
            result,
            "{status}\n{} {} {} {}:{body} {}:{title}",
            row.version,
            u8::from(row.edited),
            u8::from(row.can_redo),
            body.len(),
            title.len()
        )?;
    }
    cases.observed(fields, &result)
}

fn traces(w: &Workspace, dir: &Path) -> Result<()> {
    let mut cases = Cases::default();
    let mut rng = crate::cases::Rng::new(0x5eed_0031);
    for role in ["user", "assistant", "error"] {
        trace(
            w,
            &mut cases,
            role,
            [
                "first", "second", "third", "undo", "undo", "redo", "redo", "undo", "stale",
                "second", " ", "redo", "undo", "other", "redo", "undo",
            ],
        )?;
        for _ in 0..16 {
            let mut commands = [""; 16];
            for command in &mut commands {
                *command = rng.pick(&[
                    "undo",
                    "redo",
                    "undo",
                    "redo",
                    "stale",
                    "Initial",
                    "a",
                    "b",
                    "  日\r\nnext",
                    "\0",
                    "\u{3000}",
                ]);
            }
            trace(w, &mut cases, role, commands)?;
        }
    }
    cases.invalid([""; 18])?;
    cases.save(dir, "edit_trace")?;
    Ok(())
}
