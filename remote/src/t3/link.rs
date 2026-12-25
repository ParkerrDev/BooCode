//! The link itself: the code it is made with, the T3 Code it leads to, and
//! the owner-only file that keeps it, beside those of paired computers.
use anyhow::{Context, Result, bail, ensure};
use omarchycode::Store;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const FILE: &str = "t3-code.json";
const LIMIT: u64 = 16 * 1024;
const DAY: i64 = 86_400;

#[derive(Clone, Serialize, Deserialize)]
pub struct Link {
    /// Which T3 Code it is with, as that names itself.
    pub environment: String,
    pub client: String,
    pub token: String,
    /// When T3 Code last took it, in Unix seconds. It lasts for 30 days from
    /// there.
    pub used: i64,
    #[serde(default)]
    pub ended: bool,
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|t| i64::try_from(t.as_secs()).ok())
        .unwrap_or_default()
}

fn folder(store: &Store) -> PathBuf {
    store.directory().join("devices")
}

impl Link {
    pub fn load(store: &Store) -> Result<Option<Self>> {
        let file = match File::open(folder(store).join(FILE)) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let meta = file.metadata()?;
        ensure!(
            meta.is_file()
                && meta.len() <= LIMIT
                && meta.permissions().mode().trailing_zeros() >= 6,
            "Expected an owner-only file"
        );
        let mut raw = Vec::new();
        file.take(LIMIT).read_to_end(&mut raw)?;
        // The error would quote the file, and with it the key.
        let link = serde_json::from_slice(&raw).ok();
        Ok(Some(link.context("The file of the link is damaged")?))
    }

    pub fn save(&self, store: &Store) -> Result<()> {
        let folder = folder(store);
        fs::create_dir_all(&folder)?;
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700))?;
        // Such a file is the owner's alone from the start.
        let mut next = tempfile::NamedTempFile::new_in(&folder)?;
        next.write_all(&serde_json::to_vec(self)?)?;
        next.as_file().sync_all()?;
        next.persist(folder.join(FILE))?;
        Ok(())
    }

    pub fn forget(store: &Store) -> Result<()> {
        match fs::remove_file(folder(store).join(FILE)) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    /// It ends when it is not used for long, so it is used now and then.
    pub fn rusty(&self) -> bool {
        now().saturating_sub(self.used) > DAY.saturating_mul(7)
    }

    /// Unless the person unlinked or linked again meanwhile.
    fn change(&self, store: &Store, edit: impl FnOnce(&mut Self)) -> Result<()> {
        match Self::load(store)? {
            Some(mut kept) if kept.token == self.token => {
                edit(&mut kept);
                kept.save(store)
            }
            _ => Ok(()),
        }
    }

    pub fn used(&self, store: &Store) -> Result<()> {
        if now().saturating_sub(self.used) < DAY {
            return Ok(());
        }
        self.change(store, |link| link.used = now())
    }

    pub fn ended(&self, store: &Store) -> Result<()> {
        self.change(store, |link| link.ended = true)
    }
}

/// The T3 Code that runs on this computer.
pub struct Server {
    pub origin: Url,
    pub environment: String,
}

#[derive(Deserialize)]
struct Running {
    origin: String,
}

fn read(path: &Path) -> Result<Option<String>> {
    match File::open(path) {
        Ok(file) => {
            let mut text = String::new();
            file.take(LIMIT).read_to_string(&mut text)?;
            Ok(Some(text))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

impl Server {
    /// T3 Code writes down where it answers while it runs. None without that.
    pub fn find(home: &Path) -> Result<Option<Self>> {
        let data = home.join(".t3/userdata");
        let running = read(&data.join("server-runtime.json"))?;
        let environment = read(&data.join("environment-id"))?;
        let (Some(running), Some(environment)) = (running, environment) else {
            return Ok(None);
        };
        let running: Running =
            serde_json::from_str(&running).context("T3 Code's address cannot be read")?;
        let origin = Url::parse(&running.origin)?;
        ensure!(
            origin.scheme() == "http" && origin.path() == "/" && origin.host_str().is_some(),
            "T3 Code's address cannot be read"
        );
        Ok(Some(Self {
            origin,
            environment: environment.trim().to_owned(),
        }))
    }
}

fn value(pairs: &str, name: &str) -> Option<String> {
    let url = Url::parse(&format!("http://x/?{pairs}")).ok()?;
    let found = url.query_pairs().find(|(key, _)| key == name);
    found.map(|(_, value)| value.into_owned())
}

/// The code in what was pasted: the code alone, T3 Code's link with it, or
/// the link that opens its app.
pub fn code(typed: &str) -> Result<String> {
    let mut typed = typed.trim().to_owned();
    if let Some(inner) = Url::parse(&typed)
        .ok()
        .filter(|url| url.scheme().starts_with("t3code"))
        .and_then(|url| value(url.query()?, "pairingUrl"))
    {
        typed = inner;
    }
    let code = if typed.contains("://") {
        let url = Url::parse(&typed).ok();
        url.and_then(|url| {
            let part = |pairs: Option<&str>| value(pairs?, "token");
            part(url.fragment()).or_else(|| part(url.query()))
        })
    } else {
        Some(typed)
    };
    match code.filter(|c| (1..=128).contains(&c.len()) && !c.contains(char::is_whitespace)) {
        Some(code) => Ok(code),
        None => {
            bail!("That is no T3 Code link. Copy the link or its code there and paste it here.")
        }
    }
}
