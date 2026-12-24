//! Putting a file where only root may write.
//!
//! The alternative is `sudo_run` with a here-document piped into `tee`, which
//! works and shows the user a wall of shell. This shows them a path and the
//! contents, and does what a careful person does by hand: stage the new file
//! next to the old one, check it with the tool that will read it, keep the
//! old one, and swap them in one rename so nothing ever reads half a file.
//!
//! What it refuses is decided here, on the path, before anything runs, not by
//! matching a command string, which could be spelled another way.

use crate::platform::Platform;
use crate::util::{append, shell_quote};
use std::path::{Path, PathBuf};

/// Kept small enough to read in an approval prompt.
pub const MAX_BYTES: usize = 1024 * 1024;

/// Where the previous version of every replaced file is kept.
pub const BACKUP_DIR: &str = "/var/backups/elevate";

/// Why a file will not be written, said before anything runs.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("`path` is not a usable file path")]
    Unusable,
    #[error("`path` must be absolute; {0:?} is not")]
    Relative(String),
    #[error("`path` must name a file, plainly; {0:?} does not")]
    NotPlain(String),
    #[error("`path` must not contain `.` or `..`; {0:?} does")]
    DotSegments(String),
    #[error("`path` must name a file; {0:?} does not")]
    NoFileName(String),
    #[error("{0} is not a file on disk but the kernel's own; write to it with sudo_run")]
    KernelFile(String),
    #[error(
        "{file} is an account database: change it with {instead}, which lock and \
         check it. Refused."
    )]
    AccountFile {
        file: &'static str,
        instead: &'static str,
    },
    #[error(
        "{0} is part of Omarchy itself, which the next update replaces. Put the \
         change in your own config instead (~/.config/omarchy, ~/.config/hypr) or in \
         a hook; the Omarchy skill says where each kind goes."
    )]
    OmarchyTree(String),
    #[error(
        "sudo skips files in /etc/sudoers.d whose names contain a dot or end in `~`, so \
         {0:?} would be ignored without a word. Pick a name without one."
    )]
    SudoersName(String),
    #[error(
        "`mode` may not set the setuid, setgid or sticky bits; do that on \
         purpose with sudo_run chmod"
    )]
    SpecialBits,
    #[error("`mode` must be octal like \"0644\"; {0:?} is not")]
    BadMode(String),
    #[error(
        "that is {0} bytes; root_file takes at most {MAX_BYTES}. Use sudo_run to install \
         a larger file from disk."
    )]
    TooLarge(usize),
    #[error(
        "on macOS root_file writes under /etc, /Library and /usr/local; {0} is not there. \
         The system's own folders are sealed (System Integrity Protection) and the rest \
         is not root's to keep."
    )]
    OutsideMac(String),
    #[error("{name} would not be valid JSON: {why}")]
    NotJson {
        name: String,
        why: serde_json::Error,
    },
}

/// The tool that will read the file, asked whether it can.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// `visudo -cf`: a sudoers file with a mistake in it locks sudo.
    Sudoers,
    /// `udevadm verify`.
    Udev,
    /// `findmnt --verify`: a broken fstab is a machine that does not boot.
    Fstab,
    /// `plutil -lint`: launchd skips a property list it cannot read.
    Plist,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub dest: PathBuf,
    /// `None` keeps the mode of the file being replaced (0644 for a new one).
    pub mode: Option<u32>,
    pub check: Option<Check>,
}

/// Account databases have their own tools, which lock and validate.
const ACCOUNT_FILES: &[(&str, &str)] = &[
    ("/etc/passwd", "usermod, useradd or chsh"),
    ("/etc/shadow", "passwd or chage"),
    ("/etc/group", "gpasswd, groupadd or usermod -aG"),
    ("/etc/gshadow", "gpasswd"),
];

/// Account databases on macOS, which Directory Services keeps and these
/// files only mirror.
const MAC_ACCOUNT_FILES: &[(&str, &str)] = &[
    ("/private/etc/master.passwd", "dscl or sysadminctl"),
    ("/private/etc/passwd", "dscl or sysadminctl"),
    ("/private/etc/group", "dscl or dseditgroup"),
];

/// Where `root_file` may write on macOS, by real path.
const MAC_ROOTS: [&str; 3] = ["/private/etc", "/Library", "/usr/local"];

/// Decide whether `path` may be written here, with what mode, and how it is
/// checked. `omarchy_root` is Omarchy's own tree, when there is one.
///
/// # Errors
///
/// Fails, with the reason, for a path or a mode that may not be written.
pub fn plan(path: &str, mode: Option<&str>, omarchy_root: Option<&Path>) -> Result<Plan, Error> {
    plan_on(Platform::current(), path, mode, omarchy_root)
}

/// [`plan`], for `platform`.
///
/// # Errors
///
/// Fails, with the reason, for a path or a mode that may not be written.
pub fn plan_on(
    platform: Platform,
    path: &str,
    mode: Option<&str>,
    omarchy_root: Option<&Path>,
) -> Result<Plan, Error> {
    match platform {
        Platform::Omarchy => plan_omarchy(path, mode, omarchy_root),
        Platform::Mac => plan_mac(path, mode),
    }
}

fn plan_omarchy(
    path: &str,
    mode: Option<&str>,
    omarchy_root: Option<&Path>,
) -> Result<Plan, Error> {
    let (dest, name) = named_file(path)?;
    refuse_what_is_not_a_file_to_write(path, dest, omarchy_root)?;

    let sudoers = dest == Path::new("/etc/sudoers") || dest.starts_with("/etc/sudoers.d");
    if sudoers && dest != Path::new("/etc/sudoers") && (name.contains('.') || name.ends_with('~')) {
        return Err(Error::SudoersName(name.to_string()));
    }

    let mode = if sudoers {
        // sudo refuses a sudoers file that anyone else could read into
        Some(0o440)
    } else {
        mode.map(parse_mode).transpose()?
    };

    let check = if sudoers {
        Some(Check::Sudoers)
    } else if dest == Path::new("/etc/fstab") {
        Some(Check::Fstab)
    } else if name.rsplit_once('.').is_some_and(|(_, ext)| ext == "rules")
        && (dest.starts_with("/etc/udev/rules.d") || dest.starts_with("/usr/lib/udev/rules.d"))
    {
        Some(Check::Udev)
    } else {
        None
    };

    Ok(Plan {
        dest: dest.to_path_buf(),
        mode,
        check,
    })
}

/// macOS: under /etc (by its real path, /private/etc), /Library or
/// /usr/local, never an account database, sudoers checked by visudo and
/// property lists by plutil.
fn plan_mac(path: &str, mode: Option<&str>) -> Result<Plan, Error> {
    let (given, name) = named_file(path)?;
    // /etc is a symlink to /private/etc, which root owns: the script checks
    // that nothing on the way is a symlink, so it is given the real path.
    let dest = match given.strip_prefix("/etc") {
        Ok(rest) => Path::new("/private/etc").join(rest),
        Err(_) => given.to_path_buf(),
    };
    if dest.starts_with("/dev") {
        return Err(Error::KernelFile(path.to_string()));
    }
    if !MAC_ROOTS.iter().any(|root| dest.starts_with(root)) {
        return Err(Error::OutsideMac(path.to_string()));
    }
    for &(file, instead) in MAC_ACCOUNT_FILES {
        if dest == Path::new(file) {
            return Err(Error::AccountFile { file, instead });
        }
    }

    let sudoers_file = Path::new("/private/etc/sudoers");
    let sudoers = dest == sudoers_file || dest.starts_with("/private/etc/sudoers.d");
    if sudoers && dest != sudoers_file && (name.contains('.') || name.ends_with('~')) {
        return Err(Error::SudoersName(name.to_string()));
    }
    let mode = if sudoers {
        Some(0o440)
    } else {
        mode.map(parse_mode).transpose()?
    };
    let check = if sudoers {
        Some(Check::Sudoers)
    } else if name.rsplit_once('.').is_some_and(|(_, ext)| ext == "plist") {
        Some(Check::Plist)
    } else {
        None
    };
    Ok(Plan { dest, mode, check })
}

/// `path` as a path that names one file and can mean nothing else, and that
/// file's name.
fn named_file(path: &str) -> Result<(&Path, &str), Error> {
    if path.len() > 4096 || path.chars().any(char::is_control) {
        return Err(Error::Unusable);
    }
    let dest = Path::new(path);
    if !dest.is_absolute() {
        return Err(Error::Relative(path.to_string()));
    }
    if path.ends_with('/') || path.contains("//") {
        return Err(Error::NotPlain(path.to_string()));
    }
    // On the text, not on `Path::components`, which quietly drops a `.`
    if path.split('/').any(|part| part == "." || part == "..") {
        return Err(Error::DotSegments(path.to_string()));
    }
    let Some(name) = dest.file_name().and_then(|n| n.to_str()) else {
        return Err(Error::NoFileName(path.to_string()));
    };
    Ok((dest, name))
}

/// The places this tool leaves alone: the kernel's filesystems, the account
/// databases, and Omarchy's own tree.
fn refuse_what_is_not_a_file_to_write(
    path: &str,
    dest: &Path,
    omarchy_root: Option<&Path>,
) -> Result<(), Error> {
    for prefix in ["/proc", "/sys", "/dev"] {
        if dest.starts_with(prefix) {
            return Err(Error::KernelFile(path.to_string()));
        }
    }
    for &(file, instead) in ACCOUNT_FILES {
        if dest == Path::new(file) {
            return Err(Error::AccountFile { file, instead });
        }
    }
    for tree in [Some(Path::new("/usr/share/omarchy")), omarchy_root]
        .into_iter()
        .flatten()
    {
        if dest.starts_with(tree) {
            return Err(Error::OmarchyTree(path.to_string()));
        }
    }
    Ok(())
}

/// Three or four octal digits, and none of the bits above the permissions.
fn parse_mode(text: &str) -> Result<u32, Error> {
    let ok = (3..=4).contains(&text.len()) && text.chars().all(|c| ('0'..='7').contains(&c));
    let parsed = u32::from_str_radix(text, 8).ok().filter(|_| ok);
    match parsed {
        Some(m) if m <= 0o777 => Ok(m),
        Some(_) => Err(Error::SpecialBits),
        None => Err(Error::BadMode(text.to_string())),
    }
}

/// Checks that need no privilege, on the content itself.
///
/// # Errors
///
/// Fails when the content is longer than [`MAX_BYTES`], or is for a `.json`
/// file and is not valid JSON.
pub fn check_content(plan: &Plan, content: &[u8]) -> Result<(), Error> {
    if content.len() > MAX_BYTES {
        return Err(Error::TooLarge(content.len()));
    }
    let name = plan.dest.to_string_lossy();
    if name.ends_with(".json") {
        serde_json::from_slice::<serde_json::Value>(content).map_err(|why| Error::NotJson {
            name: name.into_owned(),
            why,
        })?;
    }
    Ok(())
}

/// The name a backup of `dest` gets: its path with the slashes written as
/// `%2F` (and `%` as `%25`, so no two paths share a name), and when it was
/// replaced.
fn backup_name(dest: &Path, stamp: &str) -> String {
    let flat = dest
        .to_string_lossy()
        .trim_start_matches('/')
        .replace('%', "%25")
        .replace('/', "%2F");
    format!("{flat}.{stamp}")
}

/// The directory has to be root's alone and reached directly. Otherwise
/// whoever can write to it could swap the path between the user approving
/// it and this running, and aim the write somewhere else.
const GUARDS: &str = "\
    [ -d \"$dir\" ] || { say \"$dir does not exist; create it first (sudo_run mkdir -p)\"; exit 3; }\n\
    real=$(realpath -e -- \"$dir\")\n\
    [ \"$real\" = \"$dir\" ] || { say \"$dir is reached through a symlink; its real path is $real\"; exit 3; }\n\
    [ \"$(stat -c %u -- \"$dir\")\" = 0 ] || { say \"$dir is not owned by root, so a file there is not root's to keep\"; exit 3; }\n\
    case $(stat -c %a -- \"$dir\") in\n\
    \x20 *[2367]?|*[2367]) say \"$dir is writable by its group or by everyone\"; exit 3 ;;\n\
    esac\n\
    [ ! -L \"$dest\" ] || { say \"$dest is a symlink to $(readlink -- \"$dest\"); name the file it points to\"; exit 3; }\n\
    [ ! -e \"$dest\" ] || [ -f \"$dest\" ] || { say \"$dest exists and is not a regular file\"; exit 3; }\n";

/// The staged copy takes the owner and mode of the file it replaces, or
/// root's and 0644 where there is none.
const OWNERSHIP: &str = "\
    if [ -e \"$dest\" ]; then\n\
    \x20 chown --reference=\"$dest\" -- \"$tmp\"\n\
    \x20 chmod --reference=\"$dest\" -- \"$tmp\"\n\
    else\n\
    \x20 chown root:root -- \"$tmp\"\n\
    \x20 chmod 644 -- \"$tmp\"\n\
    fi\n";

/// The one rename that puts the file in place, and the line that says so.
const SWAP: &str = "\
    mv -Tf -- \"$tmp\" \"$dest\"\n\
    trap - EXIT\n\
    echo \"installed: $dest ($(stat -c '%U:%G mode %a, %s bytes' -- \"$dest\"))\"\n";

/// The step that asks the tool that will read the file whether it can.
fn checker_step(check: Option<Check>) -> &'static str {
    match check {
        Some(Check::Sudoers) => {
            "visudo -cf \"$tmp\" >/dev/null || { say \"visudo rejects this; nothing was changed\"; exit 5; }\n"
        }
        Some(Check::Udev) => {
            "if udevadm verify --help >/dev/null 2>&1; then\n\
             \x20 udevadm verify -- \"$tmp\" >&2 || { say \"udevadm rejects these rules; nothing was changed\"; exit 5; }\n\
             fi\n"
        }
        Some(Check::Fstab) => {
            "findmnt --verify --tab-file \"$tmp\" >&2 || { say \"findmnt rejects this fstab; nothing was changed\"; exit 5; }\n"
        }
        Some(Check::Plist) => {
            "plutil -lint -s \"$tmp\" >&2 || { say \"plutil rejects this property list; nothing was changed\"; exit 5; }\n"
        }
        None => "",
    }
}

/// The script root runs. `stage` holds the content, written by the broker to
/// a private directory; `sha256` is what it hashed to then, so a file swapped
/// in afterwards is refused rather than installed. The file being replaced is
/// copied into `backup_dir` ([`BACKUP_DIR`], outside the tests) first.
#[must_use]
pub fn script(plan: &Plan, stage: &Path, sha256: &str, stamp: &str, backup_dir: &Path) -> String {
    let at = Where {
        stage,
        sha256,
        stamp,
        backup_dir,
    };
    script_on(Platform::current(), plan, &at)
}

/// Where a script reads from and keeps its backup, and the hash and time
/// it is given.
pub struct Where<'a> {
    pub stage: &'a Path,
    pub sha256: &'a str,
    pub stamp: &'a str,
    pub backup_dir: &'a Path,
}

/// [`script`], for `platform`: GNU coreutils on Omarchy, the BSD tools that
/// ship with macOS there.
#[must_use]
pub fn script_on(platform: Platform, plan: &Plan, at: &Where) -> String {
    match platform {
        Platform::Omarchy => script_omarchy(plan, at.stage, at.sha256, at.stamp, at.backup_dir),
        Platform::Mac => script_mac(plan, at),
    }
}

/// The variables every script starts with, and the `say` it reports with.
fn preamble(plan: &Plan, at: &Where) -> String {
    let dest = plan.dest.to_string_lossy();
    let dir = plan
        .dest
        .parent()
        .map_or_else(|| "/".into(), |p| p.to_string_lossy().into_owned());
    let backup = at.backup_dir.join(backup_name(&plan.dest, at.stamp));
    let mut s = String::new();
    append(
        &mut s,
        format_args!("stage={}\n", shell_quote(&at.stage.to_string_lossy())),
    );
    append(&mut s, format_args!("dest={}\n", shell_quote(&dest)));
    append(&mut s, format_args!("dir={}\n", shell_quote(&dir)));
    append(
        &mut s,
        format_args!("backup={}\n", shell_quote(&backup.to_string_lossy())),
    );
    s.push_str("say() { echo \"root_file: $1\" >&2; }\n");
    s
}

/// The guards of [`GUARDS`], with the BSD `stat` and `realpath` of macOS.
const MAC_GUARDS: &str = "\
    [ -d \"$dir\" ] || { say \"$dir does not exist; create it first (sudo_run mkdir -p)\"; exit 3; }\n\
    real=$(realpath \"$dir\")\n\
    [ \"$real\" = \"$dir\" ] || { say \"$dir is reached through a symlink; its real path is $real\"; exit 3; }\n\
    [ \"$(stat -f %u \"$dir\")\" = 0 ] || { say \"$dir is not owned by root, so a file there is not root's to keep\"; exit 3; }\n\
    case $(stat -f %Lp \"$dir\") in\n\
    \x20 *[2367]?|*[2367]) say \"$dir is writable by its group or by everyone\"; exit 3 ;;\n\
    esac\n\
    [ ! -L \"$dest\" ] || { say \"$dest is a symlink to $(readlink \"$dest\"); name the file it points to\"; exit 3; }\n\
    [ ! -e \"$dest\" ] || [ -f \"$dest\" ] || { say \"$dest exists and is not a regular file\"; exit 3; }\n";

/// [`OWNERSHIP`] and [`SWAP`] with macOS's tools: no `--reference`, root's
/// group is wheel, and `mv` onto a file that is checked to be one.
const MAC_OWNERSHIP_AND_SWAP: (&str, &str) = (
    "\
    if [ -e \"$dest\" ]; then\n\
    \x20 chown \"$(stat -f %u:%g \"$dest\")\" \"$tmp\"\n\
    \x20 chmod \"$(stat -f %Lp \"$dest\")\" \"$tmp\"\n\
    else\n\
    \x20 chown root:wheel \"$tmp\"\n\
    \x20 chmod 644 \"$tmp\"\n\
    fi\n",
    "\
    mv -f \"$tmp\" \"$dest\"\n\
    trap - EXIT\n\
    echo \"installed: $dest ($(stat -f '%Su:%Sg mode %Lp, %z bytes' \"$dest\"))\"\n",
);

/// The macOS script: the same steps as on Omarchy, in the same order, with
/// the system's own tools found on the system's own `PATH`.
fn script_mac(plan: &Plan, at: &Where) -> String {
    let mut s =
        String::from("set -eu\numask 077\nPATH=/usr/bin:/bin:/usr/sbin:/sbin\nexport PATH\n");
    s.push_str(&preamble(plan, at));
    s.push_str(MAC_GUARDS);
    append(
        &mut s,
        format_args!(
            "echo {} | sha256sum --check --status - || {{ say \"the staged content changed before it could be installed\"; exit 4; }}\n",
            shell_quote(&format!("{}  {}", at.sha256, at.stage.to_string_lossy()))
        ),
    );
    s.push_str("tmp=$(mktemp \"$dir/.elevate.XXXXXX\")\n");
    s.push_str("trap 'rm -f -- \"$tmp\"' EXIT\ncat -- \"$stage\" >\"$tmp\"\n");
    let (ownership, swap) = MAC_OWNERSHIP_AND_SWAP;
    s.push_str(ownership);
    if let Some(mode) = plan.mode {
        append(&mut s, format_args!("chmod {mode:o} \"$tmp\"\n"));
    }
    s.push_str(checker_step(plan.check));
    s.push_str(&backup_step(at.backup_dir));
    s.push_str(swap);
    s
}

/// The step that keeps the file being replaced.
fn backup_step(backup_dir: &Path) -> String {
    format!(
        "if [ -e \"$dest\" ]; then\n\
         \x20 mkdir -p -m 700 {dir}\n\
         \x20 cp -p -- \"$dest\" \"$backup\"\n\
         \x20 echo \"previous version kept: $backup\"\n\
         fi\n",
        dir = shell_quote(&backup_dir.to_string_lossy())
    )
}

fn script_omarchy(
    plan: &Plan,
    stage: &Path,
    sha256: &str,
    stamp: &str,
    backup_dir: &Path,
) -> String {
    let dest = plan.dest.to_string_lossy();
    let dir = plan
        .dest
        .parent()
        .map_or_else(|| "/".into(), |p| p.to_string_lossy().into_owned());
    let name = plan
        .dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let backup = backup_dir.join(backup_name(&plan.dest, stamp));
    let stage = stage.to_string_lossy();

    let mut s = String::from("set -eu\numask 077\n");
    append(&mut s, format_args!("stage={}\n", shell_quote(&stage)));
    append(&mut s, format_args!("dest={}\n", shell_quote(&dest)));
    append(&mut s, format_args!("dir={}\n", shell_quote(&dir)));
    append(
        &mut s,
        format_args!("backup={}\n", shell_quote(&backup.to_string_lossy())),
    );
    s.push_str("say() { echo \"root_file: $1\" >&2; }\n");
    s.push_str(GUARDS);
    append(
        &mut s,
        format_args!(
            "echo {} | sha256sum --check --status - || {{ say \"the staged content changed before it could be installed\"; exit 4; }}\n",
            shell_quote(&format!("{sha256}  {stage}"))
        ),
    );

    // Next to the destination, so the rename at the end is atomic, and with
    // the same ending, for checkers that go by it.
    append(
        &mut s,
        format_args!(
            "tmp=$(mktemp --suffix={} -- \"$dir/.elevate.XXXXXX\")\n",
            shell_quote(&format!(".{name}"))
        ),
    );
    s.push_str("trap 'rm -f -- \"$tmp\"' EXIT\ncat -- \"$stage\" >\"$tmp\"\n");
    s.push_str(OWNERSHIP);
    if let Some(mode) = plan.mode {
        append(&mut s, format_args!("chmod {mode:o} -- \"$tmp\"\n"));
    }
    s.push_str(checker_step(plan.check));
    append(
        &mut s,
        format_args!(
            "if [ -e \"$dest\" ]; then\n\
             \x20 mkdir -p -m 700 {dir}\n\
             \x20 cp -p -- \"$dest\" \"$backup\"\n\
             \x20 echo \"previous version kept: $backup\"\n\
             fi\n",
            dir = shell_quote(&backup_dir.to_string_lossy())
        ),
    );
    s.push_str(SWAP);
    s
}

/// What usually has to happen for a file in this place to take effect. The
/// agent is told; nothing is run for it.
#[must_use]
pub fn afterwards(dest: &Path) -> Option<&'static str> {
    let under = |dir: &str| dest.starts_with(dir);
    if under("/etc/systemd/system") || under("/etc/systemd/user") {
        Some("systemd reads unit files again after `systemctl daemon-reload` (sudo_run).")
    } else if under("/etc/udev/rules.d") {
        Some("udev reads rules again after `udevadm control --reload`, and applies them to devices already there with `udevadm trigger` (sudo_run).")
    } else if under("/etc/sysctl.d") {
        Some("the kernel takes these at boot, or now with `sysctl --system` (sudo_run).")
    } else if under("/etc/modprobe.d")
        || under("/etc/mkinitcpio.conf.d")
        || dest == Path::new("/etc/mkinitcpio.conf")
    {
        Some("this reaches early boot only once the initramfs is rebuilt (on Omarchy: `omarchy_run` with the limine or mkinitcpio command it uses, or `sudo_run mkinitcpio -P`).")
    } else if under("/etc/sddm.conf.d") || dest == Path::new("/etc/sddm.conf") {
        Some("the login screen reads this the next time it starts.")
    } else if under("/Library/LaunchDaemons") {
        Some("launchd loads it at the next boot, or now with `launchctl bootstrap system <path>` (sudo_run); one already loaded needs `launchctl bootout system <path>` first.")
    } else if under("/Library/LaunchAgents") {
        Some("launchd loads it at the next login, or now with `launchctl bootstrap gui/$(id -u) <path>` as the user (plain Bash).")
    } else if dest == Path::new("/private/etc/hosts") {
        Some("macOS caches names: `dscacheutil -flushcache; killall -HUP mDNSResponder` (sudo_run) makes it take effect now.")
    } else if under("/private/etc/pf.anchors") || dest == Path::new("/private/etc/pf.conf") {
        Some("the packet filter reads this with `pfctl -f /etc/pf.conf` (sudo_run).")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(path: &str, mode: Option<&str>) -> Plan {
        plan_on(Platform::Omarchy, path, mode, None).unwrap()
    }

    fn refused(path: &str, mode: Option<&str>) -> String {
        plan_on(Platform::Omarchy, path, mode, None)
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn an_ordinary_config_file_goes_through_as_it_is() {
        let p = ok("/etc/sysctl.d/90-swappiness.conf", None);
        assert_eq!(p.mode, None);
        assert_eq!(p.check, None);
        assert_eq!(ok("/etc/foo.conf", Some("0600")).mode, Some(0o600));
        assert_eq!(ok("/etc/foo.conf", Some("640")).mode, Some(0o640));
    }

    #[test]
    fn paths_that_could_mean_something_else_are_refused() {
        for path in [
            "etc/foo",
            "/etc/../etc/shadow",
            "/etc/./foo",
            "/etc//foo",
            "/etc/foo/",
            "/",
            "/etc/fo\no",
        ] {
            assert!(
                plan_on(Platform::Omarchy, path, None, None).is_err(),
                "{path:?} was accepted"
            );
        }
    }

    #[test]
    fn account_databases_are_left_to_their_own_tools() {
        assert!(refused("/etc/shadow", None).contains("passwd or chage"));
        assert!(refused("/etc/passwd", None).contains("usermod"));
        assert!(refused("/etc/group", None).contains("gpasswd"));
        // but a file that merely starts the same way is nobody's database
        assert!(plan_on(Platform::Omarchy, "/etc/group.d/extra", None, None).is_ok());
    }

    #[test]
    fn omarchys_own_tree_is_not_ours_to_edit() {
        assert!(
            refused("/usr/share/omarchy/default/hypr/bindings.lua", None).contains("next update")
        );
        let dev = Path::new("/home/me/omarchy");
        assert!(plan_on(
            Platform::Omarchy,
            "/home/me/omarchy/bin/omarchy-update",
            None,
            Some(dev)
        )
        .is_err());
        assert!(plan_on(
            Platform::Omarchy,
            "/home/me/omarchy-notes.txt",
            None,
            Some(dev)
        )
        .is_ok());
    }

    #[test]
    fn kernel_filesystems_are_not_files() {
        for path in [
            "/proc/sys/vm/swappiness",
            "/sys/class/backlight/x/brightness",
            "/dev/null",
        ] {
            assert!(refused(path, None).contains("sudo_run"), "{path}");
        }
    }

    #[test]
    fn sudoers_files_are_checked_and_locked_down_whatever_was_asked() {
        let p = ok("/etc/sudoers.d/liftoff-windows", Some("0644"));
        assert_eq!(p.mode, Some(0o440));
        assert_eq!(p.check, Some(Check::Sudoers));
        assert_eq!(ok("/etc/sudoers", None).check, Some(Check::Sudoers));
    }

    #[test]
    fn a_sudoers_name_sudo_would_skip_is_refused() {
        assert!(refused("/etc/sudoers.d/10-wheel.conf", None).contains("dot"));
        assert!(refused("/etc/sudoers.d/wheel~", None).contains("dot"));
    }

    #[test]
    fn the_right_checker_is_chosen_by_where_the_file_goes() {
        assert_eq!(ok("/etc/fstab", None).check, Some(Check::Fstab));
        assert_eq!(
            ok("/etc/udev/rules.d/72-x.rules", None).check,
            Some(Check::Udev)
        );
        assert_eq!(ok("/etc/udev/rules.d/README", None).check, None);
        assert_eq!(ok("/etc/fstab.d/x", None).check, None);
    }

    #[test]
    fn special_permission_bits_are_not_set_in_passing() {
        assert!(refused("/usr/local/bin/x", Some("4755")).contains("setuid"));
        assert!(refused("/etc/x", Some("rw-r--r--")).contains("octal"));
        assert!(refused("/etc/x", Some("99")).contains("octal"));
        assert!(refused("/etc/x", Some("0o644")).contains("octal"));
    }

    #[test]
    fn json_is_parsed_before_anything_is_touched() {
        let p = ok("/etc/docker/daemon.json", None);
        assert!(check_content(&p, br#"{"dns":["1.1.1.1"]}"#).is_ok());
        assert!(check_content(&p, b"{ dns: }")
            .unwrap_err()
            .to_string()
            .contains("valid JSON"));
        // not JSON by name, so not our business
        assert!(check_content(&ok("/etc/x.conf", None), b"{ dns: }").is_ok());
    }

    #[test]
    fn oversized_content_is_turned_away() {
        let p = ok("/etc/x.conf", None);
        assert!(check_content(&p, &vec![b'a'; MAX_BYTES + 1]).is_err());
        assert!(check_content(&p, &vec![b'a'; MAX_BYTES]).is_ok());
    }

    /// The Omarchy script, whichever system the tests run on.
    fn omarchy_script(
        plan: &Plan,
        stage: &Path,
        sha256: &str,
        stamp: &str,
        backup_dir: &Path,
    ) -> String {
        let at = Where {
            stage,
            sha256,
            stamp,
            backup_dir,
        };
        script_on(Platform::Omarchy, plan, &at)
    }

    fn mac(path: &str, mode: Option<&str>) -> Result<Plan, Error> {
        plan_on(Platform::Mac, path, mode, None)
    }

    #[test]
    fn on_macos_etc_is_written_by_its_real_path() {
        let p = mac("/etc/sudoers.d/liftoff", None).unwrap();
        assert_eq!(p.dest, Path::new("/private/etc/sudoers.d/liftoff"));
        assert_eq!(p.mode, Some(0o440));
        assert_eq!(p.check, Some(Check::Sudoers));
        let p = mac("/Library/LaunchDaemons/dev.example.thing.plist", None).unwrap();
        assert_eq!(
            p.dest,
            Path::new("/Library/LaunchDaemons/dev.example.thing.plist")
        );
        assert_eq!(p.check, Some(Check::Plist));
        assert_eq!(
            mac("/private/etc/hosts", Some("0644")).unwrap().mode,
            Some(0o644)
        );
        assert!(mac("/usr/local/etc/thing.conf", None).is_ok());
    }

    #[test]
    fn on_macos_the_sealed_system_and_the_account_files_are_refused() {
        for path in [
            "/System/Library/x",
            "/usr/bin/x",
            "/bin/x",
            "/Users/me/x",
            "/opt/x",
        ] {
            let why = mac(path, None).unwrap_err().to_string();
            assert!(
                why.contains("/etc, /Library and /usr/local"),
                "{path}: {why}"
            );
        }
        assert!(mac("/etc/master.passwd", None)
            .unwrap_err()
            .to_string()
            .contains("dscl"));
        assert!(mac("/dev/disk0", None).is_err());
        assert!(mac("/etc/sudoers.d/a.b", None).is_err());
        assert!(mac("/etc/../etc/hosts", None).is_err());
        assert!(mac("/etc/x", Some("4755")).is_err());
    }

    #[test]
    fn the_macos_script_uses_the_tools_macos_has() {
        let p = mac("/etc/sudoers.d/liftoff", None).unwrap();
        let at = Where {
            stage: Path::new("/Users/me/Library/Application Support/elevate/stage/stage.1"),
            sha256: "abc",
            stamp: "t",
            backup_dir: Path::new(BACKUP_DIR),
        };
        let text = script_on(Platform::Mac, &p, &at);
        assert!(text.contains("PATH=/usr/bin:/bin:/usr/sbin:/sbin\n"));
        assert!(
            text.contains("dest=/private/etc/sudoers.d/liftoff\n"),
            "{text}"
        );
        assert!(text.contains("stage='/Users/me/Library/Application Support/"));
        assert!(text.contains("stat -f %u"));
        assert!(text.contains("chown root:wheel"));
        for gnu in [
            "--reference",
            "--suffix",
            "mv -Tf",
            "realpath -e",
            "stat -c",
        ] {
            assert!(!text.contains(gnu), "{gnu} in {text}");
        }
        let check = text.find("visudo -cf").expect("no visudo");
        let swap = text.find("mv -f").expect("no rename");
        assert!(check < swap);
        assert!(text.contains("chmod 440"));
        let plist = mac("/Library/LaunchDaemons/x.plist", None).unwrap();
        assert!(script_on(Platform::Mac, &plist, &at).contains("plutil -lint -s"));
    }

    #[test]
    fn backups_are_named_after_the_file_and_the_moment() {
        assert_eq!(
            backup_name(Path::new("/etc/sudoers.d/liftoff"), "20261010T120000Z"),
            "etc%2Fsudoers.d%2Fliftoff.20261010T120000Z"
        );
        // two different paths never flatten to the same name
        assert_ne!(
            backup_name(Path::new("/etc/a%2Fb"), "t"),
            backup_name(Path::new("/etc/a/b"), "t")
        );
    }

    #[test]
    fn the_script_quotes_everything_it_was_handed() {
        let p = ok("/etc/it's here/odd name.conf", Some("0600"));
        let text = omarchy_script(
            &p,
            Path::new("/run/user/1000/elevate/stage.1"),
            "abc123",
            "20261010T120000Z",
            Path::new(BACKUP_DIR),
        );
        assert!(
            text.contains(r"dest='/etc/it'\''s here/odd name.conf'"),
            "{text}"
        );
        assert!(text.contains(r"dir='/etc/it'\''s here'"), "{text}");
        assert!(text.contains("chmod 600 -- \"$tmp\""));
        assert!(text.contains("sha256sum --check --status"));
        assert!(text.contains("mv -Tf -- \"$tmp\" \"$dest\""));
    }

    #[test]
    fn the_script_runs_the_checker_before_the_swap() {
        let p = ok("/etc/sudoers.d/liftoff", None);
        let text = omarchy_script(
            &p,
            Path::new("/run/user/1000/elevate/stage.1"),
            "abc",
            "t",
            Path::new(BACKUP_DIR),
        );
        let check = text.find("visudo -cf").expect("no visudo");
        let swap = text.find("mv -Tf").expect("no rename");
        assert!(check < swap);
        assert!(text.contains("chmod 440"));
    }

    /// The whole script, for real, against a directory tree we own. It cannot
    /// pass the "owned by root" test without being root, so this checks the
    /// refusal is the one we expect and that nothing was written.
    #[test]
    fn an_unprivileged_run_stops_at_the_ownership_check_and_writes_nothing() {
        let base = std::env::temp_dir().join(format!("elevate-rootfile-{}", std::process::id()));
        let dir = base.join("etc");
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let stage = base.join("stage");
        std::fs::write(&stage, b"hello\n").unwrap();
        let dest = dir.join("x.conf");

        let p = Plan {
            dest: dest.clone(),
            mode: None,
            check: None,
        };
        let text = script(
            &p,
            &stage,
            "5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03",
            "t",
            &base.join("backups"),
        );
        let out = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(&text)
            .output()
            .unwrap();

        let stderr = String::from_utf8_lossy(&out.stderr);
        if nix::unistd::getuid().is_root() {
            assert!(out.status.success(), "{stderr}");
            assert_eq!(std::fs::read(&dest).unwrap(), b"hello\n");
        } else {
            assert_eq!(out.status.code(), Some(3), "{stderr}");
            assert!(stderr.contains("not owned by root"), "{stderr}");
            assert!(!dest.exists());
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Everything a real run needs, in a scratch tree: a directory to write
    /// into, one for backups, and a staged file with its hash.
    struct Scratch {
        base: PathBuf,
        etc: PathBuf,
        backups: PathBuf,
    }

    impl Scratch {
        fn new(tag: &str) -> Self {
            let base =
                std::env::temp_dir().join(format!("elevate-rootfile-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&base);
            std::fs::create_dir_all(base.join("etc")).unwrap();
            let base = base.canonicalize().unwrap();
            Self {
                etc: base.join("etc"),
                backups: base.join("backups"),
                base,
            }
        }

        /// Install `content` at `plan.dest` the way root would, with this
        /// user standing in for root inside a user namespace. `None` where
        /// the kernel does not allow those.
        fn install(&self, plan: &Plan, content: &[u8]) -> Option<std::process::Output> {
            use sha2::Digest as _;
            let probe = std::process::Command::new("unshare")
                .args(["-r", "true"])
                .output();
            if !probe.is_ok_and(|out| out.status.success()) {
                eprintln!("skipping: no unprivileged user namespaces here");
                return None;
            }
            let stage = self.base.join("stage");
            std::fs::write(&stage, content).unwrap();
            let sha256 = hex::encode(sha2::Sha256::digest(content));
            let text = script(plan, &stage, &sha256, "20261010T120000Z", &self.backups);
            Some(
                std::process::Command::new("unshare")
                    .args(["-r", "/bin/sh", "-c", &text])
                    .output()
                    .unwrap(),
            )
        }

        fn leftovers(&self) -> Vec<String> {
            std::fs::read_dir(&self.etc)
                .unwrap()
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with(".elevate."))
                .collect()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    fn mode_of(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
    }

    #[test]
    fn a_new_file_is_installed_whole_with_the_mode_asked_for() {
        let scratch = Scratch::new("new");
        let dest = scratch.etc.join("90-test.conf");
        let plan = Plan {
            dest: dest.clone(),
            mode: Some(0o600),
            check: None,
        };
        let Some(out) = scratch.install(&plan, b"vm.swappiness = 10\n") else {
            return;
        };
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(std::fs::read(&dest).unwrap(), b"vm.swappiness = 10\n");
        assert_eq!(mode_of(&dest), 0o600);
        assert!(String::from_utf8_lossy(&out.stdout).contains("installed:"));
        assert!(scratch.leftovers().is_empty(), "{:?}", scratch.leftovers());
        // nothing was replaced, so nothing was backed up
        assert!(!scratch.backups.exists());
    }

    #[test]
    fn replacing_a_file_keeps_its_mode_and_the_version_it_had() {
        use std::os::unix::fs::PermissionsExt as _;
        let scratch = Scratch::new("replace");
        let dest = scratch.etc.join("daemon.conf");
        std::fs::write(&dest, b"old\n").unwrap();
        std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o640)).unwrap();

        let plan = Plan {
            dest: dest.clone(),
            mode: None,
            check: None,
        };
        let Some(out) = scratch.install(&plan, b"new\n") else {
            return;
        };
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(std::fs::read(&dest).unwrap(), b"new\n");
        assert_eq!(mode_of(&dest), 0o640, "the old file's mode was not kept");

        let kept: Vec<_> = std::fs::read_dir(&scratch.backups)
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read(kept[0].path()).unwrap(), b"old\n");
        assert!(kept[0]
            .file_name()
            .to_string_lossy()
            .ends_with("daemon.conf.20261010T120000Z"));
        assert_eq!(scratch.leftovers(), Vec::<String>::new());
    }

    #[test]
    fn a_sudoers_file_visudo_rejects_changes_nothing() {
        if crate::util::which("visudo").is_none() {
            return;
        }
        let scratch = Scratch::new("sudoers");
        let dest = scratch.etc.join("liftoff");
        std::fs::write(&dest, b"# was fine\n").unwrap();
        let plan = Plan {
            dest: dest.clone(),
            mode: Some(0o440),
            check: Some(Check::Sudoers),
        };

        let Some(out) = scratch.install(&plan, b"this is not sudoers syntax (\n") else {
            return;
        };
        assert_eq!(
            out.status.code(),
            Some(5),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stderr).contains("visudo rejects this"));
        assert_eq!(std::fs::read(&dest).unwrap(), b"# was fine\n");
        assert!(
            scratch.leftovers().is_empty(),
            "the staged copy was left behind"
        );

        // and one it accepts goes in, locked down
        let out = scratch
            .install(&plan, b"me ALL=(root) NOPASSWD: /usr/bin/true\n")
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(mode_of(&dest), 0o440);
        assert!(std::fs::read_to_string(&dest).unwrap().contains("NOPASSWD"));
    }

    #[test]
    fn content_swapped_after_it_was_hashed_is_not_installed() {
        let scratch = Scratch::new("swap");
        let dest = scratch.etc.join("x.conf");
        let plan = Plan {
            dest: dest.clone(),
            mode: None,
            check: None,
        };
        let stage = scratch.base.join("stage");
        std::fs::write(&stage, b"something else entirely\n").unwrap();
        // the hash of what the user approved, which is not what is staged now
        let text = script(
            &plan,
            &stage,
            "5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03",
            "t",
            &scratch.backups,
        );
        let namespaces = std::process::Command::new("unshare")
            .args(["-r", "true"])
            .output()
            .is_ok_and(|out| out.status.success());
        if !namespaces {
            eprintln!("skipping: no unprivileged user namespaces here");
            return;
        }
        let out = std::process::Command::new("unshare")
            .args(["-r", "/bin/sh", "-c", &text])
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(4),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!dest.exists());
    }

    #[test]
    fn a_symlink_where_the_file_should_be_is_not_followed() {
        let scratch = Scratch::new("symlink");
        let elsewhere = scratch.base.join("elsewhere");
        std::fs::write(&elsewhere, b"untouched\n").unwrap();
        let dest = scratch.etc.join("link.conf");
        std::os::unix::fs::symlink(&elsewhere, &dest).unwrap();
        let plan = Plan {
            dest,
            mode: None,
            check: None,
        };
        let Some(out) = scratch.install(&plan, b"aimed somewhere else\n") else {
            return;
        };
        assert_eq!(
            out.status.code(),
            Some(3),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stderr).contains("is a symlink"));
        assert_eq!(std::fs::read(&elsewhere).unwrap(), b"untouched\n");
    }

    #[test]
    fn a_directory_others_can_write_to_is_refused() {
        use std::os::unix::fs::PermissionsExt as _;
        let scratch = Scratch::new("shared");
        std::fs::set_permissions(&scratch.etc, std::fs::Permissions::from_mode(0o777)).unwrap();
        let dest = scratch.etc.join("x.conf");
        let plan = Plan {
            dest: dest.clone(),
            mode: None,
            check: None,
        };
        let Some(out) = scratch.install(&plan, b"x\n") else {
            return;
        };
        assert_eq!(
            out.status.code(),
            Some(3),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("writable by its group or by everyone")
        );
        assert!(!dest.exists());
    }
}
