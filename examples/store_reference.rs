//! Build a synthetic thread store and freeze the Rust store's answers for
//! the Kern store port. Never point this at a real data directory.
//!
//! Usage: `store_reference HOME OUT` creates HOME/state.db, then writes one
//! `<case>.out` file per case and `cases.txt` into OUT. Answers are Kern
//! table bodies: a header line, one line per row, text in JSON string
//! syntax, `~` for null and 0 or 1 for booleans.
#[path = "store_reference/revisions.rs"]
mod revisions;

use anyhow::{Context, Result, ensure};
use omarchycode::{Message, Store, Thread};
use rusqlite::{Connection, functions::FunctionFlags, params};
use std::{fmt::Write as _, fs, path::Path};

const THREADS: i64 = 60;
const ROUNDS: i64 = 40;
const BODIES: [&str; 12] = [
    "Plan the parser rewrite",
    "Ünïcödé ÄÖÜ äöü ß",
    "emoji 😀 and CJK 漢字",
    "quote \" and backslash \\ inside",
    "tab\tnewline\ncarriage\rreturn",
    "control \u{1} \u{1f} and DEL \u{7f}",
    "MiXeD CaSe NeEdLe",
    "percent % underscore _ star *",
    "  padded with spaces  ",
    "alpha beta gamma",
    "<b>markup</b> & entities &amp;",
    "a",
];
const TITLES: [&str; 8] = [
    "New thread",
    "Fix the parser",
    "Ünïcode title Ä",
    "Quote \" title \\ slash",
    "Tab\ttitle",
    "A title that is exactly seventy-two characters long, padded out to fit!",
    "alpha search",
    "",
];
const PROVIDERS: [&str; 4] = ["Codex", "Claude", "Grok", "OpenCode"];
const STATUSES: [&str; 4] = ["idle", "running", "failed", "stopped"];

fn pick<'a>(list: &[&'a str], index: i64) -> Result<&'a str> {
    let at = usize::try_from(index.rem_euclid(i64::try_from(list.len())?))?;
    list.get(at).copied().context("pick out of range")
}

fn connect(home: &Path) -> Result<Connection> {
    let db = Connection::open(home.join("state.db"))?;
    db.create_scalar_function("reusable", 1, FunctionFlags::SQLITE_UTF8, |ctx| {
        Ok(ctx
            .get_raw(0)
            .as_str()
            .is_ok_and(|body| omarchycode::validate_body(body).is_ok()))
    })?;
    db.pragma_update(None, "foreign_keys", true)?;
    Ok(db)
}

fn projects(db: &Connection) -> Result<()> {
    db.execute(
        "UPDATE projects SET name='alpha', roots='[\"/synthetic/alpha\"]' WHERE id=1",
        [],
    )?;
    db.execute(
        "INSERT INTO projects(id,name,roots) VALUES(2,'Beta Ünïcode NeEdLe','[\"/synthetic/beta\"]')",
        [],
    )?;
    db.execute(
        "UPDATE folder_identities SET path='/synthetic/alpha', identity='synthetic'",
        [],
    )?;
    Ok(())
}

fn threads(db: &Connection) -> Result<()> {
    for t in 1..=THREADS {
        let project = if t % 3 == 0 { 2 } else { 1 };
        let parent = (t % 7 == 0 && t > 7).then(|| t.saturating_sub(6));
        db.execute(
            "INSERT INTO threads(id,project,parent,title,provider,status) VALUES(?,?,?,?,?,?)",
            params![
                t,
                project,
                parent,
                pick(&TITLES, t)?,
                pick(&PROVIDERS, t)?,
                pick(&STATUSES, t.saturating_mul(3))?
            ],
        )?;
    }
    Ok(())
}

fn body(t: i64, r: i64) -> Result<String> {
    if t == 13 && r == 3 {
        return Ok(format!("long {}", "0123456789".repeat(2000)));
    }
    Ok(format!("{} #{t}.{r}", pick(&BODIES, t.saturating_add(r))?))
}

fn messages(db: &Connection) -> Result<()> {
    for r in 0..ROUNDS {
        for t in 1..=THREADS {
            if t == 5 || r >= t.saturating_mul(37) % 41 {
                continue;
            }
            let role = if t.saturating_add(r) % 9 == 8 {
                "error"
            } else if r % 2 == 0 {
                "user"
            } else {
                "assistant"
            };
            db.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?,?,?)",
                params![t, role, body(t, r)?],
            )?;
        }
    }
    db.execute(
        "INSERT INTO messages(thread,role,body) VALUES(7,'error','needle-only-in-error')",
        [],
    )?;
    Ok(())
}

fn thread_details(db: &Connection) -> Result<()> {
    for t in 1..=THREADS {
        if t % 3 == 1 {
            let model = format!("model-{}", t % 5);
            db.execute("INSERT INTO thread_models VALUES(?,?)", params![t, model])?;
        }
        if t % 6 == 1 {
            let level = pick(&["high", "low"], t)?;
            db.execute("INSERT INTO thread_effort VALUES(?,?)", params![t, level])?;
        }
        if t % 5 == 2 {
            db.execute("INSERT INTO thread_speed VALUES(?,'fast')", [t])?;
        }
        if t % 8 == 3 {
            let path = format!("/synthetic/alpha/sub{t}");
            db.execute("INSERT INTO thread_folders VALUES(?,?)", params![t, path])?;
        }
        links(db, t)?;
    }
    db.execute("INSERT INTO panes(position,thread) VALUES(0,2),(1,11)", [])?;
    Ok(())
}

fn links(db: &Connection, t: i64) -> Result<()> {
    if t % 4 != 1 {
        return Ok(());
    }
    let sql = "INSERT INTO github_links(thread,url,title) VALUES(?,?,?)";
    let base = "https://github.com/acme/repo";
    db.execute(sql, params![t, format!("{base}/pull/{t}"), "first"])?;
    db.execute(sql, params![t, format!("{base}/issues/{t}"), "issue"])?;
    if t % 8 == 1 {
        let later = t.saturating_add(100);
        db.execute(sql, params![t, format!("{base}/pull/{later}"), "later"])?;
    }
    Ok(())
}

fn message_details(db: &Connection) -> Result<()> {
    let ids: Vec<i64> = db
        .prepare("SELECT id FROM messages ORDER BY id")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in ids {
        if id % 17 == 0 {
            db.execute(
                "INSERT INTO revisions(message,body) VALUES(?,'before')",
                [id],
            )?;
            db.execute("INSERT INTO message_versions VALUES(?,2)", [id])?;
        } else if id % 23 == 0 {
            db.execute("INSERT INTO message_versions VALUES(?,1)", [id])?;
        }
        if id % 19 == 0 {
            db.execute(
                "INSERT INTO redo_edits(message,body) VALUES(?,'redo')",
                [id],
            )?;
        }
        if id % 29 == 0 {
            db.execute(
                "INSERT INTO attachments(message,source,name,mime,bytes,content)
                 VALUES(?,'synthetic','note.txt','text/plain',3,x'616263')",
                [id],
            )?;
        }
        if id % 31 == 0 {
            db.execute("INSERT INTO message_citations VALUES(?,'[]')", [id])?;
        }
        if id % 37 == 0 {
            db.execute("INSERT INTO organization_plans VALUES(?,'{}')", [id])?;
        }
    }
    Ok(())
}

// A parent, three handoff cutoffs, a grandchild, and sessions that must
// survive edits to other threads. Include an imported message and two redos.
fn edit_fixture(db: &Connection) -> Result<()> {
    db.execute_batch(
        "UPDATE projects SET source='project' WHERE id=1;
         UPDATE threads SET source='two' WHERE id=2;
         UPDATE threads SET parent=2 WHERE id IN (14,21,28);
         UPDATE threads SET parent=14 WHERE id=35;
         UPDATE handoffs SET last_message=2 WHERE child=14;
         UPDATE handoffs SET last_message=60 WHERE child=21;
         UPDATE handoffs SET last_message=999 WHERE child=35;
         INSERT INTO context_versions VALUES(2,7),(14,11),(35,4);
         INSERT INTO bs_sessions VALUES(2,'a',2,'one',NULL),(14,'b',13,'two','unused'),
            (8,'c',7,'three',NULL),(3,'d',3,'four',NULL);
         INSERT INTO redo_edits(message,body) VALUES(2,'again'),(2,'later');
         UPDATE messages SET source='imported' WHERE id=2;
         INSERT INTO message_versions VALUES(4,9223372036854775807);
         INSERT INTO context_versions VALUES(6,9223372036854775807);",
    )?;
    Ok(())
}

fn edit_cases(store: &Store, out: &Path) -> Result<()> {
    let first = "\u{3000}first 😀  \r\nsecond\n";
    let wide = format!(" {}z  ", "界".repeat(72));
    let mut calls = String::new();
    for (id, body, accepted) in [
        (9999, "missing", false),
        (3, "busy", false),
        (2, "", false),
        (2, "\t\u{85}\u{2007}\u{3000}", false),
        (60, "\u{2028}", false),
        (60, "a\0b", false),
        (4, "message version overflow", false),
        (5, "context overflow", false),
        (2, first, true),
        (2, first, false),
        (60, "revised reply", true),
        (116, "later user message", true),
        (116, first, true),
        (7, "edited error", true),
        (17, &wide, true),
        (2, "  final title\t\nbody  ", true),
    ] {
        let result = store.edit(id, body);
        ensure!(result.is_ok() == accepted, "edit {id} returned {result:?}");
        write!(
            calls,
            "{} edit {id}:",
            if accepted { "ok" } else { "reject" }
        )?;
        for byte in body.bytes() {
            write!(calls, "{byte:02x}")?;
        }
        calls.push('\n');
    }
    ensure!(store.edit(2, &"x".repeat(131_073)).is_err());
    ensure!(store.edit(60, &"x".repeat(2_097_153)).is_err());
    fs::write(out.join("edits.txt"), calls)?;
    fs::write(
        out.join("edited-threads.out"),
        thread_table(&store.snapshot()?.threads)?,
    )?;
    for thread in [2, 8, 18] {
        let answer = message_table(&store.messages(thread)?)?;
        fs::write(out.join(format!("edited-{thread}.out")), answer)?;
    }
    Ok(())
}

// Exercise private history::message through the real legacy importer.
// The project and thread already exist, so only message effects remain.
fn legacy_fixture(store: &Store) -> Result<()> {
    let path = store.directory().join("legacy.db");
    let source = Connection::open(&path)?;
    source.execute_batch(
        "CREATE TABLE projection_projects AS SELECT 'project' project_id,'alpha' title,
           '/synthetic/alpha' workspace_root,NULL deleted_at;
         CREATE TABLE orchestration_v2_projection_threads AS SELECT 'two' thread_id,
           'project' project_id,'history' title,'codex' default_provider,1 created_at,NULL deleted_at;
         CREATE TABLE orchestration_v2_projection_messages(message_id,role,payload_json,
           thread_id DEFAULT 'two',streaming DEFAULT 0,created_at DEFAULT 1);",
    )?;
    ensure!(store.import_t3(&path)? == 0);
    Ok(())
}

fn message_cases(store: &Store, out: &Path) -> Result<()> {
    let path = store.directory().join("legacy.db");
    let source = Connection::open(&path)?;
    let db = connect(store.directory())?;
    let mut calls = String::new();
    for (key, role, body, expected) in [
        ("incoming", "user", "new 😀", Some(1)),
        ("incoming", "user", "ignored", Some(0)),
        ("incoming", "assistant", "conflict", None),
        ("imported", "user", "preserve edit", Some(0)),
        ("reply", "assistant", "a\nreply", Some(1)),
        ("fork:2:1", "user", "skip catalog", Some(1)),
        ("spaces", "user", "\u{2007}", Some(1)),
        ("again", "user", "new 😀", Some(1)),
    ] {
        source.execute("DELETE FROM orchestration_v2_projection_messages", [])?;
        source.execute(
            "INSERT INTO orchestration_v2_projection_messages(message_id,role,payload_json)
             VALUES(?,?,json_object('text',?))",
            params![key, role, body],
        )?;
        let result = store.import_t3(&path);
        ensure!(
            result.as_ref().ok().copied() == expected,
            "{key}: {result:?}"
        );
        let id: i64 = db.query_row("SELECT id FROM messages WHERE source=?", [key], |r| {
            r.get(0)
        })?;
        let outcome = expected.map_or_else(|| "reject".to_owned(), |n| format!("{id} {n}"));
        write!(calls, "{key} {role} ")?;
        for byte in body.bytes() {
            write!(calls, "{byte:02x}")?;
        }
        writeln!(calls, " {outcome}")?;
    }
    fs::write(out.join("inserts.txt"), calls)?;
    fs::write(
        out.join("inserted-2.out"),
        message_table(&store.messages(2)?)?,
    )?;
    Ok(())
}

fn fixture(home: &Path) -> Result<Store> {
    ensure!(
        !home.join("state.db").exists(),
        "Use a new directory for the synthetic store"
    );
    let store = Store::at(home)?;
    let mut db = connect(home)?;
    let tx = db.transaction()?;
    projects(&tx)?;
    threads(&tx)?;
    messages(&tx)?;
    thread_details(&tx)?;
    message_details(&tx)?;
    edit_fixture(&tx)?;
    tx.commit()?;
    legacy_fixture(&store)?;
    db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
    Ok(store)
}

fn text(value: &str) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

fn optional(value: Option<&str>) -> Result<String> {
    value.map_or_else(|| Ok("~".to_owned()), text)
}

fn thread_table(list: &[Thread]) -> Result<String> {
    let mut out =
        String::from("id project parent title provider status model folder effort fast pull\n");
    for t in list {
        let parent = t.parent.map_or_else(|| "~".to_owned(), |p| p.to_string());
        writeln!(
            out,
            "{} {} {parent} {} {} {} {} {} {} {} {}",
            t.id,
            t.project,
            text(&t.title)?,
            text(&t.provider)?,
            text(&t.status)?,
            optional(t.model.as_deref())?,
            optional(t.folder.as_deref())?,
            optional(t.effort.as_deref())?,
            u8::from(t.fast),
            optional(t.pull.as_deref())?
        )?;
    }
    Ok(out)
}

fn message_table(list: &[Message]) -> Result<String> {
    let mut out = String::from("id role body edited can_redo version organization\n");
    for m in list {
        writeln!(
            out,
            "{} {} {} {} {} {} {}",
            m.id,
            text(&m.role)?,
            text(&m.body)?,
            u8::from(m.edited),
            u8::from(m.can_redo),
            m.version,
            u8::from(m.organization)
        )?;
    }
    Ok(out)
}

fn id_table(ids: &[i64]) -> String {
    let mut out = String::from("id\n");
    for id in ids {
        out.push_str(&id.to_string());
        out.push('\n');
    }
    out
}

fn save(out: &Path, cases: &mut String, name: &str, args: &str, answer: &str) -> Result<()> {
    fs::write(out.join(format!("{name}.out")), answer)?;
    writeln!(cases, "{name} {args}")?;
    Ok(())
}

const QUERIES: [(&str, &str); 15] = [
    ("find-empty", ""),
    ("find-project", "alpha"),
    ("find-upper", "ALPHA"),
    ("find-provider", "codex"),
    ("find-needle", "needle"),
    ("find-mixed", "NeEdLe"),
    ("find-unicode", "ünïcode"),
    ("find-unicode-upper", "ÜNÏCODE"),
    ("find-percent", "%"),
    ("find-underscore", "_"),
    ("find-error-only", "needle-only-in-error"),
    ("find-quote", "\""),
    ("find-backslash", "\\"),
    ("find-emoji", "😀"),
    ("find-none", "zzz-no-match"),
];

// The shared pane order comes from Store::layout. Follow the desktop's
// scene columns but include only the projects and threads in these panes.
fn workspace(store: &Store, ids: &[i64]) -> Result<String> {
    ensure!((1..=4).contains(&ids.len()));
    let snapshot = store.snapshot()?;
    let visible = snapshot
        .threads
        .iter()
        .take(4100)
        .filter(|t| ids.contains(&t.id));
    let mut out = String::from("table projects {\nid name\n");
    for p in snapshot.projects.iter().take(2048) {
        if visible.clone().any(|t| t.project == p.id) {
            writeln!(out, "{} {}", p.id, text(&p.name)?)?;
        }
    }
    out.push_str("}\ntable threads {\nid project title provider model status\n");
    for t in visible.clone() {
        writeln!(
            out,
            "{} {} {} {} {} {}",
            t.id,
            t.project,
            text(&t.title)?,
            text(&t.provider)?,
            optional(t.model.as_deref())?,
            text(&t.status)?
        )?;
    }
    out.push_str("}\ntable panes {\nnumber project thread provider draft scroll parent\n");
    for (slot, id) in (1..=4).zip(ids) {
        let t = visible
            .clone()
            .find(|t| t.id == *id)
            .context("missing thread")?;
        let parent = t.parent.map_or_else(|| "~".to_owned(), |v| v.to_string());
        writeln!(
            out,
            "{slot} {} {id} {} \"\" ~ {parent}",
            t.project,
            text(&t.provider)?
        )?;
    }
    out.push_str("}\ntable messages {\nthread id role body\n");
    for id in ids.iter().take(4) {
        let messages = store.messages(*id)?;
        ensure!(messages.len() <= 4096);
        for m in messages {
            writeln!(out, "{id} {} {} {}", m.id, text(&m.role)?, text(&m.body)?)?;
        }
    }
    out.push_str("}\n");
    Ok(out)
}

fn answers(store: &Store, out: &Path) -> Result<()> {
    let mut cases = String::new();
    let snapshot = store.snapshot()?;
    save(
        out,
        &mut cases,
        "workspace",
        "workspace",
        &workspace(store, &store.layout()?)?,
    )?;
    save(
        out,
        &mut cases,
        "workspace-grid",
        "workspace 13 21 5 2",
        &workspace(store, &[13, 21, 5, 2])?,
    )?;
    save(
        out,
        &mut cases,
        "threads",
        "threads",
        &thread_table(&snapshot.threads)?,
    )?;
    for thread in [13, 5, 7, 2, 9999] {
        let table = message_table(&store.messages(thread)?)?;
        save(
            out,
            &mut cases,
            &format!("messages-{thread}"),
            &format!("messages {thread}"),
            &table,
        )?;
    }
    let long = "a".repeat(512);
    for (name, query) in QUERIES.iter().copied().chain([("find-512", long.as_str())]) {
        let hex = query.bytes().fold(String::new(), |mut acc, b| {
            let _ = write!(acc, "{b:02x}");
            acc
        });
        let ids = store.find_threads(query)?;
        save(
            out,
            &mut cases,
            name,
            &format!("find {hex}"),
            &id_table(&ids),
        )?;
    }
    let refused = store.find_threads(&"a".repeat(513)).is_err();
    ensure!(refused, "A 513-byte search must be refused");
    writeln!(cases, "find-513 find {} !", "61".repeat(513))?;
    fs::write(out.join("cases.txt"), cases)?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (Some(home), Some(out)) = (args.get(1), args.get(2)) else {
        anyhow::bail!("usage: store_reference HOME OUT");
    };
    let store = fixture(Path::new(home))?;
    fs::create_dir_all(out)?;
    let out = Path::new(out);
    answers(&store, out)?;
    let home = Path::new(home);
    fs::copy(home.join("state.db"), home.join("initial.db"))?;
    edit_cases(&store, out)?;
    connect(home)?.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
    fs::copy(home.join("state.db"), home.join("edited.db"))?;
    message_cases(&store, out)?;
    revisions::freeze(&store, out)
}
