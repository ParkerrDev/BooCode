//! Draft sync between devices: `Store::import_drafts` (with `merge`) and
//! `Store::draft_changes` in `src/drafts.rs`, run on a fresh private
//! store per case with fixed project names.

use crate::cases::{Rng, Rule};
use crate::checks::STATE;
use omarchycode::{Store, drafts::Change};
use std::{fs, path::PathBuf};

type Inputs = Vec<Vec<Vec<u8>>>;

/// Project aliases in scripts: `w` the store's first project, `a` alpha,
/// `b` one of two projects named beta (so never eligible). Others are
/// literal keys no project has.
const LOCAL: &str = "w a";

/// A string as its byte length, a colon and its bytes; none as `-`.
fn piece(out: &mut String, text: Option<&str>) {
    match text {
        Some(text) => {
            out.push_str(&text.len().to_string());
            out.push(':');
            out.push_str(text);
        }
        None => out.push('-'),
    }
}

/// Reads one piece at the start of `rest`: the text or none, and what
/// follows it.
fn take(rest: &str) -> Option<(Option<&str>, &str)> {
    if let Some(after) = rest.strip_prefix('-') {
        return Some((None, after));
    }
    let (len, after) = rest.split_once(':')?;
    let len: usize = len.parse().ok()?;
    let text = after.get(..len)?;
    Some((Some(text), after.get(len..)?))
}

struct Fixture {
    store: Store,
    keys: Vec<(String, String)>,
}

impl Fixture {
    /// A store whose first project is `Workspace`, then alpha and two
    /// betas.
    fn new(n: usize) -> Option<Self> {
        let base = PathBuf::from(std::env::var_os(STATE)?).join(format!("sync-{n}"));
        let home = base.join("Workspace");
        fs::create_dir_all(&home).ok()?;
        std::env::set_current_dir(&home).ok()?;
        let store = Store::at(base.join("store")).ok()?;
        for (i, name) in ["alpha", "beta", "beta"].iter().enumerate() {
            let root = base.join(format!("root-{i}"));
            fs::create_dir_all(&root).ok()?;
            store.project(name, &[root.to_str()?.to_owned()]).ok()?;
        }
        let hash = |name: &str| blake3::hash(name.as_bytes()).to_hex().to_string();
        let keys = vec![
            ("w".to_owned(), hash("Workspace")),
            ("a".to_owned(), hash("alpha")),
            ("b".to_owned(), hash("beta")),
        ];
        Some(Self { store, keys })
    }

    fn key(&self, alias: &str) -> String {
        self.keys
            .iter()
            .find(|(a, _)| a == alias)
            .map_or_else(|| alias.to_owned(), |(_, k)| k.clone())
    }

    fn alias(&self, key: &str) -> String {
        self.keys
            .iter()
            .find(|(_, k)| k == key)
            .map_or_else(|| key.to_owned(), |(a, _)| a.clone())
    }

    /// One change after `C `: seq, then pieces for project, id, body and
    /// family, each after a space, and a line feed. Returns it and the
    /// rest of the script.
    fn change<'s>(&self, rest: &'s str) -> Option<(Change, &'s str)> {
        let (seq, rest) = rest.split_once(' ')?;
        let (project, rest) = take(rest)?;
        let (id, rest) = take(rest.strip_prefix(' ')?)?;
        let (body, rest) = take(rest.strip_prefix(' ')?)?;
        let (family, rest) = take(rest.strip_prefix(' ')?)?;
        let rest = rest.strip_prefix('\n')?;
        let mut value = serde_json::json!({
            "seq": seq.parse::<i64>().ok()?,
            "project": self.key(project?),
            "id": id?,
            "body": body,
        });
        if let (Some(family), Some(map)) = (family, value.as_object_mut()) {
            map.insert("family".into(), family.into());
        }
        Some((serde_json::from_value(value).ok()?, rest))
    }
}

/// Every row peers can fetch, page by page: `seq project id body family`
/// lines, a `|` line after each page.
fn listing(fx: &Fixture, out: &mut String) -> Option<()> {
    let shared = fx.store.draft_projects().ok()?;
    let mut after = 0;
    for _ in 0..10_000 {
        let page = fx.store.draft_changes(&shared, after).ok()?;
        let Some(last) = page.last() else {
            return Some(());
        };
        after = last.seq;
        for row in &page {
            let value = serde_json::to_value(row).ok()?;
            let text = |name: &str| value.get(name).and_then(|v| v.as_str()).map(str::to_owned);
            out.push_str(&row.seq.to_string());
            out.push(' ');
            piece(out, Some(&fx.alias(&text("project")?)));
            out.push(' ');
            piece(out, text("id").as_deref());
            out.push(' ');
            piece(out, text("body").as_deref());
            out.push(' ');
            piece(out, row.family.as_deref());
            out.push('\n');
        }
        out.push_str("|\n");
    }
    None
}

/// Fields: the eligible aliases (always `w a`) and the script: `P AFTER
/// SHARED` (aliases joined by commas) and a line feed starts a page, `C
/// SEQ PROJECT ID BODY FAMILY` and a line feed adds a change, strings as
/// pieces. Each page's result (`ok NEXT` or the error), then the listing.
fn draft_sync(fields: &[&str]) -> Option<Vec<u8>> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let mut rest = *fields.get(1)?;
    let fx = Fixture::new(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))?;
    let mut out = String::new();
    while !rest.is_empty() {
        let (head, after_head) = rest.strip_prefix("P ")?.split_once('\n')?;
        rest = after_head;
        let (after, shared) = head.split_once(' ').unwrap_or((head, ""));
        let shared: Vec<String> = shared
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| fx.key(s))
            .collect();
        let mut changes = Vec::new();
        while let Some(line) = rest.strip_prefix("C ") {
            let (change, next) = fx.change(line)?;
            changes.push(change);
            rest = next;
        }
        let result = match fx.store.import_drafts(&shared, after.parse().ok()?, &changes) {
            Ok(next) => format!("ok {next}"),
            Err(error) => error.to_string(),
        };
        out.push_str(&result);
        out.push('\n');
    }
    listing(&fx, &mut out)?;
    fs::remove_dir_all(fx.store.directory().parent()?).ok()?;
    Some(out.into_bytes())
}

const ID_A: &str = "0123456789abcdef0123456789abcdef";
const ID_B: &str = "fedcba9876543210fedcba9876543210";
const ID_UP: &str = "0123456789ABCDEF0123456789ABCDEF";
const F1: &str = "11111111111111111111111111111111";
const F2: &str = "22222222222222222222222222222222";

/// A script under construction.
#[derive(Default)]
struct Script(String);

impl Script {
    fn page(mut self, after: i64, shared: &str) -> Self {
        self.0.push_str("P ");
        self.0.push_str(&after.to_string());
        self.0.push(' ');
        self.0.push_str(shared);
        self.0.push('\n');
        self
    }

    /// A change of `at`, the project alias and the draft id.
    fn change(mut self, seq: i64, at: (&str, &str), body: Option<&str>, family: Option<&str>) -> Self {
        let (project, id) = at;
        self.0.push_str("C ");
        self.0.push_str(&seq.to_string());
        self.0.push(' ');
        piece(&mut self.0, Some(project));
        self.0.push(' ');
        piece(&mut self.0, Some(id));
        self.0.push(' ');
        piece(&mut self.0, body);
        self.0.push(' ');
        piece(&mut self.0, family);
        self.0.push('\n');
        self
    }
}

fn s() -> Script {
    Script::default()
}

/// Hand-picked scripts for merge: removal wins, conflicts, families,
/// owners, the page byte budget and listing pages.
fn merges() -> Vec<Script> {
    let big = "x".repeat(131_072);
    vec![
        s().page(0, "w").change(1, ("w", ID_A), Some("hi"), None)
            .page(1, "w").change(2, ("w", ID_A), None, None)
            .page(2, "w").change(3, ("w", ID_A), Some("hi"), None),
        s().page(0, "w").change(1, ("w", ID_A), Some("hi"), None)
            .page(1, "w").change(2, ("w", ID_A), Some("yo"), None),
        s().page(0, "w").change(1, ("w", ID_A), Some("hi"), Some(F1))
            .page(1, "w").change(2, ("w", ID_A), Some("hi"), Some(F1))
            .page(2, "w").change(3, ("w", ID_A), Some("hi"), Some(F2))
            .page(2, "w").change(3, ("w", ID_A), Some("hi"), None),
        s().page(0, "w").change(1, ("w", ID_A), Some("hi"), None)
            .page(1, "w").change(2, ("w", ID_A), Some("hi"), Some(F1))
            .page(2, "w").change(3, ("w", ID_A), Some("hi"), Some(F1)),
        s().page(0, "w").change(1, ("w", ID_A), None, Some(F1)),
        s().page(0, "w").change(1, ("w", ID_A), Some("hi"), Some(ID_A)),
        s().page(0, "w").change(1, ("w", ID_A), Some("hi"), Some("111")),
        s().page(0, "w").change(1, ("w", ID_A), Some("hi"), Some("1111111111111111111111111111111z")),
        s().page(0, "w").change(1, ("w", ID_A), Some("hi"), Some(&F1.to_uppercase())),
        s().page(0, "w,a").change(1, ("w", ID_A), Some("hi"), None)
            .page(1, "w,a").change(2, ("a", ID_A), Some("hi"), None),
        s().page(0, "w").change(1, ("w", ID_A), Some("hi"), Some(F1))
            .page(1, "w").change(2, ("w", ID_A), None, None),
        s().page(0, "w").change(1, ("w", ID_A), None, None)
            .page(1, "w").change(2, ("w", ID_A), Some("hi"), None),
        s().page(0, "w").change(1, ("w", ID_A), Some(&big), None).change(2, ("w", ID_B), Some(&big), None)
            .change(3, ("w", ID_UP), Some(&big), None)
            .page(3, "w").change(4, ("w", F1), Some(&big), None),
        s().page(0, "w").change(1, ("w", ID_A), Some(&big), None).change(2, ("w", ID_B), Some(&big), None)
            .change(3, ("w", ID_UP), Some(&big), None).change(4, ("w", F1), Some("a"), None),
        s().page(0, "w").change(1, ("w", ID_A), Some(&big), None).change(2, ("w", ID_B), Some(&big), None)
            .change(3, ("w", ID_UP), Some(&big), None)
            .page(3, "w").change(4, ("w", F1), Some("a"), None),
        s().page(0, "w").change(1, ("w", ID_A), Some(&format!("{big}y")), None),
        s().page(0, "w").change(1, ("w", ID_A), Some("hi"), None)
            .page(1, "w").change(2, ("w", ID_B), Some("yo"), None).change(3, ("w", ID_A), Some("zz"), None),
        s().page(0, "w").change(1, ("w", ID_A), Some("hi"), None).change(2, ("w", ID_A), Some("hi"), None),
        s().page(0, "w").change(i64::MAX, ("w", ID_A), Some("hi"), None),
        s().page(0, "w"),
        s(),
    ]
}

/// Hand-picked scripts for the checks on a page and its changes.
fn fixed() -> Vec<String> {
    let mut out = vec![
        s().page(0, "w,a").change(1, ("w", ID_A), Some("hi"), None),
        s().page(-1, "w").change(1, ("w", ID_A), Some("hi"), None),
        s().page(0, "w").change(2, ("w", ID_A), Some("hi"), None).change(2, ("w", ID_B), Some("yo"), None),
        s().page(5, "w").change(5, ("w", ID_A), Some("hi"), None),
        s().page(0, "w").change(1, ("a", ID_A), Some("hi"), None),
        s().page(0, "w,a,b").change(1, ("w", ID_A), Some("hi"), None),
        s().page(0, "x").change(1, ("w", ID_A), Some("hi"), None),
        s().page(0, "w,w").change(1, ("w", ID_A), Some("hi"), None),
        s().page(0, "").change(1, ("w", ID_A), Some("hi"), None),
        s().page(0, "w").change(1, ("w", ID_A), Some(" "), None),
        s().page(0, "w").change(1, ("w", ID_A), Some(""), None),
        s().page(0, "w").change(1, ("w", ID_A), Some("a\0b"), None),
        s().page(0, "w").change(1, ("w", ID_A), Some("hi\nthere é"), None),
        s().page(0, "w").change(1, ("w", &ID_A[..31]), Some("hi"), None),
        s().page(0, "w").change(1, ("w", &format!("{ID_A}0")), Some("hi"), None),
        s().page(0, "w").change(1, ("w", "0123456789abcdeg0123456789abcdef"), Some("hi"), None),
        s().page(0, "w").change(1, ("w", &"é".repeat(16)), Some("hi"), None),
        s().page(0, "w").change(1, ("w", ID_UP), Some("hi"), None).change(2, ("w", ID_A), Some("yo"), None),
    ];
    out.extend(merges());
    let mut many = s().page(0, "w");
    for i in 1..=32 {
        many = many.change(i, ("w", &format!("{i:032x}")), Some("hi"), None);
    }
    many = many.page(32, "w");
    for i in 33..=40 {
        many = many.change(i, ("w", &format!("{i:032x}")), Some("hi"), None);
    }
    out.push(many);
    let mut over = s().page(0, "w");
    for i in 1..=33 {
        over = over.change(i, ("w", &format!("{i:032x}")), Some("hi"), None);
    }
    out.push(over);
    out.into_iter().map(|script| script.0).collect()
}

/// Seeded scripts over small pools, so ids, projects and bodies meet.
fn random(seed: u64, count: usize) -> Vec<String> {
    let ids = [ID_A, ID_B, ID_UP, F1, "abc"];
    let projects = ["w", "a", "b", "zz"];
    let bodies = [None, Some("hi"), Some("yo"), Some(" "), Some("é\n")];
    let families = [None, None, Some(F1), Some(F2), Some(ID_A)];
    let shares = ["w,a", "w", "a", "w,a,b"];
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let mut script = s();
        let mut seq = 0_i64;
        for _ in 0..rng.below(4).saturating_add(1) {
            let after = if rng.below(8) == 0 { seq.saturating_sub(1) } else { seq };
            script = script.page(after, rng.pick(&shares));
            for _ in 0..rng.below(6) {
                let step = i64::try_from(rng.below(3)).unwrap_or(1);
                seq = if rng.below(10) == 0 { seq } else { seq.saturating_add(step).saturating_add(1) };
                let body = bodies.get(rng.below(bodies.len())).copied().flatten();
                let family = families.get(rng.below(families.len())).copied().flatten();
                script = script.change(seq, (rng.pick(&projects), rng.pick(&ids)), body, family);
            }
        }
        out.push(script.0);
    }
    out
}

pub fn pieces() -> Vec<(Rule, Inputs)> {
    let mut scripts = fixed();
    scripts.extend(random(0x5eed_0014, 500));
    let inputs = scripts
        .into_iter()
        .map(|script| vec![LOCAL.as_bytes().to_vec(), script.into_bytes()])
        .collect();
    vec![(Rule::text("draft_sync", 2, draft_sync), inputs)]
}
