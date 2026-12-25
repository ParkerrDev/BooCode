//! Message edits with undo and redo: `revise` and `point` in
//! `src/branches.rs` through the public `Store::edit`, `undo`, `redo` and
//! `revise_if_unchanged`, and the title `Store::title` keeps. Each case
//! runs on a fresh private store whose thread gets three messages (user,
//! assistant, user) inserted with SQL, since only provider turns add them.

use crate::cases::{Rng, Rule};
use crate::checks::STATE;
use omarchycode::Store;
use rusqlite::{Connection, params};
use std::{fs, path::PathBuf};

type Inputs = Vec<Vec<Vec<u8>>>;

/// A string as its byte length, a colon and its bytes; none as `-`.
pub(crate) fn piece(out: &mut String, text: Option<&str>) {
    match text {
        Some(text) => {
            out.push_str(&text.len().to_string());
            out.push(':');
            out.push_str(text);
        }
        None => out.push('-'),
    }
}

/// Reads one piece at the start of `rest`: the text and what follows.
pub(crate) fn take(rest: &str) -> Option<(&str, &str)> {
    let (len, after) = rest.split_once(':')?;
    let len: usize = len.parse().ok()?;
    Some((after.get(..len)?, after.get(len..)?))
}

/// The store's database in `dir`, with the SQL function its triggers
/// use, which the store's own connections define.
pub(crate) fn open_db(dir: &std::path::Path) -> Option<Connection> {
    let db = Connection::open(dir.join("state.db")).ok()?;
    db.create_scalar_function(
        "reusable",
        1,
        rusqlite::functions::FunctionFlags::SQLITE_UTF8
            | rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            Ok(ctx
                .get_raw(0)
                .as_str()
                .is_ok_and(|s| omarchycode::validate_body(s).is_ok()))
        },
    )
    .ok()?;
    Some(db)
}

struct Fixture {
    store: Store,
    db: Connection,
    thread: i64,
}

impl Fixture {
    fn new(n: usize, bodies: [&str; 3]) -> Option<Self> {
        let state = PathBuf::from(std::env::var_os(STATE)?);
        std::env::set_current_dir(&state).ok()?;
        let dir = state.join(format!("edits-{n}"));
        let store = Store::at(&dir).ok()?;
        let thread = store.thread_with_model(1, "Codex", None, None).ok()?;
        let db = open_db(&dir)?;
        for (role, body) in ["user", "assistant", "user"].iter().zip(bodies) {
            db.execute(
                "INSERT INTO messages(thread,role,body) VALUES(?,?,?)",
                params![thread, role, body],
            )
            .ok()?;
        }
        Some(Self { store, db, thread })
    }

    /// Bodies, versions, both stacks (oldest first) and the title.
    fn state(&self, out: &mut String) -> Option<()> {
        for id in 1..=3_i64 {
            let (body, version): (String, i64) = self
                .db
                .query_row(
                    "SELECT body,coalesce((SELECT version FROM message_versions WHERE message=?1),0)
                     FROM messages WHERE id=?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .ok()?;
            piece(out, Some(&body));
            out.push(' ');
            out.push_str(&version.to_string());
            for table in ["revisions", "redo_edits"] {
                out.push_str(" [");
                let sql = format!("SELECT body FROM {table} WHERE message=? ORDER BY id");
                let mut stmt = self.db.prepare(&sql).ok()?;
                let rows: Vec<String> = stmt
                    .query_map([id], |r| r.get(0))
                    .ok()?
                    .collect::<rusqlite::Result<_>>()
                    .ok()?;
                for (i, row) in rows.iter().enumerate() {
                    if i > 0 {
                        out.push(' ');
                    }
                    piece(out, Some(row));
                }
                out.push(']');
            }
            out.push('\n');
        }
        let title: Option<String> = self
            .db
            .query_row("SELECT title FROM threads WHERE id=?", [self.thread], |r| r.get(0))
            .ok()?;
        piece(out, title.as_deref());
        out.push('\n');
        Some(())
    }

    /// One operation `OP K V BODY`: `E` edits message K to BODY, `U`
    /// undoes, `R` redoes expecting version V (or `-`), `I` edits (or
    /// undoes, for BODY `-`) only at version V, `X` and `Y` make the
    /// thread run or stop. Returns its result, or nothing for `X` and `Y`.
    fn apply(&self, op: &str, k: &str, v: &str, body: Option<&str>) -> Option<String> {
        let result = match op {
            "X" | "Y" => {
                let status = if op == "X" { "running" } else { "idle" };
                self.db
                    .execute("UPDATE threads SET status=? WHERE id=?", params![status, self.thread])
                    .ok()?;
                return Some(String::new());
            }
            "E" => self.store.edit(k.parse().ok()?, body?),
            "U" => self.store.undo(k.parse().ok()?),
            "R" if version_ok(v) => self.store.redo(k.parse().ok()?, v.parse().ok()),
            "I" => self.store.revise_if_unchanged(k.parse().ok()?, v.parse().ok()?, body),
            _ => return None,
        };
        Some(match result {
            Ok(()) => "ok".to_owned(),
            Err(error) => error.to_string(),
        })
    }
}

/// A version field: `-` or digits Rust parses.
fn version_ok(text: &str) -> bool {
    text == "-" || text.parse::<i64>().is_ok()
}

/// A piece or `-` at the start of `rest`, and what follows.
pub(crate) fn take_opt(rest: &str) -> Option<(Option<&str>, &str)> {
    if let Some(after) = rest.strip_prefix('-') {
        return Some((None, after));
    }
    take(rest).map(|(text, after)| (Some(text), after))
}

/// Fields: `M ` and the three first bodies as pieces, then operations
/// `OP K V BODY`, each ended by a line feed. Each result, then the state.
fn message_edit(fields: &[&str]) -> Option<Vec<u8>> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let script = fields.first()?;
    let rest = script.strip_prefix("M ")?;
    let (first, rest) = take(rest)?;
    let (reply, rest) = take(rest.strip_prefix(' ')?)?;
    let (second, mut rest) = take(rest.strip_prefix(' ')?)?;
    rest = rest.strip_prefix('\n')?;
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let fx = Fixture::new(n, [first, reply, second])?;
    let mut out = String::new();
    while !rest.is_empty() {
        let (op, after) = rest.split_at_checked(1)?;
        let (k, after) = after.strip_prefix(' ')?.split_once(' ')?;
        let (v, after) = after.split_once(' ')?;
        let (body, after) = take_opt(after)?;
        rest = after.strip_prefix('\n')?;
        let result = fx.apply(op, k, v, body)?;
        if !result.is_empty() {
            out.push_str(&result);
            out.push('\n');
        }
    }
    fx.state(&mut out)?;
    let dir = fx.store.directory().to_path_buf();
    drop(fx);
    fs::remove_dir_all(dir).ok()?;
    Some(out.into_bytes())
}

/// A script under construction.
struct Script(String);

impl Script {
    fn new(bodies: [&str; 3]) -> Self {
        let mut text = String::from("M ");
        for (i, body) in bodies.iter().enumerate() {
            if i > 0 {
                text.push(' ');
            }
            piece(&mut text, Some(body));
        }
        text.push('\n');
        Self(text)
    }

    fn op(mut self, op: &str, k: u8, v: Option<i64>, body: Option<&str>) -> Self {
        self.0.push_str(op);
        self.0.push(' ');
        self.0.push_str(&k.to_string());
        self.0.push(' ');
        self.0.push_str(&v.map_or_else(|| "-".to_owned(), |v| v.to_string()));
        self.0.push(' ');
        piece(&mut self.0, body);
        self.0.push('\n');
        self
    }
}

const START: [&str; 3] = ["hello", "hi there", "second"];

/// Hand-picked scripts for each check and the stacks.
fn fixed() -> Vec<String> {
    let long_title = format!("  {}\r\nnext", "é".repeat(80));
    let reply = "r".repeat(2 * 1024 * 1024);
    vec![
        Script::new(START).op("E", 1, None, Some("hey")),
        Script::new(START).op("E", 1, None, Some("hello")),
        Script::new(START).op("E", 1, None, Some(" ")),
        Script::new(START).op("E", 1, None, Some("a\0b")),
        Script::new(START).op("E", 2, None, Some(&reply)).op("E", 2, None, Some(&format!("{reply}r"))),
        Script::new(START).op("E", 1, None, Some(&"u".repeat(131_073))),
        Script::new(START).op("E", 2, None, Some(&"u".repeat(131_073))),
        Script::new(START).op("U", 1, None, None),
        Script::new(START).op("E", 1, None, Some("one")).op("E", 1, None, Some("two")).op("U", 1, None, None)
            .op("U", 1, None, None).op("U", 1, None, None).op("R", 1, None, None).op("R", 1, None, None)
            .op("R", 1, None, None),
        Script::new(START).op("E", 1, None, Some("one")).op("U", 1, None, None).op("E", 1, None, Some("two"))
            .op("R", 1, None, None),
        Script::new(START).op("E", 1, None, Some(&long_title)).op("E", 3, None, Some("not the title")),
        Script::new(START).op("E", 1, None, Some("\n\n  title line\n\nrest")),
        Script::new(START).op("E", 1, None, Some("a\rb\nc")),
        Script::new(START).op("E", 1, None, Some("first\r\nsecond")),
        Script::new(START).op("E", 1, None, Some("x\r")),
        Script::new(START).op("X", 0, None, None).op("E", 1, None, Some("hey")).op("Y", 0, None, None)
            .op("E", 1, None, Some("hey")),
        Script::new(START).op("I", 1, Some(0), Some("hey")).op("I", 1, Some(0), Some("again"))
            .op("I", 1, Some(1), Some("again")).op("I", 1, Some(2), None).op("R", 1, Some(2), None)
            .op("R", 1, Some(3), None),
        Script::new(START).op("E", 2, None, Some("edited reply")).op("U", 2, None, None),
        Script::new(["  ", "x", "y"]).op("E", 3, None, Some("z")).op("U", 1, None, None),
    ]
    .into_iter()
    .map(|script| script.0)
    .collect()
}

/// Seeded scripts over a small pool of bodies, so undo and redo meet.
fn random(seed: u64, count: usize) -> Vec<String> {
    let bodies = ["a", "b", "hello", " c ", "é\nx", "", "a"];
    let ops = ["E", "E", "U", "R", "I", "X", "Y"];
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let mut script = Script::new(START);
        for _ in 0..rng.below(10).saturating_add(1) {
            let op = rng.pick(&ops);
            let k = u8::try_from(rng.below(3)).unwrap_or(0).saturating_add(1);
            let v = if rng.below(2) == 0 { None } else { i64::try_from(rng.below(4)).ok() };
            let body = if op == "U" || op == "R" || rng.below(6) == 0 {
                None
            } else {
                Some(rng.pick(&bodies))
            };
            let v = if op == "I" { Some(v.unwrap_or(0)) } else { v };
            script = script.op(op, k, v, if op == "E" { Some(body.unwrap_or("e")) } else { body });
        }
        out.push(script.0);
    }
    out
}

pub fn pieces() -> Vec<(Rule, Inputs)> {
    let mut scripts = fixed();
    scripts.extend(random(0x5eed_0015, 500));
    let inputs = scripts.into_iter().map(|s| vec![s.into_bytes()]).collect();
    vec![(Rule::text("message_edit", 1, message_edit), inputs)]
}
