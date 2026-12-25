//! What T3 Code left in its folder, read without touching it.
use crate::{Source, extensions::Server};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};

const SMALL: u64 = 4 << 20;

/// T3 Code's own threads, and what emptying it would give back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct T3 {
    pub threads: usize,
    pub projects: usize,
    /// Its threads by the agent they are with, the most first.
    pub agents: Vec<Agent>,
    /// Threads an agent is working in now.
    pub running: usize,
    /// Servers it gives to every agent.
    pub servers: Vec<String>,
    pub bytes: u64,
    pub open: bool,
}

/// One agent in T3 Code, with all of its accounts there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Agent {
    pub name: String,
    /// Its command, when this app runs it too.
    pub command: Option<String>,
    pub threads: usize,
    /// What T3 Code calls its accounts.
    pub providers: Vec<String>,
}

/// A provider that is switched on.
pub(super) struct Instance {
    pub id: String,
    pub driver: String,
    pub name: String,
    pub config: Value,
}

/// A server T3 Code has of its own.
pub(super) struct Offered {
    pub name: String,
    pub server: Server,
    /// Values it keeps secret, which do not come along.
    pub asks: Vec<String>,
}

pub(super) fn folder(home: &Path) -> PathBuf {
    home.join(".t3/userdata")
}

pub(super) fn database(home: &Path) -> Option<PathBuf> {
    Source::T3
        .detected(home)
        .then(|| folder(home).join("statev2.sqlite"))
}

fn json(path: &Path) -> Option<Value> {
    let file = fs::File::open(path).ok()?;
    serde_json::from_reader(file.take(SMALL)).ok()
}

pub(super) fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    let text = value.get(key)?.as_str()?.trim();
    (!text.is_empty()).then_some(text)
}

fn settings(home: &Path) -> Value {
    json(&folder(home).join("settings.json")).unwrap_or_default()
}

/// Every provider that is switched on.
pub(super) fn instances(home: &Path) -> Vec<Instance> {
    settings(home)
        .get("providerInstances")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .take(64)
        .filter(|(_, row)| row.get("enabled") == Some(&Value::Bool(true)))
        .filter_map(|(id, row)| {
            let driver = text(row, "driver")?.to_owned();
            let name = text(row, "displayName")
                .filter(|name| crate::accounts::valid_name(name))
                .unwrap_or_else(|| called(&driver));
            Some(Instance {
                id: id.clone(),
                name: name.to_owned(),
                config: row.get("config").cloned().unwrap_or_default(),
                driver,
            })
        })
        .collect()
}

/// The servers it gives to every agent. One that needs a header is not among
/// them: there is no place for it here.
pub(super) fn servers(home: &Path) -> Vec<Offered> {
    settings(home)
        .get("mcpServers")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .take(64)
        .filter(|(_, row)| row.get("enabled") != Some(&Value::Bool(false)))
        .filter_map(|(name, row)| offered(name, row.get("transport")?))
        .collect()
}

fn offered(name: &str, from: &Value) -> Option<Offered> {
    let list = |key: &str| from.get(key).and_then(Value::as_array);
    let mut server = Server::default();
    let mut asks = Vec::new();
    if text(from, "type") == Some("http") {
        if list("headers").is_some_and(|all| !all.is_empty()) || from.get("oauth").is_some() {
            return None;
        }
        server.url = Some(text(from, "url")?.to_owned());
    } else {
        text(from, "command")?.clone_into(&mut server.command);
        let words = list("args").into_iter().flatten().take(64);
        server.args = words.filter_map(|a| Some(a.as_str()?.to_owned())).collect();
        for row in list("env").into_iter().flatten().take(64) {
            let key = text(row, "name")?.to_owned();
            let secret = ["sensitive", "valueRedacted"]
                .iter()
                .any(|flag| row.get(*flag) == Some(&Value::Bool(true)));
            if secret {
                asks.push(key);
            } else {
                let value = row.get("value").and_then(Value::as_str);
                server.env.insert(key, value.unwrap_or_default().to_owned());
            }
        }
    }
    Some(Offered {
        name: name.to_owned(),
        server,
        asks,
    })
}

/// The number of its server's process.
pub(super) fn server(home: &Path) -> Option<i32> {
    let state = json(&folder(home).join("server-runtime.json"))?;
    i32::try_from(state.get("pid")?.as_i64()?).ok()
}

/// Whether T3 Code runs: its process is there and it answers.
pub(super) fn open(home: &Path) -> bool {
    let Some(state) = json(&folder(home).join("server-runtime.json")) else {
        return false;
    };
    let number = |key: &str| state.get(key).and_then(Value::as_i64);
    let alive = number("pid")
        .and_then(|pid| rustix::process::Pid::from_raw(i32::try_from(pid).ok()?))
        .is_some_and(|pid| rustix::process::test_kill_process(pid).is_ok());
    let Some(port) = number("port").and_then(|port| u16::try_from(port).ok()) else {
        return alive;
    };
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    alive && TcpStream::connect_timeout(&address, Duration::from_millis(400)).is_ok()
}

/// Every file that goes when T3 Code is emptied: its conversations, the older
/// copies of them, and what was attached.
pub(super) fn files(home: &Path) -> Vec<PathBuf> {
    let root = folder(home);
    let within = |dir: &Path, wanted: &dyn Fn(&str) -> bool| -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };
        entries
            .take(65_536)
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|kind| kind.is_file()))
            .filter(|e| e.file_name().to_str().is_some_and(wanted))
            .map(|e| e.path())
            .collect()
    };
    let mut all = within(&root, &|name| {
        name == "statev2.sqlite"
            || name.starts_with("statev2.sqlite-")
            || name.starts_with("statev2.sqlite.bak")
    });
    let attached = root.join("attachments");
    if attached.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        all.extend(within(&attached, &|_| true));
    }
    all
}

pub(super) fn bytes(files: &[PathBuf]) -> u64 {
    files
        .iter()
        .filter_map(|path| path.symlink_metadata().ok())
        .fold(0, |sum, meta| sum.saturating_add(meta.len()))
}

/// The person's threads: how many each provider has, and in how many projects.
fn counts(db: &Connection) -> rusqlite::Result<(Vec<(String, usize)>, usize)> {
    let mut stmt = db.prepare(
        "SELECT t.default_provider,t.project_id FROM orchestration_v2_projection_threads t
         JOIN projection_projects p USING(project_id)
         WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL
         AND CASE WHEN json_valid(t.payload_json)
          THEN json_extract(t.payload_json,'$.lineage.relationshipToParent') END IS NOT 'subagent'
         LIMIT 4096",
    )?;
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(String, String)>>>()?;
    let projects: BTreeSet<_> = rows.iter().map(|(_, project)| project).collect();
    let mut by: BTreeMap<&str, usize> = BTreeMap::new();
    for (provider, _) in &rows {
        let count = by.entry(provider).or_default();
        *count = count.saturating_add(1);
    }
    let by = by.into_iter().map(|(name, n)| (name.to_owned(), n));
    Ok((by.collect(), projects.len()))
}

/// Threads with a turn that is not over.
fn running(db: &Connection) -> rusqlite::Result<usize> {
    let count: i64 = db.query_row(
        "SELECT count(DISTINCT r.thread_id) FROM orchestration_v2_projection_runs r
         JOIN orchestration_v2_projection_threads t USING(thread_id)
         WHERE t.deleted_at IS NULL
         AND r.status IN ('queued','preparing','starting','running','waiting')",
        [],
        |r| r.get(0),
    )?;
    Ok(usize::try_from(count).unwrap_or_default())
}

/// Threads by agent. Several accounts of one agent count together.
fn agents(home: &Path, by: Vec<(String, usize)>) -> Vec<Agent> {
    let known: BTreeMap<_, _> = instances(home)
        .into_iter()
        .map(|i| (i.id, i.driver))
        .collect();
    let mut all: Vec<Agent> = Vec::new();
    for (provider, threads) in by {
        let driver = known
            .get(&provider)
            .map_or(provider.as_str(), String::as_str);
        // An account that is gone keeps its agent's name in front.
        let driver = DRIVERS
            .iter()
            .map(|(driver, ..)| *driver)
            .find(|d| provider == *d || provider.starts_with(&format!("{d}_")))
            .filter(|_| !known.contains_key(&provider))
            .unwrap_or(driver);
        let name = called(driver);
        if let Some(agent) = all.iter_mut().find(|a| a.name == name) {
            agent.threads = agent.threads.saturating_add(threads);
            agent.providers.push(provider);
        } else {
            all.push(Agent {
                name: name.to_owned(),
                command: command(driver).map(str::to_owned),
                threads,
                providers: vec![provider],
            });
        }
    }
    all.sort_by_key(|a| std::cmp::Reverse(a.threads));
    all
}

impl T3 {
    pub(super) fn look(home: &Path) -> Option<Self> {
        let path = database(home)?;
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
        db.pragma_update(None, "trusted_schema", false).ok()?;
        db.busy_timeout(Duration::from_secs(5)).ok()?;
        let (by, projects) = counts(&db).ok()?;
        let open = open(home);
        Some(Self {
            threads: by.iter().map(|(_, n)| n).sum(),
            projects,
            agents: agents(home, by),
            running: if open {
                running(&db).unwrap_or_default()
            } else {
                0
            },
            servers: servers(home).into_iter().map(|s| s.name).collect(),
            bytes: bytes(&files(home)),
            open,
        })
    }
}

/// T3 Code's name for each agent, how people call it, and its command when
/// this app runs it too.
const DRIVERS: [(&str, &str, Option<&str>); 7] = [
    ("claudeAgent", "Claude", Some("claude")),
    ("codex", "Codex", Some("codex")),
    ("opencode", "OpenCode", Some("opencode")),
    ("grok", "Grok", Some("grok")),
    ("antigravity", "Antigravity", Some("agy")),
    ("cursor", "Cursor", None),
    ("acpRegistry", "Other agents", None),
];

fn called(driver: &str) -> &str {
    let known = DRIVERS.iter().find(|(d, ..)| *d == driver);
    known.map_or(driver, |(_, name, _)| name)
}

pub(super) fn command(driver: &str) -> Option<&'static str> {
    DRIVERS.iter().find(|(d, ..)| *d == driver)?.2
}
