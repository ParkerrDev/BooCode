//! Project drafts edited in place: `Store::manage_drafts` in
//! `src/drafts/edit.rs` (list, save, edit, remove, undo and forget, each
//! answered with the page it returns), run on a fresh private store per
//! case with two projects. Seeded drafts go in with SQL, so their bodies
//! and families can be anything another device may have synced.

use crate::cases::{Rng, Rule};
use crate::checks::STATE;
use crate::edits::{piece, take, take_opt};
use omarchycode::Store;
use omarchycode::drafts::{DraftOp, DraftPage};
use rusqlite::{Connection, params};
use std::{fs, path::PathBuf};

type Inputs = Vec<Vec<Vec<u8>>>;

/// A row as the dump reads it: seq, project, id, body and family.
type Row = (i64, i64, String, Option<String>, Option<String>);

/// The text up to the next space or line feed, and what follows it.
fn token(rest: &str) -> (&str, &str) {
    let end = rest.find([' ', '\n']).unwrap_or(rest.len());
    rest.split_at_checked(end).unwrap_or((rest, ""))
}

struct Fixture {
    store: Store,
    db: Connection,
    /// Draft ids in the order they were made: draft `dN` is `ids[N]`.
    ids: Vec<String>,
}

impl Fixture {
    /// A store whose first project is `Workspace` and second `other`.
    fn new(n: usize) -> Option<Self> {
        let base = PathBuf::from(std::env::var_os(STATE)?).join(format!("manage-{n}"));
        let home = base.join("Workspace");
        let other = base.join("other");
        fs::create_dir_all(&home).ok()?;
        fs::create_dir_all(&other).ok()?;
        std::env::set_current_dir(&home).ok()?;
        let store = Store::at(base.join("store")).ok()?;
        let second = store.project("other", &[other.to_str()?.to_owned()]).ok()?;
        let db = Connection::open(base.join("store").join("state.db")).ok()?;
        (second == 2).then_some(Self { store, db, ids: Vec::new() })
    }

    /// Names the draft the last step made, if it made one.
    fn learn(&mut self) -> Option<()> {
        let mut stmt = self.db.prepare("SELECT draft FROM project_drafts ORDER BY seq").ok()?;
        let all: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .ok()?
            .collect::<rusqlite::Result<_>>()
            .ok()?;
        let fresh: Vec<String> = all.into_iter().filter(|id| !self.ids.contains(id)).collect();
        (fresh.len() <= 1).then_some(())?;
        self.ids.extend(fresh);
        Some(())
    }

    /// `dN` for a draft's id, or none when it is not one.
    fn name(&self, id: &str) -> Option<String> {
        self.ids.iter().position(|known| known == id).map(|i| format!("d{i}"))
    }

    /// The id of draft `dN`, or the token itself when there is none.
    fn id(&self, token: &str) -> String {
        token
            .strip_prefix('d')
            .and_then(|n| n.parse::<usize>().ok())
            .and_then(|n| self.ids.get(n))
            .cloned()
            .unwrap_or_else(|| token.to_owned())
    }

    /// `S P BODY FAMILY`: a draft written with SQL. The body is a piece
    /// or `-` for a removal; the family `-`, `dN` or a piece.
    fn seed<'s>(&mut self, project: i64, rest: &'s str) -> Option<&'s str> {
        (1..=2).contains(&project).then_some(())?;
        let (body, rest) = take_opt(rest)?;
        let rest = rest.strip_prefix(' ')?;
        let (family, rest) = if rest.starts_with('d') {
            let (name, rest) = token(rest);
            (Some(self.id(name)), rest)
        } else {
            let (text, rest) = take_opt(rest)?;
            (text.map(str::to_owned), rest)
        };
        let id: String = self
            .db
            .query_row(
                "INSERT INTO project_drafts(project,body) VALUES(?,?) RETURNING draft",
                params![project, body],
                |r| r.get(0),
            )
            .ok()?;
        if let Some(family) = family {
            self.db
                .execute("INSERT INTO draft_families(draft,family) VALUES(?,?)", params![id, family])
                .ok()?;
        }
        self.learn()?;
        rest.strip_prefix('\n')
    }

    /// The operation after `OP P `, and the rest of its line.
    fn op<'s>(&self, op: &str, rest: &'s str) -> Option<(DraftOp, &'s str)> {
        Some(match op {
            "L" => {
                let (before, rest) = token(rest);
                (DraftOp::List { before: before.parse().ok()? }, rest)
            }
            "V" => {
                let (body, rest) = take(rest)?;
                (DraftOp::Save { body: body.to_owned() }, rest)
            }
            "E" => {
                let (name, rest) = token(rest);
                let (body, rest) = take(rest.strip_prefix(' ')?)?;
                (DraftOp::Edit { id: self.id(name), body: body.to_owned() }, rest)
            }
            "D" | "U" | "F" => {
                let (name, rest) = token(rest);
                let id = self.id(name);
                let op = match op {
                    "D" => DraftOp::Remove { id },
                    "U" => DraftOp::Undo { id },
                    _ => DraftOp::Forget { id },
                };
                (op, rest)
            }
            _ => return None,
        })
    }

    /// The page: `ok`, a `SEQ dN BODY PARALLEL` line a row, then `undo dN
    /// EDIT` or `undo -`.
    fn page(&self, page: &DraftPage, out: &mut String) -> Option<()> {
        out.push_str("ok\n");
        for row in &page.rows {
            out.push_str(&row.seq.to_string());
            out.push(' ');
            out.push_str(&self.name(&row.id)?);
            out.push(' ');
            piece(out, Some(&row.body));
            out.push_str(if row.parallel { " 1\n" } else { " 0\n" });
        }
        out.push_str("undo ");
        match &page.undo {
            Some(undo) => {
                out.push_str(&self.name(&undo.id)?);
                out.push_str(if undo.edit { " 1\n" } else { " 0\n" });
            }
            None => out.push_str("-\n"),
        }
        Some(())
    }

    /// One line of the script, its result added to `out`.
    fn step<'s>(&mut self, script: &'s str, out: &mut String) -> Option<&'s str> {
        let (op, rest) = script.split_at_checked(1)?;
        if op == "T" {
            // An undo past its ten minutes, without waiting for them.
            self.db.execute("UPDATE draft_undo SET expires=0", []).ok()?;
            return rest.strip_prefix('\n');
        }
        let (project, rest) = token(rest.strip_prefix(' ')?);
        let project: i64 = project.parse().ok()?;
        let rest = rest.strip_prefix(' ')?;
        if op == "S" {
            return self.seed(project, rest);
        }
        let (draft_op, rest) = self.op(op, rest)?;
        let rest = rest.strip_prefix('\n')?;
        let result = self.store.manage_drafts(project, draft_op);
        self.learn()?;
        match result {
            Ok(page) => self.page(&page, out)?,
            Err(error) => {
                out.push_str(&error.to_string());
                out.push('\n');
            }
        }
        Some(rest)
    }

    /// Every row, removals too: `SEQ P dN BODY FAMILY`.
    fn dump(&self, out: &mut String) -> Option<()> {
        out.push_str("rows\n");
        let mut stmt = self
            .db
            .prepare(
                "SELECT seq,project,draft,body,family FROM project_drafts
                 LEFT JOIN draft_families USING(draft) ORDER BY seq",
            )
            .ok()?;
        let rows: Vec<Row> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .ok()?
            .collect::<rusqlite::Result<_>>()
            .ok()?;
        for (seq, project, draft, body, family) in rows {
            out.push_str(&seq.to_string());
            out.push(' ');
            out.push_str(&project.to_string());
            out.push(' ');
            out.push_str(&self.name(&draft)?);
            out.push(' ');
            piece(out, body.as_deref());
            out.push(' ');
            match family.as_deref().and_then(|f| self.name(f)) {
                Some(name) => out.push_str(&name),
                None => piece(out, family.as_deref()),
            }
            out.push('\n');
        }
        Some(())
    }
}

/// One field, a script of lines: `S P BODY FAMILY` seeds a draft, `T`
/// expires the undo, `L P BEFORE`, `V P BODY`, `E P ID BODY`, `D P ID`,
/// `U P ID` and `F P ID` run list, save, edit, remove, undo and forget.
/// Each operation's page or error, then every row.
fn draft_manage(fields: &[&str]) -> Option<Vec<u8>> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let mut rest = *fields.first()?;
    let mut fx = Fixture::new(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))?;
    let mut out = String::new();
    while !rest.is_empty() {
        rest = fx.step(rest, &mut out)?;
    }
    fx.dump(&mut out)?;
    let base = fx.store.directory().parent()?.to_path_buf();
    drop(fx);
    fs::remove_dir_all(base).ok()?;
    Some(out.into_bytes())
}

/// A script under construction.
#[derive(Default)]
struct Script(String);

impl Script {
    fn line(mut self, op: &str, project: i64) -> Self {
        self.0.push_str(op);
        if op != "T" {
            self.0.push(' ');
            self.0.push_str(&project.to_string());
        }
        self
    }

    fn word(mut self, word: &str) -> Self {
        self.0.push(' ');
        self.0.push_str(word);
        self
    }

    fn text(mut self, text: Option<&str>) -> Self {
        self.0.push(' ');
        piece(&mut self.0, text);
        self
    }

    fn end(mut self) -> Self {
        self.0.push('\n');
        self
    }

    fn seed(self, project: i64, body: Option<&str>, family: &str) -> Self {
        let line = self.line("S", project).text(body);
        let line = if family == "-" || family.starts_with('d') {
            line.word(family)
        } else {
            line.text(Some(family))
        };
        line.end()
    }

    fn list(self, project: i64, before: i64) -> Self {
        self.line("L", project).word(&before.to_string()).end()
    }

    fn save(self, project: i64, body: &str) -> Self {
        self.line("V", project).text(Some(body)).end()
    }

    fn edit(self, project: i64, id: &str, body: &str) -> Self {
        self.line("E", project).word(id).text(Some(body)).end()
    }

    /// `D`, `U` or `F` of draft `id`.
    fn act(self, op: &str, project: i64, id: &str) -> Self {
        self.line(op, project).word(id).end()
    }

    fn expire(self) -> Self {
        self.line("T", 0).end()
    }
}

/// Hand-picked scripts for each check, the undo and the families.
fn fixed() -> Vec<String> {
    let big = "u".repeat(131_072);
    let over = "u".repeat(131_073);
    let s = Script::default;
    let mut scripts = vec![
        s().save(1, "hello").save(1, "hello").save(2, "hello").save(3, "hello").save(1, " ")
            .save(1, "a\0b").save(1, &big).save(1, &over).save(1, "").list(3, 0),
        s().seed(1, Some("a"), "-").edit(1, "d0", "b").act("U", 1, "d0").act("U", 1, "d0"),
        s().seed(1, Some("a"), "-").act("D", 1, "d0").act("D", 1, "d0").act("U", 1, "d0"),
        s().seed(1, Some("a"), "-").edit(1, "d0", "a").edit(1, "d0", " ").edit(1, "d0", &over),
        s().seed(1, Some(""), "-").act("D", 1, "d0").act("U", 1, "d0").act("F", 1, "d0"),
        s().seed(1, Some("a\0"), "-").edit(1, "d0", "a\0").edit(1, "d0", "b").act("U", 1, "d0"),
        s().seed(1, Some("a"), "-").edit(1, "d0", "b").edit(1, "d1", "c").act("U", 1, "d0")
            .act("U", 1, "d1"),
        s().seed(1, Some("a"), "-").edit(1, "d0", "b").act("D", 1, "d1").act("U", 1, "d1"),
        s().seed(1, Some("a"), "f0").seed(1, Some("b"), "f0").seed(1, Some("c"), "f1")
            .seed(2, Some("d"), "f0").seed(1, None, "f1").list(1, 0).list(2, 0),
        s().seed(1, Some("a"), "-").seed(1, Some("b"), "d0").list(1, 0).edit(1, "d0", "x"),
        s().seed(1, Some("a"), "").seed(1, Some("b"), "").seed(1, Some("c"), "d9").list(1, 0),
        s().seed(1, Some("a"), "-").edit(2, "d0", "b").act("D", 2, "d0").act("U", 2, "d0")
            .act("F", 2, "d0").list(2, 0),
        s().seed(1, Some("a"), "-").seed(2, Some("b"), "-").edit(1, "d0", "x").edit(2, "d1", "y")
            .act("U", 1, "d0").act("U", 2, "d1"),
        s().seed(1, Some("a"), "-").seed(1, Some("b"), "-").edit(1, "d0", "x").edit(1, "d1", "y")
            .act("U", 1, "d0").act("U", 1, "d1"),
        s().seed(1, Some("a"), "-").edit(1, "d0", "b").act("F", 1, "d0").act("F", 1, "d0")
            .act("U", 1, "d0"),
        s().seed(1, Some("a"), "-").edit(1, "d0", "b").expire().act("U", 1, "d0"),
        s().seed(1, Some("a"), "-").edit(1, "d0", "b").expire().list(1, 0).act("F", 1, "d0"),
        s().seed(1, Some("a"), "-").act("D", 1, "d0").expire().act("F", 1, "d0"),
        s().seed(1, Some("a"), "-").edit(1, "d0", "b").expire().save(1, " ").act("F", 1, "d0"),
        s().seed(1, Some("a"), "-").edit(1, "d0", "b").act("U", 1, "x").act("U", 1, "d+0")
            .act("U", 1, "d-0").act("U", 1, "d00").act("U", 1, "")
            .act("U", 1, "d18446744073709551616"),
        s().seed(1, Some("a"), "-").save(1, "a").save(1, "b").act("D", 1, "d1").save(1, "b"),
        s().seed(1, None, "-").save(1, "x").act("D", 1, "d0").act("U", 1, "d0"),
        s().seed(1, Some("a"), "f0").edit(1, "d0", "b").act("U", 1, "d0").list(1, 0),
        s().seed(1, Some("a"), "-").edit(1, "d0", "b").act("D", 1, "d1").act("U", 1, "d1")
            .list(1, 0).edit(1, "d2", "c").act("U", 1, "d2"),
        s().edit(1, "d0", "a").act("D", 1, "d0").act("U", 1, "d0").act("F", 1, "d0").list(1, 0),
        s().seed(1, Some("x"), "-").edit(1, "d0", &big).edit(1, "d1", &over).act("U", 1, "d0"),
        s().seed(1, Some("a"), "-").edit(1, "d0", "b").act("U", 1, "d-0").act("F", 1, "d-0"),
        s().seed(2, Some("a"), "-").edit(2, "d0", "b").expire().list(2, 0).act("U", 2, "d0"),
    ];
    scripts.push(paging());
    let mut out: Vec<String> = scripts.into_iter().map(|script| script.0).collect();
    out.extend(broken());
    out
}

/// More drafts than a page, and every kind of cursor.
fn paging() -> Script {
    let mut script = Script::default();
    for i in 0..24 {
        let project = if i % 4 == 3 { 2 } else { 1 };
        script = script.seed(project, Some(&format!("draft {i}")), "-");
    }
    script
        .list(1, 0)
        .list(1, 5)
        .list(1, 6)
        .list(1, 1)
        .list(1, -1)
        .list(1, i64::MAX)
        .list(1, i64::MIN)
        .list(2, 39)
        .edit(1, "d0", "moved")
        .list(1, 0)
}

/// Scripts Rust refuses to run: Kern must refuse them too.
fn broken() -> Vec<String> {
    [
        "Q 1 x\n", "L 1\n", "L 1 0", "L 1 0 \n", "L 1 x\n", "L x 0\n", "L  1 0\n", "V 1 -\n",
        "V 1 5:abc\n", "E 1 d0\n", "E 1 d0 -\n", "T 1\n", "T", "S 3 1:a -\n", "S 0 1:a -\n",
        "S 1 1:a\n", "S 1 1:a x\n", "S 1 1:a 2:f\n", "D 1 d0 \n", "L 1 +9223372036854775808\n",
        "S 1 1:a -\nV 1 1:b\nL 1 0\nX\n", "\n",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect()
}

/// Seeded scripts over a small pool of bodies and families, so edits,
/// removals and undo meet.
fn random(seed: u64, count: usize) -> Vec<String> {
    let bodies = ["a", "b", "hello", " c ", "é\nx", "", " ", "a\0", "a"];
    let families = ["-", "-", "f0", "f1", "d0", "d1", "d2"];
    let ops = ["E", "E", "D", "U", "U", "F", "V", "L", "T"];
    let ids = ["d0", "d1", "d2", "d3", "d4", "d5", "d6", "x"];
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let mut script = Script::default();
        for _ in 0..rng.below(5) {
            let project = if rng.below(4) == 3 { 2 } else { 1 };
            let body = if rng.below(8) == 0 { None } else { Some(rng.pick(&bodies)) };
            script = script.seed(project, body, rng.pick(&families));
        }
        for _ in 0..rng.below(12).saturating_add(1) {
            let project = [1, 1, 1, 1, 2, 2, 3].get(rng.below(7)).copied().unwrap_or(1);
            let id = rng.pick(&ids);
            script = match rng.pick(&ops) {
                "E" => script.edit(project, id, rng.pick(&bodies)),
                "V" => script.save(project, rng.pick(&bodies)),
                "L" => script.list(project, i64::try_from(rng.below(12)).unwrap_or(0)),
                "T" => script.expire(),
                op => script.act(op, project, id),
            };
        }
        out.push(script.0);
    }
    out
}

pub fn pieces() -> Vec<(Rule, Inputs)> {
    let mut scripts = fixed();
    scripts.extend(random(0x5eed_0016, 600));
    let inputs = scripts.into_iter().map(|s| vec![s.into_bytes()]).collect();
    vec![(Rule::text("draft_manage", 1, draft_manage), inputs)]
}
