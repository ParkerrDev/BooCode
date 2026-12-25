//! The setups that resets put aside, and whether anything new would be lost.
use crate::{Result, Store};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::{fs, path::Path, time::Duration};

/// Files that are only there once the person chose something.
const CHOSEN: [&str; 5] = [
    "providers.json",
    "preferences.json",
    "keybindings.json",
    "computers.json",
    "refine.md",
];

/// Tables a first start fills by itself.
const ITS_OWN: [&str; 13] = [
    "projects",
    "folder_identities",
    "sqlite_sequence",
    "settings",
    "interface",
    "loose_folders",
    "upstream_heads",
    "upstream_reviews",
    "source_cache",
    "analysis_cache",
    "analysis_backoff",
    "notice_marks",
    "seen_models",
];

/// Entries looked at to say how big a setup is.
const ENTRIES: usize = 8192;
/// Values looked at in one saved window.
const VALUES: usize = 65_536;

/// A setup from before a reset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Earlier {
    /// When it was put aside, in UTC: 20261224172930.
    pub moment: u64,
    /// The same in seconds since 1970.
    pub at: i64,
    pub threads: usize,
    pub bytes: u64,
}

/// `setup-20261224-172930` for 20261224172930.
pub(super) fn name(moment: u64) -> String {
    format!(
        "setup-{:08}-{:06}",
        moment.div_euclid(1_000_000),
        moment.rem_euclid(1_000_000)
    )
}

fn moment(folder: &str) -> Option<u64> {
    let found = folder
        .strip_prefix("setup-")?
        .replacen('-', "", 1)
        .parse()
        .ok()?;
    (name(found) == folder).then_some(found)
}

fn seconds(moment: u64) -> Option<i64> {
    let part = |place: u64| {
        let digits = moment.checked_div(place)?.checked_rem(100)?;
        u8::try_from(digits).ok()
    };
    let year = i32::try_from(moment.checked_div(10_000_000_000)?).ok()?;
    let month = time::Month::try_from(part(100_000_000)?).ok()?;
    let date = time::Date::from_calendar_date(year, month, part(1_000_000)?).ok()?;
    // Setups of one second are told apart by counting on.
    let day = date.midnight().assume_utc().unix_timestamp();
    [(10_000, 3_600), (100, 60), (1, 1)]
        .into_iter()
        .try_fold(day, |all, (place, unit)| {
            all.checked_add(i64::from(part(place)?).checked_mul(unit)?)
        })
}

/// Read a database as it is, without a file being made beside it.
fn still(path: &Path) -> Option<Connection> {
    let path = path.to_str()?.replace('%', "%25");
    let path = path.replace('?', "%3f").replace('#', "%23");
    Connection::open_with_flags(
        format!("file:{path}?immutable=1"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .ok()
}

fn threads(folder: &Path) -> Option<usize> {
    let count: i64 = still(&folder.join("state.db"))?
        .query_row(
            "SELECT count(*) FROM threads WHERE coalesce(source,'') NOT GLOB 'away:*'",
            [],
            |r| r.get(0),
        )
        .ok()?;
    usize::try_from(count).ok()
}

fn bytes(folder: &Path) -> u64 {
    walkdir::WalkDir::new(folder)
        .into_iter()
        .take(ENTRIES)
        .filter_map(|entry| entry.ok()?.metadata().ok())
        .filter(fs::Metadata::is_file)
        .fold(0, |sum, file| sum.saturating_add(file.len()))
}

/// When each setup in `backups` was put aside, the latest first.
pub(super) fn moments(directory: &Path) -> Vec<u64> {
    let Ok(entries) = fs::read_dir(directory.join("backups")) else {
        return Vec::new();
    };
    let mut all: Vec<u64> = entries
        .take(4096)
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.path().join("state.db").is_file())
        .filter_map(|entry| moment(entry.file_name().to_str()?))
        .collect();
    all.sort_unstable_by(|a, b| b.cmp(a));
    all
}

/// Whether nothing of the person's is in this workspace yet: no thread, no
/// saved words or tasks, no paired device and nothing that was set up.
pub(super) fn untouched(directory: &Path) -> bool {
    let chosen = CHOSEN.iter().any(|name| directory.join(name).exists());
    let added = fs::read_dir(directory.join("extensions")).is_ok_and(|mut d| d.next().is_some());
    !chosen
        && !added
        && !drafted(directory)
        && blank(directory).unwrap_or(false)
        && alone(directory).unwrap_or(false)
}

/// Whether a window or a terminal kept something that was not sent. In
/// `seats` a file is only there while there is.
fn drafted(directory: &Path) -> bool {
    let seats = fs::read_dir(directory.join("seats"));
    let left = seats.is_ok_and(|all| {
        all.filter_map(std::result::Result::ok)
            .any(|seat| seat.path().extension().is_some_and(|e| e == "json"))
    });
    left || ["desktop", "terminal"]
        .iter()
        .flat_map(|client| (1..=16).map(move |slot| format!("{client}-{slot}.json")))
        .filter_map(|name| crate::session::read(&directory.join(name)).ok().flatten())
        .any(written)
}

fn written(saved: Value) -> bool {
    let mut left = vec![saved];
    for _ in 0..VALUES {
        match left.pop() {
            None => return false,
            Some(Value::Array(items)) => left.extend(items),
            Some(Value::Object(fields)) => {
                let draft = fields.get("draft").and_then(Value::as_str);
                if draft.is_some_and(|words| !words.trim().is_empty()) {
                    return true;
                }
                left.extend(fields.into_iter().map(|(_, value)| value));
            }
            Some(_) => (),
        }
    }
    true
}

fn open(path: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::from_secs(5))?;
    Ok(db)
}

/// Nothing in the database but what the app writes by itself. A table that is
/// not known here counts as the person's.
fn blank(directory: &Path) -> Result<bool> {
    let path = directory.join("state.db");
    if !path.exists() {
        return Ok(true);
    }
    let db = open(&path)?;
    let tables: Vec<String> = db
        .prepare("SELECT name FROM sqlite_master WHERE type='table' LIMIT 1024")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for table in tables.iter().filter(|t| !ITS_OWN.contains(&t.as_str())) {
        let name = table.replace('"', "\"\"");
        let used = format!("SELECT EXISTS(SELECT 1 FROM \"{name}\")");
        if db.query_row(&used, [], |r| r.get::<_, bool>(0))? {
            return Ok(false);
        }
    }
    // The first project is made at the first start.
    Ok(db.query_row(
        "SELECT NOT EXISTS(SELECT 1 FROM projects WHERE id<>1 AND
          substr(coalesce(json_extract(roots,'$[0]'),''),1,length(?1))<>?1)",
        [directory.to_string_lossy()],
        |r| r.get(0),
    )?)
}

/// No phone and no computer is paired.
fn alone(directory: &Path) -> Result<bool> {
    let path = directory.join("pairing.db");
    if !path.exists() {
        return Ok(true);
    }
    let db = open(&path)?;
    if !db.table_exists(None, "devices")? {
        return Ok(true);
    }
    Ok(db.query_row("SELECT NOT EXISTS(SELECT 1 FROM devices)", [], |r| r.get(0))?)
}

impl Store {
    /// Every setup a reset put aside, the latest first.
    #[must_use]
    pub fn earlier(&self) -> Vec<Earlier> {
        let folder = |moment| self.directory().join("backups").join(name(moment));
        moments(self.directory())
            .into_iter()
            .take(super::KEPT)
            .map(|moment| Earlier {
                moment,
                at: seconds(moment).unwrap_or_default(),
                threads: threads(&folder(moment)).unwrap_or_default(),
                bytes: bytes(&folder(moment)),
            })
            .collect()
    }

    /// Whether an earlier setup can come back without anything new being lost.
    #[must_use]
    pub fn untouched(&self) -> bool {
        untouched(self.directory())
    }
}
