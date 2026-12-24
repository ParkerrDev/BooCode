//! A name for a directory that stays the same after a restart.
//!
//! A device number cannot do this: btrfs, network and removable drives receive
//! a new one on every mount. The inode and the time it was created do not move.
use std::{fs::Metadata, os::unix::fs::MetadataExt, time::UNIX_EPOCH};

pub(crate) fn of(meta: &Metadata) -> String {
    let inode = meta.ino();
    let born = meta
        .created()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    born.map_or_else(
        || format!("inode {inode}"),
        |t| format!("inode {inode} born {}.{:09}", t.as_secs(), t.subsec_nanos()),
    )
}

/// Read a mark, or the `device:inode` pair that earlier versions saved.
fn parts(mark: &str) -> Option<(u64, Option<&str>)> {
    if let Some(rest) = mark.strip_prefix("inode ") {
        return match rest.split_once(" born ") {
            Some((inode, born)) => Some((inode.parse().ok()?, Some(born))),
            None => Some((rest.parse().ok()?, None)),
        };
    }
    let (device, inode) = mark.split_once(':')?;
    let _: u64 = device.parse().ok()?;
    Some((inode.parse().ok()?, None))
}

/// Whether two marks describe one directory. A missing creation time is not a difference.
pub(crate) fn same(a: &str, b: &str) -> bool {
    let (Some((a, born)), Some((b, other))) = (parts(a), parts(b)) else {
        return false;
    };
    a == b && born.zip(other).is_none_or(|(x, y)| x == y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_device_number_is_the_same_folder_and_a_new_directory_is_not() -> crate::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("project");
        std::fs::create_dir(&path)?;
        let meta = std::fs::metadata(&path)?;
        let mark = of(&meta);
        assert_eq!(mark, of(&std::fs::metadata(&path)?));
        assert!(same(&format!("55:{}", meta.ino()), &mark));
        std::fs::rename(&path, dir.path().join("kept"))?;
        std::fs::create_dir(&path)?;
        assert!(!same(&mark, &of(&std::fs::metadata(&path)?)));
        Ok(())
    }

    #[test]
    fn a_reused_inode_with_another_creation_time_is_a_different_folder() {
        assert!(!same(
            "inode 7 born 1.000000000",
            "inode 7 born 2.000000000"
        ));
        assert!(same("inode 7", "inode 7 born 2.000000000"));
        assert!(!same("55:8", "inode 7 born 2.000000000"));
        for bad in ["", "7", "x:7", "inode", "inode x", "55:7:9"] {
            assert!(!same(bad, "inode 7"), "{bad}");
        }
    }
}
