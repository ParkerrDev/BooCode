use anyhow::{Context, Result, ensure};
use omarchycode::{Settings, Store};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{ErrorKind, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
};
use tempfile::NamedTempFile;

pub type Identity = [u8; 16];

pub fn identity(store: &Store) -> Result<Identity> {
    let path = store.directory().join("sync-id");
    if !path.try_exists()? {
        let mut bytes = [0; 16];
        File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        let mut temp = NamedTempFile::new_in(store.directory())?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        if let Err(err) = temp.persist_noclobber(&path)
            && err.error.kind() != ErrorKind::AlreadyExists
        {
            return Err(err.error.into());
        }
    }
    let mut bytes = [0; 16];
    let mut file = File::open(path)?;
    ensure!(file.metadata()?.len() == 16, "Invalid store identifier");
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Progress {
    pub agreed: Settings,
    pub sent: i64,
    pub received: i64,
}

pub struct Checkpoint {
    pub position: Progress,
    path: PathBuf,
    _lock: File,
}

impl Checkpoint {
    pub fn open(store: &Store, peer: Identity) -> Result<Self> {
        ensure!(identity(store)? != peer, "Choose another workspace");
        let dir = store.directory();
        let lock = File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .mode(0o600)
            .open(dir.join("sync.lock"))?;
        lock.try_lock().context("A sync is already in progress")?;
        let path = dir.join(format!("sync-{:032x}.json", u128::from_be_bytes(peer)));
        let position: Progress = match File::open(&path) {
            Ok(file) => serde_json::from_reader(file.take(4096))?,
            Err(e) if e.kind() == ErrorKind::NotFound => Progress::default(),
            Err(e) => return Err(e.into()),
        };
        ensure!(
            position.sent >= 0 && position.received >= 0,
            "Invalid sync position"
        );
        Ok(Self {
            position,
            path,
            _lock: lock,
        })
    }

    pub fn save(&self) -> Result<()> {
        self.persist(&self.path, &self.position)
    }

    // Keep the original strict checkpoint readable by clients predating alerts.
    pub fn alerts(&self) -> Result<(i64, i64)> {
        match File::open(self.path.with_extension("alerts")) {
            Ok(file) => {
                let pair: (i64, i64) = serde_json::from_reader(file.take(256))?;
                ensure!(pair.0 >= 0 && pair.1 >= 0, "Invalid alert position");
                Ok(pair)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok((0, 0)),
            Err(e) => Err(e.into()),
        }
    }

    pub fn save_alerts(&self, position: (i64, i64)) -> Result<()> {
        self.persist(&self.path.with_extension("alerts"), &position)
    }

    fn persist(&self, path: &std::path::Path, data: &impl Serialize) -> Result<()> {
        let dir = self.path.parent().context("Missing workspace directory")?;
        let mut temp = NamedTempFile::new_in(dir)?;
        serde_json::to_writer(temp.as_file(), data)?;
        temp.flush()?;
        temp.as_file().sync_all()?;
        temp.persist(path)?;
        Ok(())
    }
}
