use super::{Image, MAX_FILE};
use crate::{Error, Result, check};
use rustix::fs::{self, AtFlags, Mode, OFlags, RenameFlags};
use std::{
    fs::File,
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Component, Path},
};

const DIRECTORY: OFlags = OFlags::RDONLY
    .union(OFlags::CLOEXEC)
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW);
const READ: OFlags = OFlags::RDONLY
    .union(OFlags::CLOEXEC)
    .union(OFlags::NONBLOCK)
    .union(OFlags::NOFOLLOW);

pub(super) fn identity(dir: &File) -> Result<String> {
    let meta = dir.metadata()?;
    Ok(format!("{}:{}", meta.dev(), meta.ino()))
}

pub(super) fn root(path: &str) -> Result<File> {
    crate::folder::verify(path)?;
    Ok(File::from(
        fs::open(path, DIRECTORY, Mode::empty()).map_err(io::Error::from)?,
    ))
}

pub(super) fn parent(dir: &File, path: &str) -> Result<(File, String)> {
    let mut folder = dir.try_clone()?;
    let mut parts = Path::new(path).components();
    let Some(Component::Normal(name)) = parts.next_back() else {
        return Err(Error::Invalid("Invalid recovery filename".into()));
    };
    for (i, part) in parts.take(33).enumerate() {
        let Component::Normal(folder_name) = part else {
            return Err(Error::Invalid("Invalid recovery folder".into()));
        };
        check(i < 32, "Too many folders in path")?;
        folder = File::from(
            fs::openat(&folder, folder_name, DIRECTORY, Mode::empty()).map_err(io::Error::from)?,
        );
    }
    Ok((folder, name.to_string_lossy().into_owned()))
}

pub(super) fn read(dir: &File, name: &str) -> Result<Option<Image>> {
    let file = match fs::openat(dir, name, READ, Mode::empty()) {
        Ok(fd) => File::from(fd),
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(e) => return Err(io::Error::from(e).into()),
    };
    let meta = file.metadata()?;
    check(
        meta.is_file() && meta.nlink() == 1 && meta.mode() & 0o7000 == 0,
        "Expected an ordinary file without other links",
    )?;
    check(
        meta.len() <= u64::from(MAX_FILE),
        "File exceeds recovery size limit",
    )?;
    let mut body = Vec::new();
    body.try_reserve(usize::try_from(meta.len()).unwrap_or_default())
        .map_err(|_| Error::Invalid("Insufficient memory for file contents".into()))?;
    (&file)
        .take(u64::from(MAX_FILE).saturating_add(1))
        .read_to_end(&mut body)?;
    let after = file.metadata()?;
    check(
        after.len() == meta.len()
            && meta.modified()? == after.modified()?
            && meta.mode() == after.mode()
            && u64::try_from(body.len()).ok() == Some(meta.len()),
        "File changed while reading",
    )?;
    Ok(Some(Image {
        mode: meta.mode() & 0o777,
        body,
    }))
}

fn move_file(dir: &File, from: &str, to: &str, flags: RenameFlags) -> Result<()> {
    fs::renameat_with(dir, from, dir, to, flags).map_err(io::Error::from)?;
    Ok(())
}

fn stage(dir: &File, name: &str, image: &Image) -> Result<()> {
    check(
        image.mode <= 0o777 && super::fits(image.body.len()),
        "Invalid saved version",
    )?;
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut file =
        File::from(fs::openat(dir, name, flags, Mode::RUSR | Mode::WUSR).map_err(io::Error::from)?);
    let result = file
        .write_all(&image.body)
        .and_then(|()| file.set_permissions(std::fs::Permissions::from_mode(image.mode)))
        .and_then(|()| file.sync_all());
    if result.is_err() {
        let _removed = fs::unlinkat(dir, name, AtFlags::empty());
    }
    Ok(result?)
}

fn temporary_name() -> Result<String> {
    let mut random = [0u8; 32];
    File::open("/dev/urandom")?.read_exact(&mut random)?;
    Ok(format!(
        ".tasto-recovery-{}",
        blake3::Hash::from_bytes(random).to_hex()
    ))
}

pub(super) fn restore(
    dir: &File,
    name: &str,
    expected: Option<&Image>,
    desired: Option<&Image>,
) -> Result<()> {
    check(
        read(dir, name)?.as_ref() == expected,
        "File has changed. Review it before restoring.",
    )?;
    let temp = temporary_name()?;
    if let Some(image) = desired {
        stage(dir, &temp, image)?;
        let flags = if expected.is_some() {
            RenameFlags::EXCHANGE
        } else {
            RenameFlags::NOREPLACE
        };
        if let Err(error) = move_file(dir, &temp, name, flags) {
            let _removed = fs::unlinkat(dir, &temp, AtFlags::empty());
            return Err(error);
        }
        if expected.is_none() {
            return Ok(());
        }
    } else {
        move_file(dir, name, &temp, RenameFlags::NOREPLACE)?;
    }
    // Inspect the file actually displaced by the atomic operation, even after the earlier check.
    if !read(dir, &temp).is_ok_and(|value| value.as_ref() == expected) {
        let flags = if desired.is_some() {
            RenameFlags::EXCHANGE
        } else {
            RenameFlags::NOREPLACE
        };
        if !read(dir, name).is_ok_and(|value| value.as_ref() == desired)
            || move_file(dir, &temp, name, flags).is_err()
        {
            return Err(Error::Invalid(format!(
                "Concurrent write. Review {temp} beside the file."
            )));
        }
        if desired.is_some() && read(dir, &temp).is_ok_and(|value| value.as_ref() == desired) {
            fs::unlinkat(dir, &temp, AtFlags::empty()).map_err(io::Error::from)?;
        }
        return Err(Error::Invalid(
            "File changed during restore. Kept the other edit.".into(),
        ));
    }
    fs::unlinkat(dir, &temp, AtFlags::empty()).map_err(io::Error::from)?;
    Ok(())
}
