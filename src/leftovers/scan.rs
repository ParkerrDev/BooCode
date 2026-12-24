//! The walk over the places agents use.
use super::{Found, Item, Kind, Part, Verdict, git, now};
use crate::{Result, Store};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

const WALKERS: usize = 4;
/// Entries read in one folder tree at most.
const ENTRIES: u64 = 20_000_000;
/// What changed this recently may still be in use.
pub(super) const RECENT: i64 = 3_600;
pub(super) const TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55";

/// Where agents keep folders of their own, and how deep each one starts.
const PLACES: [(&str, usize); 9] = [
    (".t3/projects", 1),
    (".t3/scratch", 1),
    (".t3/worktrees", 2),
    (".codex/worktrees", 2),
    (".cursor/worktrees", 2),
    (".claude/worktrees", 1),
    (".config/superpowers/worktrees", 2),
    (".gemini/tmp", 1),
    (".local/share/opencode/worktree", 2),
];

#[derive(Clone, Copy, Default)]
pub(super) struct Size {
    pub bytes: u64,
    pub used: i64,
}

impl Size {
    fn add(&mut self, other: Self) {
        self.bytes = self.bytes.saturating_add(other.bytes);
        self.used = self.used.max(other.used);
    }
}

/// A copy used this recently may be where somebody goes on working.
const FRESH: i64 = 14 * 86_400;

fn tagged(dir: &Path) -> bool {
    fs::read_to_string(dir.join("CACHEDIR.TAG")).is_ok_and(|t| t.starts_with(TAG))
}

/// Btrfs and its like report sizes from before they compressed the files.
fn packed(home: &Path) -> bool {
    let mounts = fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    mounts
        .lines()
        .filter_map(|line| {
            let mut parts = line.split(' ');
            let at = parts.nth(1)?;
            home.starts_with(at).then(|| {
                (
                    at.len(),
                    parts.nth(1).is_some_and(|o| o.contains("compress")),
                )
            })
        })
        .max_by_key(|(length, _)| *length)
        .is_some_and(|(_, packed)| packed)
}

/// A folder cargo writes into: a profile, or one for another system.
fn cargo(dir: &Path) -> bool {
    let profile = |d: &Path| d.join(".fingerprint").is_dir() || d.join(".cargo-lock").is_file();
    tagged(dir)
        || profile(dir)
        || fs::read_dir(dir)
            .into_iter()
            .flatten()
            .take(16)
            .filter_map(std::result::Result::ok)
            .any(|e| profile(&e.path()))
}

/// Why a folder can be made again, when it can.
pub(super) fn build(dir: &Path) -> Option<&'static str> {
    let beside = |names: &[&str]| {
        dir.parent()
            .is_some_and(|p| names.iter().any(|n| p.join(n).is_file()))
    };
    match dir.file_name()?.to_str()? {
        "node_modules" if beside(&["package.json"]) => Some("The next install brings it back"),
        ".next" | ".turbo" | ".parcel-cache" if beside(&["package.json"]) => {
            Some("The next build makes it again")
        }
        ".venv" | "venv"
            if dir.join("pyvenv.cfg").is_file()
                && beside(&["requirements.txt", "pyproject.toml", "uv.lock"]) =>
        {
            Some("The next install brings it back")
        }
        _ if tagged(dir) => Some("The next build makes it again"),
        "target" if beside(&["Cargo.toml"]) && cargo(dir) => Some("The next build makes it again"),
        _ => None,
    }
}

pub(super) struct Walk<'a> {
    pub stop: &'a AtomicBool,
    /// Bytes seen so far, for whoever waits.
    pub seen: &'a AtomicU64,
    /// The folders conversations work in.
    pub threads: &'a [PathBuf],
}

impl Walk<'_> {
    /// Measures a folder. What can be made again is listed, not counted.
    pub fn measure(&self, root: &Path, mut found: Option<&mut Vec<PathBuf>>) -> Size {
        let mut size = Size::default();
        let mut left = vec![root.to_owned()];
        let mut entries = 0_u64;
        while let Some(dir) = left.pop() {
            if self.stop.load(Ordering::Relaxed) || entries > ENTRIES {
                break;
            }
            let mut here = 0_u64;
            for entry in fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .filter_map(std::result::Result::ok)
            {
                entries = entries.saturating_add(1);
                let Ok(meta) = entry.metadata() else { continue };
                here = here.saturating_add(meta.blocks().saturating_mul(512));
                size.used = size.used.max(meta.mtime());
                if !meta.is_dir() {
                    continue;
                }
                let path = entry.path();
                match &mut found {
                    Some(list) if build(&path).is_some() => list.push(path),
                    _ => left.push(path),
                }
            }
            size.bytes = size.bytes.saturating_add(here);
            self.seen.fetch_add(here, Ordering::Relaxed);
        }
        size
    }

    /// A build folder: what a tool made in it, and what somebody else put
    /// there. Each folder in it can go alone, so one in use stays.
    fn parts(&self, dir: &Path) -> (Vec<Part>, Size) {
        let (mut parts, mut rest) = (Vec::new(), Size::default());
        // A build folder by any name may hold what somebody put beside the
        // build.
        let split = dir.file_name().is_some_and(|n| n == "target")
            || fs::read_dir(dir)
                .into_iter()
                .flatten()
                .take(64)
                .filter_map(std::result::Result::ok)
                .any(|e| cargo(&e.path()));
        if !split {
            let size = self.measure(dir, None);
            return (vec![part(dir, size)], rest);
        }
        for entry in fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(std::result::Result::ok)
        {
            let path = entry.path();
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                if let Ok(meta) = entry.metadata() {
                    rest.add(Size {
                        bytes: meta.blocks().saturating_mul(512),
                        used: meta.mtime(),
                    });
                }
                continue;
            }
            let size = self.measure(&path, None);
            let named = entry.file_name();
            if cargo(&path) || matches!(named.to_str(), Some("doc" | "tmp" | "package")) {
                parts.push(part(&path, size));
            } else {
                rest.add(size);
            }
        }
        (parts, rest)
    }
}

fn part(path: &Path, size: Size) -> Part {
    Part {
        path: path.to_owned(),
        bytes: size.bytes,
        used: size.used,
    }
}

/// The folders programs work in right now.
pub(super) fn occupied() -> BTreeSet<PathBuf> {
    fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .take(32_768)
        .filter_map(|e| fs::read_link(e.ok()?.path().join("cwd")).ok())
        .collect()
}

pub(super) fn busy(path: &Path, used: i64, occupied: &BTreeSet<PathBuf>) -> bool {
    now().saturating_sub(used) < RECENT || occupied.iter().any(|at| at.starts_with(path))
}

/// The first few things in a folder, to recognise it by.
fn contents(folder: &Path) -> String {
    let mut names: Vec<String> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .take(200)
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort_unstable();
    let more = names.len().saturating_sub(4);
    names.truncate(4);
    match (names.is_empty(), more) {
        (true, _) => "Empty".into(),
        (_, 0) => names.join(", "),
        _ => format!("{} and {more} more", names.join(", ")),
    }
}

/// `2026-12-12-fix-the-parser-96aab769` as `fix the parser`.
pub(super) fn plain(folder: &str) -> String {
    let mut words: Vec<&str> = folder.split('-').collect();
    let number = |w: &str| w.chars().all(|c| c.is_ascii_digit());
    if words.len() > 4 && words.iter().take(3).all(|w| number(w)) {
        words.drain(..3);
        if words
            .last()
            .is_some_and(|w| w.len() == 8 && w.chars().all(|c| c.is_ascii_hexdigit()))
        {
            words.pop();
        }
        return words.join(" ");
    }
    folder.to_owned()
}

struct Job {
    path: PathBuf,
    name: String,
    /// An agent's own folder, and not a project the person made.
    whole: bool,
}

fn name(path: &Path) -> String {
    plain(&path.file_name().unwrap_or_default().to_string_lossy())
}

fn descend(at: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(at).into_iter().flatten().take(8192);
    for entry in entries.filter_map(std::result::Result::ok) {
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let path = entry.path();
        if depth <= 1 || path.join(".git").exists() {
            out.push(path);
        } else {
            descend(&path, depth.saturating_sub(1), out);
        }
    }
}

pub(super) fn places(home: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for (place, depth) in PLACES {
        descend(&home.join(place), depth, &mut out);
    }
    out
}

fn jobs(home: &Path, roots: &[PathBuf]) -> VecDeque<Job> {
    let mut seen = BTreeSet::new();
    let own = places(home);
    let projects = roots
        .iter()
        .filter(|r| !own.iter().any(|o| r.starts_with(o)) && r.as_path() != home && r.is_dir());
    let all = own.iter().map(|p| (p, !roots.contains(p)));
    all.chain(projects.map(|p| (p, false)))
        .filter(|(p, _)| seen.insert((*p).clone()))
        .map(|(path, whole)| Job {
            name: name(path),
            path: path.clone(),
            whole,
        })
        .collect()
}

fn look(job: &Job, walk: &Walk<'_>, occupied: &BTreeSet<PathBuf>) -> Vec<Item> {
    let mut builds = Vec::new();
    let mut own = walk.measure(&job.path, Some(&mut builds));
    let mut items = Vec::new();
    for dir in &builds {
        if git::tracked(dir) {
            own.add(walk.measure(dir, None));
            continue;
        }
        let (parts, rest) = walk.parts(dir);
        if !parts.is_empty() {
            items.push(built(job, dir, parts, occupied));
        }
        if rest.bytes > 64 * 1024 * 1024 {
            items.push(beside(job, dir, rest, occupied));
        } else {
            own.add(rest);
        }
    }
    if job.whole {
        let held = walk.threads.iter().any(|t| t.starts_with(&job.path));
        items.push(folder(job, own, occupied, held));
    }
    items
}

fn built(job: &Job, dir: &Path, parts: Vec<Part>, occupied: &BTreeSet<PathBuf>) -> Item {
    let used = parts.iter().map(|p| p.used).max().unwrap_or(0);
    let working = parts
        .iter()
        .filter(|p| busy(&p.path, p.used, occupied))
        .count();
    let bytes = parts
        .iter()
        .fold(0, |sum: u64, p| sum.saturating_add(p.bytes));
    let all = working == parts.len();
    // Someone's own project may need what it installed at any time.
    let yours = !job.whole && !cargo_made(dir);
    let place = dir.strip_prefix(&job.path).unwrap_or(dir).display();
    let why = match working {
        0 => build(dir)
            .unwrap_or("The next build makes it again")
            .to_owned(),
        _ if all => "A build uses it now".into(),
        n => format!("{n} of {} folders are in use and stay", parts.len()),
    };
    Item {
        path: dir.to_owned(),
        name: format!("{} · {place}", job.name),
        kind: Kind::Build,
        verdict: match (all, yours) {
            (true, _) => Verdict::Busy,
            (_, true) => Verdict::Look,
            _ => Verdict::Safe,
        },
        why,
        bytes,
        used,
        parts,
    }
}

fn cargo_made(dir: &Path) -> bool {
    dir.file_name().is_some_and(|n| n == "target") || tagged(dir)
}

/// Files in a build folder that no build made.
fn beside(job: &Job, dir: &Path, size: Size, occupied: &BTreeSet<PathBuf>) -> Item {
    let mut names = Vec::new();
    let mut parts = Vec::new();
    for entry in fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(std::result::Result::ok)
    {
        let path = entry.path();
        let made = matches!(entry.file_name().to_str(), Some("doc" | "tmp" | "package"));
        if entry.file_type().is_ok_and(|t| t.is_dir()) && !made && !cargo(&path) {
            names.push(entry.file_name().to_string_lossy().into_owned());
            parts.push(part(
                &path,
                Size {
                    bytes: 0,
                    used: size.used,
                },
            ));
        }
    }
    names.sort_unstable();
    let more = names.len().saturating_sub(3);
    names.truncate(3);
    let more = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    let working = busy(dir, size.used, occupied);
    Item {
        path: dir.to_owned(),
        name: format!("{} · files beside its build", job.name),
        kind: Kind::Loose,
        verdict: if working {
            Verdict::Busy
        } else {
            Verdict::Look
        },
        why: format!("No build made them: {}{more}", names.join(", ")),
        bytes: size.bytes,
        used: size.used,
        parts,
    }
}

fn folder(job: &Job, size: Size, occupied: &BTreeSet<PathBuf>, held: bool) -> Item {
    let (kind, mut why) = match git::state(&job.path) {
        git::State::Saved => (
            Kind::Copy,
            "Everything in it is pushed or on a branch".into(),
        ),
        git::State::Only(why) => (Kind::Unsaved, why),
        git::State::None if size.bytes == 0 => (Kind::Copy, "Empty".into()),
        git::State::None => (Kind::Loose, contents(&job.path)),
    };
    let verdict = match kind {
        _ if busy(&job.path, size.used, occupied) => Verdict::Busy,
        Kind::Copy if held => {
            why = "A thread works here".into();
            Verdict::Look
        }
        Kind::Copy if size.bytes > 0 && now().saturating_sub(size.used) < FRESH => {
            why = "Used in the last two weeks".into();
            Verdict::Look
        }
        Kind::Copy => Verdict::Safe,
        _ => Verdict::Look,
    };
    Item {
        path: job.path.clone(),
        name: job.name.clone(),
        kind,
        verdict,
        why: if verdict == Verdict::Busy {
            "In use".into()
        } else {
            why
        },
        bytes: size.bytes,
        used: size.used,
        parts: vec![part(&job.path, size)],
    }
}

pub(super) fn scan(home: &Path, roots: &[PathBuf], walk: &Walk<'_>) -> Found {
    let queue = Mutex::new(jobs(home, roots));
    let items = Mutex::new(Vec::new());
    let occupied = occupied();
    std::thread::scope(|scope| {
        for _ in 0..WALKERS {
            scope.spawn(|| {
                while !walk.stop.load(Ordering::Relaxed) {
                    let Some(job) = queue.lock().ok().and_then(|mut q| q.pop_front()) else {
                        break;
                    };
                    let mut new = look(&job, walk, &occupied);
                    if let Ok(mut all) = items.lock() {
                        all.append(&mut new);
                    }
                }
            });
        }
    });
    let mut items = items.into_inner().unwrap_or_default();
    // Two names for one place would count it twice.
    let once: BTreeMap<_, _> = items
        .drain(..)
        .map(|i: Item| ((i.path.clone(), i.kind), i))
        .collect();
    let mut items: Vec<Item> = once.into_values().collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.bytes));
    Found {
        items,
        packed: packed(home),
    }
}

impl Store {
    /// The folders of the person's own projects.
    pub(super) fn project_roots(&self) -> Result<Vec<PathBuf>> {
        let all = self.snapshot()?.projects;
        Ok(all
            .iter()
            .flat_map(|p| &p.roots)
            .map(PathBuf::from)
            .collect())
    }

    fn thread_folders(&self) -> Result<Vec<PathBuf>> {
        let all = self.snapshot()?.threads;
        Ok(all
            .into_iter()
            .filter_map(|t| t.folder.map(PathBuf::from))
            .collect())
    }

    /// Looks through every place agents use. This can take minutes: `seen`
    /// counts the bytes so far, and `stop` ends it without a result.
    /// # Errors
    /// Reports a stopped look and storage errors.
    pub fn look_for_leftovers(&self, stop: &AtomicBool, seen: &AtomicU64) -> Result<Found> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| crate::rpc::invalid("There is no home folder"))?;
        let threads = self.thread_folders()?;
        let walk = Walk {
            stop,
            seen,
            threads: &threads,
        };
        let found = scan(&home, &self.project_roots()?, &walk);
        if stop.load(Ordering::Relaxed) {
            return Err(crate::Error::Stopped);
        }
        self.save_leftovers(&found)?;
        Ok(found)
    }
}
