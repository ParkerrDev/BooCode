use std::fs::{File, TryLockError};

pub(crate) struct Lock(File);

impl Lock {
    pub(crate) fn acquire(file: File) -> Result<Self, TryLockError> {
        file.try_lock()?;
        Ok(Self(file))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // A concurrent fork can retain a duplicate file description until exec.
        let _released = self.0.unlock();
    }
}

#[cfg(test)]
mod tests {
    use super::Lock;

    #[test]
    fn a_duplicate_descriptor_cannot_extend_a_completed_turn() -> anyhow::Result<()> {
        let path = tempfile::NamedTempFile::new()?;
        let first = Lock::acquire(path.reopen()?)?;
        let inherited = first.0.try_clone()?;
        assert!(matches!(
            Lock::acquire(path.reopen()?),
            Err(std::fs::TryLockError::WouldBlock)
        ));
        drop(first);
        let second = Lock::acquire(path.reopen()?)?;
        drop(inherited);
        assert!(matches!(
            Lock::acquire(path.reopen()?),
            Err(std::fs::TryLockError::WouldBlock)
        ));
        drop(second);
        Ok(())
    }
}
