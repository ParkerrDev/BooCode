//! The launcher icon follows the Omarchy accent. Omarchy's theme hook runs
//! `tasto icon install` after every theme change.

use crate::{Error, Result};
use std::{
    fs,
    io::{ErrorKind, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

const SYMBOLIC: &str = include_str!("../assets/icon-symbolic.svg");

/// The symbolic mark filled with the current system accent.
#[must_use]
pub fn themed_icon() -> String {
    let accent = format!("#{:06x}", crate::palette("system").accent);
    SYMBOLIC.replace("currentColor", &accent)
}

/// Replace the user's scalable launcher icon in one step, then refresh the
/// icon cache when GTK's tool is installed.
/// # Errors
/// Returns filesystem errors, or a failed cache refresh.
pub fn install_icon(home: &Path) -> Result<PathBuf> {
    let theme = home.join(".local/share/icons/hicolor");
    let folder = theme.join("scalable/apps");
    fs::create_dir_all(&folder)?;
    let icon = folder.join("omarchycode.svg");
    let mut staged = tempfile::Builder::new()
        .prefix(".omarchycode.svg.")
        .tempfile_in(&folder)?;
    staged.write_all(themed_icon().as_bytes())?;
    staged
        .as_file()
        .set_permissions(fs::Permissions::from_mode(0o644))?;
    staged
        .persist(&icon)
        .map_err(|error| Error::Io(error.error))?;
    refresh_cache(&theme)?;
    Ok(icon)
}

fn refresh_cache(theme: &Path) -> Result<()> {
    match Command::new("gtk-update-icon-cache")
        .arg("-qtf")
        .arg(theme)
        .status()
    {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err(Error::Invalid("The icon cache was not refreshed".into())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::{install_icon, themed_icon};
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn the_icon_is_replaced_whole_and_readable() -> anyhow::Result<()> {
        let home = tempfile::tempdir()?;
        let icon = install_icon(home.path())?;
        assert_eq!(fs::read_to_string(&icon)?, themed_icon());
        assert_eq!(fs::metadata(&icon)?.permissions().mode() & 0o777, 0o644);
        install_icon(home.path())?;
        let folder = icon
            .parent()
            .ok_or_else(|| anyhow::anyhow!("icon folder"))?;
        let names = fs::read_dir(folder)?.count();
        assert_eq!(names, 1, "no staged copy is left behind");
        assert!(!themed_icon().contains("currentColor"));
        Ok(())
    }
}
