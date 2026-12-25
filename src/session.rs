pub mod drafts;
use crate::lock::Lock;
use crate::{Error, Result, Store, check};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::{File, TryLockError},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
};

const LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Clone, Copy)]
pub enum Client {
    Terminal,
    Desktop,
}

pub struct Session {
    file: PathBuf,
    _guard: Lock,
    pub primary: bool,
}

impl Session {
    /// Reserve a private session slot until the client drops the handle.
    /// # Errors
    /// Fails if all slots are occupied or storage is unavailable.
    pub fn reserve(store: &Store, client: Client) -> Result<Self> {
        let prefix = match client {
            Client::Desktop => "desktop",
            Client::Terminal => "terminal",
        };
        for slot in 1..=16 {
            let file = store.directory().join(format!("{prefix}-{slot}.json"));
            let guard = File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .mode(0o600)
                .open(file.with_extension("lock"))?;
            match Lock::acquire(guard) {
                Ok(guard) => {
                    return Ok(Self {
                        file,
                        _guard: guard,
                        primary: slot == 1,
                    });
                }
                Err(TryLockError::WouldBlock) => (),
                Err(TryLockError::Error(error)) => return Err(error.into()),
            }
        }
        Err(Error::Invalid(format!("All {prefix} sessions are in use")))
    }

    /// Load this window's state if it has been saved.
    /// # Errors
    /// Rejects corrupt and oversized session data.
    pub fn load<T: DeserializeOwned>(&self) -> Result<Option<T>> {
        read(&self.file)
    }

    /// Commit a full window snapshot to an owner-only file.
    /// # Errors
    /// Leaves the prior snapshot intact on size, serialization or write failure.
    pub fn save<T: Serialize>(&self, data: &T) -> Result<()> {
        write(&self.file, &serde_json::to_vec(data)?)
    }
}

/// Puts a file in place whole and on disk, or leaves the one before it.
pub(crate) fn write(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    check(bytes.len() <= 16 * 1024 * 1024, "Session exceeds 16 MiB")?;
    let dir = path
        .parent()
        .ok_or_else(|| Error::Invalid("Missing session directory".into()))?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub(crate) fn read<T: DeserializeOwned>(path: &std::path::Path) -> Result<Option<T>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    check(
        path.symlink_metadata()?.is_file(),
        "Use a regular session file",
    )?;
    let file = File::open(path)?;
    check(file.metadata()?.len() <= LIMIT, "Session exceeds 16 MiB")?;
    Ok(Some(serde_json::from_reader(file.take(LIMIT))?))
}
