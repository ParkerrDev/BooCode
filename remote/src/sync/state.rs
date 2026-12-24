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
    Ok(store.workspace_id()?.to_be_bytes())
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

    pub fn interface(&self) -> Result<omarchycode::interface::Interface> {
        let path = self.path.with_extension("interface");
        match File::open(path) {
            Ok(file) => {
                ensure!(
                    file.metadata()?.len() <= 1_048_576,
                    "Oversized preference checkpoint"
                );
                let value: omarchycode::interface::Interface =
                    serde_json::from_reader(file.take(1_048_576))?;
                value.validate()?;
                Ok(value)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                Ok(omarchycode::interface::Interface::default())
            }
            Err(e) => Err(e.into()),
        }
    }

    pub fn save_interface(&self, value: &omarchycode::interface::Interface) -> Result<()> {
        self.persist(&self.path.with_extension("interface"), value)
    }

    pub(super) fn stage(&self, plan: &super::receipt::Plan) -> Result<()> {
        let path = self.path.with_extension("pending");
        ensure!(!path.try_exists()?, "Recover the pending settings first");
        self.persist(&path, plan)?;
        self.sync_directory()
    }

    pub(super) fn pending(&self) -> Result<Option<super::receipt::Plan>> {
        match File::open(self.path.with_extension("pending")) {
            Ok(file) => {
                let meta = file.metadata()?;
                ensure!(
                    meta.is_file() && meta.len() <= 3_145_728,
                    "Invalid pending settings"
                );
                Ok(Some(serde_json::from_reader(file.take(3_145_728))?))
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn sync_directory(&self) -> Result<()> {
        let dir = self.path.parent().context("Missing workspace directory")?;
        File::open(dir)?.sync_all()?;
        Ok(())
    }

    pub(super) fn finish(&self) -> Result<()> {
        // Make both checkpoint renames durable before retiring the journal.
        self.sync_directory()?;
        std::fs::remove_file(self.path.with_extension("pending"))?;
        self.sync_directory()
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

impl Checkpoint {
    pub(super) fn drafts(&self, group: &str) -> Result<(i64, i64)> {
        match File::open(self.path.with_extension("drafts")) {
            Ok(file) => {
                let (saved, sent, got): (String, i64, i64) =
                    serde_json::from_reader(file.take(256))?;
                ensure!(sent >= 0 && got >= 0, "Invalid draft position");
                Ok(if saved == group { (sent, got) } else { (0, 0) })
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok((0, 0)),
            Err(e) => Err(e.into()),
        }
    }

    pub(super) fn save_drafts(&self, group: &str, sent: i64, got: i64) -> Result<()> {
        self.persist(&self.path.with_extension("drafts"), &(group, sent, got))
    }
}
