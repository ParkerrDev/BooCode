//! Branches of a conversation: `Store::branch` in `src/branches.rs`
//! (`point`, `retry`, `create`, `copy_prefix` and the edit of the copied
//! message), with `Store::edit` to change messages first and
//! `Store::branches` to list the family. Each case runs on a fresh
//! private store whose thread 1 gets its messages with SQL, since only
//! provider turns add them.

use crate::cases::{Rng, Rule};
use crate::checks::STATE;
use crate::edits::{open_db, piece, take, take_opt};
use omarchycode::Store;
use rusqlite::{Connection, params};
use std::{fs, path::PathBuf};

type Inputs = Vec<Vec<Vec<u8>>>;

/// A message as the listing reads it: id, thread, role, body, version
/// and source.
type Message = (i64, i64, String, String, i64, Option<String>);

/// The text up to the next space or line feed, and what follows it.
fn token(rest: &str) -> (&str, &str) {
    let end = rest.find([' ', '\n']).unwrap_or(rest.len());
    rest.split_at_checked(end).unwrap_or((rest, ""))
}

struct Fixture {
    store: Store,
    db: Connection,
}

impl Fixture {
    /// A store with projects 1 and 2 and thread 1 in project 1.
    fn new(n: usize) -> Option<Self> {
        let state = PathBuf::from(std::env::var_os(STATE)?);
        std::env::set_current_dir(&state).ok()?;
        let dir = state.join(format!("forks-{n}"));
        let other = state.join(format!("forks-{n}-other"));
        fs::create_dir_all(&other).ok()?;
        let store = Store::at(&dir).ok()?;
        let second = store.project("other", &[other.to_str()?.to_owned()]).ok()?;
        let thread = store.thread_with_model(1, "Codex", None, None).ok()?;
        let db = open_db(&dir)?;
        (thread == 1 && second == 2).then_some(Self { store, db })
    }

    /// One line after its letter: `T TITLE` names thread 1, `N P` starts
    /// a thread in project P, `A T ROLE BODY` adds a message to thread T
    /// (`u`, `a` or `e`), `X` and `Y` make thread 1 run or stop, `E K
    /// BODY` edits message K, `B K V REPLACEMENT RESEND` branches at it
    /// and `M ORIGIN OTHER` snapshots a thread, merging another or `-`.
    /// Returns the result to print, if any, and the rest.
    fn step<'s>(&self, op: &str, rest: &'s str) -> Option<(Option<String>, &'s str)> {
        if op == "X" || op == "Y" {
            let status = if op == "X" { "running" } else { "idle" };
            self.db.execute("UPDATE threads SET status=? WHERE id=1", [status]).ok()?;
            return Some((None, rest));
        }
        let rest = rest.strip_prefix(' ')?;
        match op {
            "T" => {
                let (title, rest) = take(rest)?;
                self.db.execute("UPDATE threads SET title=? WHERE id=1", [title]).ok()?;
                Some((None, rest))
            }
            "N" => {
                let (project, rest) = token(rest);
                let project: i64 = project.parse().ok()?;
                (1..=2).contains(&project).then_some(())?;
                self.store.thread_with_model(project, "Codex", None, None).ok()?;
                Some((None, rest))
            }
            "A" => self.add(rest),
            "E" => {
                let (k, rest) = token(rest);
                let (body, rest) = take(rest.strip_prefix(' ')?)?;
                Some((Some(said(self.store.edit(k.parse().ok()?, body))), rest))
            }
            "B" => self.branch(rest),
            "M" => {
                let (origin, rest) = token(rest);
                let (other, rest) = token(rest.strip_prefix(' ')?);
                let other = if other == "-" { None } else { Some(other.parse().ok()?) };
                let text = match self.store.snapshot_branch(origin.parse().ok()?, other) {
                    Ok(start) => format!("ok {} -", start.thread),
                    Err(error) => error.to_string(),
                };
                Some((Some(text), rest))
            }
            _ => None,
        }
    }

    /// `T ROLE BODY`: a message of thread T, which must exist.
    fn add<'s>(&self, rest: &'s str) -> Option<(Option<String>, &'s str)> {
        let (thread, rest) = token(rest);
        let thread: i64 = thread.parse().ok()?;
        let known: bool = self
            .db
            .query_row("SELECT EXISTS(SELECT 1 FROM threads WHERE id=?)", [thread], |r| r.get(0))
            .ok()?;
        known.then_some(())?;
        let (role, rest) = token(rest.strip_prefix(' ')?);
        let role = match role {
            "u" => "user",
            "a" => "assistant",
            "e" => "error",
            _ => return None,
        };
        let (body, rest) = take(rest.strip_prefix(' ')?)?;
        self.db
            .execute(
                "INSERT INTO messages(thread,role,body) VALUES(?,?,?)",
                params![thread, role, body],
            )
            .ok()?;
        Some((None, rest))
    }

    /// `K V REPLACEMENT RESEND`: V a version or `-`, the replacement a
    /// piece or `-`, resend `0` or `1`.
    fn branch<'s>(&self, rest: &'s str) -> Option<(Option<String>, &'s str)> {
        let (k, rest) = token(rest);
        let (v, rest) = token(rest.strip_prefix(' ')?);
        let expected = if v == "-" { None } else { Some(v.parse::<i64>().ok()?) };
        let (replacement, rest) = take_opt(rest.strip_prefix(' ')?)?;
        let (resend, rest) = token(rest.strip_prefix(' ')?);
        let resend = match resend {
            "0" => false,
            "1" => true,
            _ => return None,
        };
        let result = self.store.branch(k.parse().ok()?, expected, replacement, resend);
        let text = match result {
            Ok(start) => {
                let mut text = format!("ok {} ", start.thread);
                piece(&mut text, start.prompt.as_deref());
                text
            }
            Err(error) => error.to_string(),
        };
        Some((Some(text), rest))
    }

    /// Each thread that is not a branch with its family, every message,
    /// then the merges (`merge THREAD SOURCE THROUGH`).
    fn state(&self, out: &mut String) -> Option<()> {
        let mut roots = self.db.prepare(
            "SELECT id FROM threads WHERE id NOT IN (SELECT thread FROM conversation_branches) ORDER BY id",
        ).ok()?;
        let roots: Vec<i64> = roots
            .query_map([], |r| r.get(0))
            .ok()?
            .collect::<rusqlite::Result<_>>()
            .ok()?;
        for root in roots {
            self.family(root, out)?;
        }
        self.messages(out)?;
        let mut merges = self.db.prepare("SELECT thread,source,through FROM thread_merges ORDER BY thread").ok()?;
        let merges: Vec<(i64, i64, i64)> = merges
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .ok()?
            .collect::<rusqlite::Result<_>>()
            .ok()?;
        for (thread, source, through) in merges {
            out.push_str("merge");
            for value in [thread, source, through] {
                out.push(' ');
                out.push_str(&value.to_string());
            }
            out.push('\n');
        }
        Some(())
    }

    /// One family as `Store::branches` lists it: `THREAD TITLE ORIGIN
    /// MESSAGE VERSION ACTION`.
    fn family(&self, root: i64, out: &mut String) -> Option<()> {
        let opt = |v: Option<i64>| v.map_or_else(|| "-".to_owned(), |v| v.to_string());
        for branch in self.store.branches(root, 0).ok()? {
            out.push_str(&branch.thread.to_string());
            out.push(' ');
            piece(out, Some(&branch.title));
            for value in [branch.origin, branch.message, branch.version] {
                out.push(' ');
                out.push_str(&opt(value));
            }
            out.push(' ');
            out.push_str(&branch.action);
            out.push('\n');
        }
        Some(())
    }

    /// Every message: `ID THREAD ROLE BODY VERSION SOURCE [REVISIONS]`.
    fn messages(&self, out: &mut String) -> Option<()> {
        let mut stmt = self
            .db
            .prepare(
                "SELECT id,thread,role,body,coalesce((SELECT version FROM message_versions
                 WHERE message=m.id),0),source FROM messages m ORDER BY id",
            )
            .ok()?;
        let rows: Vec<Message> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
            .ok()?
            .collect::<rusqlite::Result<_>>()
            .ok()?;
        for (id, thread, role, body, version, source) in rows {
            for word in [id.to_string(), thread.to_string(), role] {
                out.push_str(&word);
                out.push(' ');
            }
            piece(out, Some(&body));
            for word in [version.to_string(), source.unwrap_or_else(|| "-".to_owned())] {
                out.push(' ');
                out.push_str(&word);
            }
            out.push_str(" [");
            let mut revs = self.db.prepare("SELECT body FROM revisions WHERE message=? ORDER BY id").ok()?;
            let bodies: Vec<String> = revs
                .query_map([id], |r| r.get(0))
                .ok()?
                .collect::<rusqlite::Result<_>>()
                .ok()?;
            for (i, text) in bodies.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                piece(out, Some(text));
            }
            out.push_str("]\n");
        }
        Some(())
    }
}

/// `ok`, or the error.
fn said(result: omarchycode::Result<()>) -> String {
    match result {
        Ok(()) => "ok".to_owned(),
        Err(error) => error.to_string(),
    }
}

/// One field, a script of lines (see `Fixture::step`): each result, then
/// the family and every message.
fn branch_start(fields: &[&str]) -> Option<Vec<u8>> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let mut rest = *fields.first()?;
    let fx = Fixture::new(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))?;
    let mut out = String::new();
    while !rest.is_empty() {
        let (op, after) = rest.split_at_checked(1)?;
        let (result, after) = fx.step(op, after)?;
        rest = after.strip_prefix('\n')?;
        if let Some(result) = result {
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
#[derive(Default)]
struct Script(String);

impl Script {
    fn title(mut self, title: &str) -> Self {
        self.0.push_str("T ");
        piece(&mut self.0, Some(title));
        self.0.push('\n');
        self
    }

    fn add(self, role: &str, body: &str) -> Self {
        self.add_to(1, role, body)
    }

    fn add_to(mut self, thread: i64, role: &str, body: &str) -> Self {
        self.0.push_str("A ");
        self.0.push_str(&thread.to_string());
        self.0.push(' ');
        self.0.push_str(role);
        self.0.push(' ');
        piece(&mut self.0, Some(body));
        self.0.push('\n');
        self
    }

    fn thread(mut self, project: i64) -> Self {
        self.0.push_str("N ");
        self.0.push_str(&project.to_string());
        self.0.push('\n');
        self
    }

    fn merge(mut self, origin: i64, other: Option<i64>) -> Self {
        self.0.push_str("M ");
        self.0.push_str(&origin.to_string());
        self.0.push(' ');
        self.0.push_str(&other.map_or_else(|| "-".to_owned(), |v| v.to_string()));
        self.0.push('\n');
        self
    }

    fn run(mut self, running: bool) -> Self {
        self.0.push_str(if running { "X\n" } else { "Y\n" });
        self
    }

    fn edit(mut self, k: i64, body: &str) -> Self {
        self.0.push_str("E ");
        self.0.push_str(&k.to_string());
        self.0.push(' ');
        piece(&mut self.0, Some(body));
        self.0.push('\n');
        self
    }

    fn branch(mut self, k: i64, v: Option<i64>, replacement: Option<&str>, resend: bool) -> Self {
        let v = v.map_or_else(|| "-".to_owned(), |v| v.to_string());
        for word in ["B".to_owned(), k.to_string(), v] {
            self.0.push_str(&word);
            self.0.push(' ');
        }
        piece(&mut self.0, replacement);
        self.0.push_str(if resend { " 1\n" } else { " 0\n" });
        self
    }

    /// A user prompt, a reply, an error and a second prompt.
    fn talk() -> Self {
        Self::default()
            .title("Plans")
            .add("u", "first question")
            .add("a", "first answer")
            .add("e", "provider failed")
            .add("u", "second question")
    }
}

/// Hand-picked scripts for each check of a branch, a resend and a
/// regenerate.
fn fixed() -> Vec<String> {
    let reply = "r".repeat(2 * 1024 * 1024);
    let s = Script::talk;
    let d = Script::default;
    vec![
        s().branch(2, None, None, false),
        s().branch(1, None, None, true),
        s().branch(2, None, None, true),
        s().branch(3, None, None, true),
        s().branch(4, None, Some("changed"), true),
        s().branch(2, None, Some("other"), true).branch(2, None, Some("first answer"), true),
        d().add("a", "lonely").branch(1, None, None, true).branch(1, None, Some("lonely"), true),
        d().add("u", " ").add("u", "a\0").branch(1, None, None, true).branch(2, None, None, true),
        d().add("u", "/brain do it").add("u", "  /github\tx").add("u", "/brainy").branch(1, None, None, true)
            .branch(2, None, None, true).branch(3, None, None, true).branch(3, None, Some("/github"), true),
        s().branch(1, None, Some("better first"), false),
        s().branch(2, None, Some("better answer"), false).branch(3, None, Some("x"), false),
        s().branch(2, None, Some(&format!("{reply}r")), false).branch(2, None, Some(&reply), false),
        s().branch(3, None, Some(&"u".repeat(131_073)), false).branch(3, None, Some(" "), false),
        s().branch(1, None, Some("first question"), false),
        s().run(true).branch(2, None, None, false).branch(2, None, Some("x"), false)
            .branch(1, None, None, true).edit(1, "y").run(false).branch(1, None, None, true),
        s().edit(1, "edited question").branch(1, Some(0), None, false).branch(1, Some(1), None, false)
            .branch(1, Some(-1), None, false).branch(2, Some(0), None, true),
        s().branch(99, None, None, false).branch(0, None, None, true).branch(-1, None, Some("x"), false)
            .edit(99, "x"),
        s().branch(2, None, None, false).branch(6, None, Some("deeper"), false).branch(5, None, None, true)
            .branch(9, None, None, false).edit(5, "renamed"),
        s().branch(1, None, Some("  line one\r\nline two"), false)
            .branch(1, None, Some(&"é".repeat(100)), false),
        s().edit(1, "one").edit(1, "two").branch(1, None, Some("three"), false).edit(1, "two"),
        s().branch(4, None, Some("later"), false).branch(4, None, Some("later"), true),
        d().add("e", "oops").add("u", "q").branch(2, None, Some("q2"), false).branch(1, None, Some("e2"), false),
        s().branch(4, None, Some(&"u".repeat(131_072)), true).branch(4, None, Some(&"u".repeat(131_073)), true),
        d().title("").add("u", "q").branch(1, None, None, false).title("Later").branch(1, None, None, false),
        d().branch(1, None, None, false),
        s().thread(1).add_to(2, "u", "other question").add_to(2, "a", "other answer").merge(1, Some(2))
            .merge(2, Some(1)).merge(1, None).merge(2, None),
        s().thread(2).add_to(2, "u", "far").merge(1, Some(2)).thread(1).merge(1, Some(3)).add_to(3, "u", "near")
            .merge(1, Some(3)).merge(3, Some(3)).merge(1, Some(99)).merge(1, Some(0)).merge(99, Some(1))
            .merge(99, None),
        s().merge(1, Some(2)).merge(2, Some(1)).merge(1, Some(4)).merge(4, Some(1)),
        s().title(&"t".repeat(95)).thread(1).add_to(2, "u", "q").merge(1, Some(2)).merge(2, Some(1)),
        s().title(&"é".repeat(90)).thread(1).add_to(2, "u", "q").merge(1, Some(2)).merge(2, Some(1))
            .branch(5, None, Some("renamed"), false).merge(3, Some(2)),
        s().run(true).thread(1).add_to(2, "a", "x").merge(1, Some(2)).branch(1, None, None, true)
            .merge(2, Some(2)),
        s().thread(1).add_to(2, "u", "q").merge(2, Some(1)).merge(3, Some(3)).branch(7, None, Some("z"), false)
            .merge(4, Some(1)),
    ]
    .into_iter()
    .map(|script| script.0)
    .chain(broken())
    .collect()
}

/// Scripts Rust refuses to run: Kern must refuse them too.
fn broken() -> Vec<String> {
    [
        "B 1 - - 2\n", "B x - - 0\n", "B 1 x - 0\n", "A 1 q 1:x\n", "Q\n", "B 1 - - 0", "E x 1:a\n",
        "T 1:a", "X 1\n", "A 1 u -\n", "B 1 - 1:a\n", "\n", "A 1 u 1:q\nB 1 - - 01\n",
        "A 1 u 1:q\nB 1 - - 10\n", "A 2 u 1:q\n", "N 3\n", "N 0\n", "M 1\n", "M 1 x\n", "M x -\n",
        "N 1\nA 2 u 1:q\nA 3 u 1:q\n", "A u 1:q\n", "N 01\nA 2 u 1:q\n", "N +2\nA 2 u 1:q\nM 1 2\n",
        "N 1 \n", "N\n",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect()
}

/// Seeded scripts: a few messages, then edits, branches and runs.
fn random(seed: u64, count: usize) -> Vec<String> {
    let bodies = ["a", "q", "/brain x", " ", "first", "line\r\nnext", "é", "a"];
    let roles = ["u", "u", "a", "a", "e"];
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let mut script = Script::default();
        for _ in 0..rng.below(5).saturating_add(1) {
            script = script.add(rng.pick(&roles), rng.pick(&bodies));
        }
        for _ in 0..rng.below(8).saturating_add(1) {
            let k = i64::try_from(rng.below(12)).unwrap_or(0);
            let body = rng.pick(&bodies);
            let other = i64::try_from(rng.below(5)).ok().filter(|_| rng.below(4) != 0);
            script = match rng.below(11) {
                0 => script.edit(k, body),
                1 => script.run(rng.below(2) == 0),
                2 => script.thread(if rng.below(3) == 0 { 2 } else { 1 }).add_to(2, rng.pick(&roles), body),
                3 => script.merge(i64::try_from(rng.below(5)).unwrap_or(1), other),
                _ => {
                    let v = i64::try_from(rng.below(3)).ok().filter(|_| rng.below(3) == 0);
                    let replacement = (rng.below(2) == 0).then_some(body);
                    script.branch(k, v, replacement, rng.below(2) == 0)
                }
            };
        }
        out.push(script.0);
    }
    out
}

pub fn pieces() -> Vec<(Rule, Inputs)> {
    let mut scripts = fixed();
    scripts.extend(random(0x5eed_0017, 600));
    let inputs = scripts.into_iter().map(|s| vec![s.into_bytes()]).collect();
    vec![(Rule::text("branch_start", 1, branch_start), inputs)]
}
