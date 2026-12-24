//! Finds a person's own prompts in the transcripts agents keep.
use super::{App, Said};
use crate::{Error, Profile, Result, Store};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// The most transcripts looked at, and lines in one of them.
const FILES: usize = 20_000;
const LINES: usize = 4_000_000;
/// A longer line is a tool's output, and a longer prompt a pasted file.
const LINE: usize = 512 * 1024;
const PROMPT: usize = 64 * 1024;
const WORKERS: usize = 4;

#[derive(Clone)]
struct Kept {
    stamp: (u64, Option<SystemTime>),
    said: Vec<Said>,
}

/// Remembers what each transcript held, so only the changed ones are read
/// again.
#[derive(Clone, Default)]
pub struct Reader {
    files: BTreeMap<PathBuf, Kept>,
}

fn stamp(path: &Path) -> Option<(u64, Option<SystemTime>)> {
    let info = path.metadata().ok()?;
    info.is_file().then(|| (info.len(), info.modified().ok()))
}

fn transcripts(root: &Path, found: &mut BTreeSet<PathBuf>) {
    let mut level = vec![root.to_path_buf()];
    for _ in 0..6 {
        let mut next = Vec::new();
        for folder in level {
            let Ok(entries) = std::fs::read_dir(folder) else {
                continue;
            };
            for entry in entries.flatten().take(FILES) {
                let path = entry.path();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    // Claude keeps its own helpers' conversations here.
                    if path.file_name().is_none_or(|n| n != "subagents") {
                        next.push(path);
                    }
                } else if path.extension().is_some_and(|e| e == "jsonl") && found.len() < FILES {
                    found.insert(path);
                }
            }
        }
        level = next;
    }
}

/// The folders where Claude and Codex keep transcripts, for every account.
fn roots(profiles: &[Profile]) -> BTreeSet<(PathBuf, App)> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut all = BTreeSet::new();
    let mut add = |base: Option<PathBuf>, app: App, folder: &str| {
        if let Some(path) = base.and_then(|b| b.join(folder).canonicalize().ok()) {
            all.insert((path, app));
        }
    };
    let own = |name: &str| home.as_ref().map(|h| h.join(name));
    add(own(".claude"), App::Claude, "projects");
    add(own(".codex"), App::Codex, "sessions");
    for profile in profiles.iter().take(64) {
        match profile.command.as_str() {
            "claude" => add(profile.home.clone(), App::Claude, "projects"),
            "codex" => add(profile.home.clone(), App::Codex, "sessions"),
            _ => (),
        }
    }
    all
}

/// How messages begin that an app or another agent wrote in a person's place.
const MADE: [&str; 15] = [
    "# AGENTS.md",
    "<",
    "/",
    "[Request interrupted",
    "This session is being continued",
    "Caveat:",
    "Delegated task",
    "Background command ",
    "Context handoff",
    "Shared context",
    "Continue where you left off",
    "[Historical ",
    "[T3 Code",
    "Note: the T3 server",
    "Act as the ",
];

/// A text this long that returns word for word this often is a schedule or a
/// template. Nobody types it again.
const LONG: usize = 300;
const AGAIN: usize = 3;

pub(super) fn drop_templates(all: &mut Vec<Said>) {
    let mut times: BTreeMap<String, usize> = BTreeMap::new();
    for said in all.iter().filter(|s| s.body.len() >= LONG) {
        let count = times.entry(said.body.clone()).or_default();
        *count = count.saturating_add(1);
    }
    all.retain(|s| times.get(&s.body).is_none_or(|n| *n < AGAIN));
}

fn text(content: &Value) -> String {
    if let Some(text) = content.as_str() {
        return text.to_owned();
    }
    let parts = content.as_array().map_or_default(Vec::as_slice);
    parts
        .iter()
        .take(256)
        .filter_map(|p| p.get("text")?.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Drops what apps add around a person's words: `<system-reminder>` blocks
/// and the like. A message that is only such a block was not typed.
pub(super) fn typed(body: &str) -> Option<String> {
    let mut rest = body.trim();
    let mut kept = String::new();
    for _ in 0..64 {
        let Some(open) = rest.find('<') else { break };
        let (before, tail) = rest.split_at_checked(open)?;
        let name: String = tail
            .chars()
            .skip(1)
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .take(64)
            .collect();
        let close = format!("</{name}>");
        kept.push_str(before);
        if name.contains(['-', '_'])
            && let Some(end) = tail.find(&close)
        {
            rest = tail
                .get(end.saturating_add(close.len())..)
                .unwrap_or_default();
        } else {
            kept.push('<');
            rest = tail.get(1..).unwrap_or_default();
        }
    }
    kept.push_str(rest);
    let mark = |line: &&str| !line.starts_with("[File: ") && !line.starts_with("[Image: ");
    let kept = kept.lines().filter(mark).collect::<Vec<_>>().join("\n");
    let kept = kept.trim();
    (!kept.is_empty() && kept.len() <= PROMPT && !MADE.iter().any(|m| kept.starts_with(m)))
        .then(|| kept.to_owned())
}

fn moment(v: &Value) -> Option<i64> {
    let at = OffsetDateTime::parse(v.get("timestamp")?.as_str()?, &Rfc3339).ok()?;
    Some(at.unix_timestamp())
}

fn truthy(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

pub(super) fn claude(v: &Value) -> Option<String> {
    let person = v
        .get("promptSource")
        .and_then(Value::as_str)
        .is_none_or(|s| s != "system");
    let added = ["isMeta", "isSidechain", "isCompactSummary"]
        .iter()
        .any(|key| truthy(v, key));
    if v.get("type")?.as_str()? != "user" || added || !person {
        return None;
    }
    typed(&text(v.pointer("/message/content")?))
}

pub(super) fn codex(v: &Value) -> Option<String> {
    let part = v.get("payload")?;
    let user = part.get("type")?.as_str()? == "message" && part.get("role")?.as_str()? == "user";
    if !user {
        return None;
    }
    typed(&text(part.get("content")?))
}

/// A Codex session another agent started, by its first line.
fn helper(line: &str) -> bool {
    line.contains("\"thread_source\":\"subagent\"") || line.contains("\"source\":{\"subagent\"")
}

fn scan(path: &Path, app: App) -> Vec<Said> {
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let mut lines = BufReader::with_capacity(1 << 20, file);
    let mut bytes = Vec::new();
    let mut said: Vec<Said> = Vec::new();
    for number in 0..LINES {
        bytes.clear();
        match lines.read_until(b'\n', &mut bytes) {
            Ok(n) if n > 0 => (),
            _ => break,
        }
        if number > 0 && bytes.len() > LINE {
            continue;
        }
        let Ok(line) = std::str::from_utf8(&bytes) else {
            continue;
        };
        if number == 0 && app == App::Codex && helper(line) {
            return Vec::new();
        }
        if !line.contains("\"role\":\"user\"") || line.contains("\"tool_result\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let body = if app == App::Codex {
            codex(&v)
        } else {
            claude(&v)
        };
        if let Some(body) = body {
            said.push(Said {
                at: moment(&v),
                app,
                body,
            });
        }
    }
    said
}

impl Reader {
    /// Every prompt on this computer, oldest first. It reads transcripts, so
    /// call it on a worker thread.
    /// # Errors
    /// Returns storage errors.
    pub fn read(&mut self, store: &Store) -> Result<Vec<Said>> {
        self.gather(store, roots(&store.configured()?))
    }

    pub(super) fn gather(
        &mut self,
        store: &Store,
        roots: BTreeSet<(PathBuf, App)>,
    ) -> Result<Vec<Said>> {
        let mut all = store.own_prompts()?;
        self.refresh(roots)?;
        all.extend(self.files.values().flat_map(|f| f.said.iter().cloned()));
        all.sort_by(|a, b| (a.at, a.app, &a.body).cmp(&(b.at, b.app, &b.body)));
        // BooCode's prompts reach Claude and Codex, whose transcripts repeat
        // them moments later. A resumed session repeats its past.
        let mut last: BTreeMap<String, Option<i64>> = BTreeMap::new();
        all.retain(|s| {
            let before = last.insert(s.body.clone(), s.at);
            before.is_none_or(|then| match (then, s.at) {
                (Some(then), Some(now)) => now.saturating_sub(then) > 60,
                _ => false,
            })
        });
        drop_templates(&mut all);
        Ok(all)
    }

    fn refresh(&mut self, roots: BTreeSet<(PathBuf, App)>) -> Result<()> {
        let mut wanted = Vec::new();
        let mut present = BTreeSet::new();
        for (root, app) in roots {
            let mut found = BTreeSet::new();
            transcripts(&root, &mut found);
            for path in found {
                let Some(stamp) = stamp(&path) else { continue };
                if self.files.get(&path).is_none_or(|k| k.stamp != stamp) {
                    wanted.push((path.clone(), app, stamp));
                }
                present.insert(path);
            }
        }
        self.files.retain(|path, _| present.contains(path));
        // The largest go first, so the last one never waits alone.
        wanted.sort_by_key(|(_, _, stamp)| stamp.0);
        let queue = Mutex::new(wanted);
        let done = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..WORKERS {
                scope.spawn(|| {
                    for _ in 0..FILES {
                        let next = queue.lock().ok().and_then(|mut q| q.pop());
                        let Some((path, app, stamp)) = next else {
                            break;
                        };
                        let said = scan(&path, app);
                        if let Ok(mut done) = done.lock() {
                            done.push((path, Kept { stamp, said }));
                        }
                    }
                });
            }
        });
        let done = done
            .into_inner()
            .map_err(|_| Error::Invalid("Could not read the transcripts".into()))?;
        self.files.extend(done);
        Ok(())
    }
}

impl Store {
    pub(super) fn own_prompts(&self) -> Result<Vec<Said>> {
        let db = self.db()?;
        let mut rows = db.prepare(
            "SELECT m.body,t.at FROM messages m LEFT JOIN message_times t ON t.message=m.id
             WHERE m.role='user' AND m.body!='Go on with the goal.' AND coalesce(m.source,'') NOT GLOB 'fork:*'
             AND coalesce(m.source,'') NOT GLOB 'away:*' ORDER BY m.id LIMIT 200000",
        )?;
        let said = rows
            .query_map([], |row| {
                Ok(Said {
                    body: row.get(0)?,
                    at: row.get(1)?,
                    app: App::BooCode,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(said
            .into_iter()
            .filter_map(|s| {
                Some(Said {
                    body: typed(&s.body)?,
                    ..s
                })
            })
            .collect())
    }
}
