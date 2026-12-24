//! Installing into the user's browsers: the extension's files, the native
//! messaging host manifest, and the extension's folder on the
//! `--load-extension=` line of `~/.config/brave-flags.conf`. Running it again
//! changes nothing; `uninstall` takes back exactly what it added.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::paths::{EXTENSION_ID, HOST_NAME};

const FLAG: &str = "--load-extension=";
const MAX_FILES: usize = 500;

#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("{0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("{0} has no manifest.json: build the extension first (npm run build in extension/)")]
    NoExtension(PathBuf),
    #[error("{0} holds a folder; the extension is flat")]
    Nested(PathBuf),
}

fn io(p: &Path) -> impl FnOnce(std::io::Error) -> InstallError + '_ {
    move |e| InstallError::Io(p.to_path_buf(), e)
}

/// Where everything goes, below a home folder.
pub struct Layout {
    pub home: PathBuf,
}

impl Layout {
    #[must_use]
    pub fn extension_dir(&self) -> PathBuf {
        self.home.join(".local/share/agent-browser/extension")
    }

    #[must_use]
    pub fn flags_file(&self) -> PathBuf {
        self.home.join(".config/brave-flags.conf")
    }

    /// Brave's host folder always; Chromium's and Chrome's where they are set up.
    #[must_use]
    pub fn host_dirs(&self) -> Vec<PathBuf> {
        let config = self.home.join(".config");
        let mut out = vec![config.join("BraveSoftware/Brave-Browser/NativeMessagingHosts")];
        for other in ["chromium", "google-chrome"] {
            if config.join(other).is_dir() {
                out.push(config.join(other).join("NativeMessagingHosts"));
            }
        }
        out
    }
}

/// The host manifest the browser reads to start `exe`.
#[must_use]
pub fn host_manifest(exe: &Path) -> Value {
    json!({
        "name": HOST_NAME,
        "description": "agent-browser: coding agents on this machine see and drive this browser",
        "path": exe,
        "type": "stdio",
        "allowed_origins": [format!("chrome-extension://{EXTENSION_ID}/")],
    })
}

fn split_dirs(value: &str) -> Vec<&str> {
    value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

/// The flags file with `dir` on its last `--load-extension=` line, or a new
/// line if it has none. `None` when it is there already.
#[must_use]
pub fn add_load_extension(conf: &str, dir: &str) -> Option<String> {
    let lines: Vec<&str> = conf.lines().collect();
    let last = lines.iter().rposition(|l| l.trim_start().starts_with(FLAG));
    let mut out: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
    match last.and_then(|i| out.get_mut(i)) {
        Some(line) => {
            let value = line.trim_start().get(FLAG.len()..).unwrap_or("");
            if split_dirs(value).contains(&dir) {
                return None;
            }
            let joined = if value.trim().is_empty() {
                dir.to_owned()
            } else {
                format!("{},{dir}", value.trim_end())
            };
            let indent = line
                .get(..line.len().saturating_sub(line.trim_start().len()))
                .unwrap_or("")
                .to_owned();
            *line = format!("{indent}{FLAG}{joined}");
        }
        None => out.push(format!("{FLAG}{dir}")),
    }
    Some(format!("{}\n", out.join("\n")))
}

/// The flags file without `dir` on any `--load-extension=` line; a line left
/// empty goes. `None` when it was not there.
#[must_use]
pub fn remove_load_extension(conf: &str, dir: &str) -> Option<String> {
    let mut changed = false;
    let mut out = Vec::new();
    for line in conf.lines() {
        let t = line.trim_start();
        let Some(value) = t.strip_prefix(FLAG) else {
            out.push(line.to_owned());
            continue;
        };
        let dirs = split_dirs(value);
        if !dirs.contains(&dir) {
            out.push(line.to_owned());
            continue;
        }
        changed = true;
        let kept: Vec<&str> = dirs.into_iter().filter(|d| *d != dir).collect();
        if !kept.is_empty() {
            let indent = line.get(..line.len().saturating_sub(t.len())).unwrap_or("");
            out.push(format!("{indent}{FLAG}{}", kept.join(",")));
        }
    }
    changed.then(|| format!("{}\n", out.join("\n")))
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<bool, InstallError> {
    if fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io(dir))?;
    }
    let tmp = path.with_extension("agent-browser-new");
    fs::write(&tmp, bytes).map_err(io(&tmp))?;
    fs::rename(&tmp, path).map_err(io(path))?;
    Ok(true)
}

/// Copies a flat folder over another, removing files the source lacks.
/// Whether anything changed.
///
/// # Errors
/// When the source is not a built extension, or a file cannot be copied.
pub fn sync_dir(src: &Path, dst: &Path) -> Result<bool, InstallError> {
    if !src.join("manifest.json").is_file() {
        return Err(InstallError::NoExtension(src.to_path_buf()));
    }
    let mut changed = false;
    let mut names = Vec::new();
    for entry in fs::read_dir(src).map_err(io(src))?.take(MAX_FILES) {
        let entry = entry.map_err(io(src))?;
        let path = entry.path();
        if path.is_dir() {
            return Err(InstallError::Nested(path));
        }
        let bytes = fs::read(&path).map_err(io(&path))?;
        changed |= write_if_changed(&dst.join(entry.file_name()), &bytes)?;
        names.push(entry.file_name());
    }
    for entry in fs::read_dir(dst)
        .map_err(io(dst))?
        .take(MAX_FILES)
        .filter_map(Result::ok)
    {
        if !names.contains(&entry.file_name()) && entry.path().is_file() {
            fs::remove_file(entry.path()).map_err(io(&entry.path()))?;
            changed = true;
        }
    }
    Ok(changed)
}

fn said(changed: bool, what: &str, path: &Path) -> String {
    format!(
        "{} {what}: {}",
        if changed { "wrote" } else { "same  " },
        path.display()
    )
}

/// Installs, saying what it did, line by line.
///
/// # Errors
/// When a file cannot be read or written.
pub fn install(l: &Layout, exe: &Path, extension_src: &Path) -> Result<Vec<String>, InstallError> {
    let mut report = Vec::new();
    let ext = l.extension_dir();
    let changed = sync_dir(extension_src, &ext)?;
    report.push(said(changed, "extension", &ext));
    let manifest = serde_json::to_vec_pretty(&host_manifest(exe))
        .map_err(|e| InstallError::Io(exe.to_path_buf(), std::io::Error::other(e)))?;
    for dir in l.host_dirs() {
        let path = dir.join(format!("{HOST_NAME}.json"));
        report.push(said(write_if_changed(&path, &manifest)?, "host manifest", &path));
    }
    let flags = l.flags_file();
    let conf = fs::read_to_string(&flags).unwrap_or_default();
    let dir = ext.to_string_lossy();
    let changed = match add_load_extension(&conf, &dir) {
        Some(new) => write_if_changed(&flags, new.as_bytes())?,
        None => false,
    };
    report.push(said(changed, "--load-extension entry", &flags));
    Ok(report)
}

/// Takes back what install added.
///
/// # Errors
/// When a file cannot be removed or rewritten.
pub fn uninstall(l: &Layout) -> Result<Vec<String>, InstallError> {
    let mut report = Vec::new();
    for dir in l.host_dirs() {
        let path = dir.join(format!("{HOST_NAME}.json"));
        if path.exists() {
            fs::remove_file(&path).map_err(io(&path))?;
            report.push(format!("removed host manifest: {}", path.display()));
        }
    }
    let ext = l.extension_dir();
    let flags = l.flags_file();
    if let Some(new) = fs::read_to_string(&flags)
        .ok()
        .and_then(|c| remove_load_extension(&c, &ext.to_string_lossy()))
    {
        write_if_changed(&flags, new.as_bytes())?;
        report.push(format!("removed the --load-extension entry: {}", flags.display()));
    }
    if ext.is_dir() {
        fs::remove_dir_all(&ext).map_err(io(&ext))?;
        report.push(format!("removed extension: {}", ext.display()));
    }
    if report.is_empty() {
        report.push("nothing was installed".to_owned());
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OMARCHY: &str = "--ozone-platform=wayland\n--load-extension=/usr/share/omarchy/default/chromium/extensions/copy-url,/usr/share/omarchy/default/chromium/extensions/yt-dlp,/usr/share/omarchy/default/chromium/extensions/whatsapp-slim,/home/u/.local/share/twofa/extension,/home/u/.local/share/openair/extension\n--no-default-browser-check\n";
    const OURS: &str = "/home/u/.local/share/agent-browser/extension";

    #[test]
    fn flags_keep_every_other_path() -> Result<(), String> {
        let added = add_load_extension(OMARCHY, OURS).ok_or("not added")?;
        assert!(added.contains(&format!("openair/extension,{OURS}\n")));
        for keep in [
            "copy-url",
            "yt-dlp",
            "whatsapp-slim",
            "twofa",
            "openair",
            "--ozone-platform=wayland",
            "--no-default-browser-check",
        ] {
            assert!(added.contains(keep), "{keep} kept");
        }
        assert_eq!(added.lines().count(), 3);
        assert_eq!(
            add_load_extension(&added, OURS),
            None,
            "a second run changes nothing"
        );
        let back = remove_load_extension(&added, OURS).ok_or("not removed")?;
        assert_eq!(back, OMARCHY);
        assert_eq!(remove_load_extension(OMARCHY, OURS), None);
        Ok(())
    }

    #[test]
    fn flags_without_a_line() -> Result<(), String> {
        assert_eq!(
            add_load_extension("", OURS).ok_or("x")?,
            format!("--load-extension={OURS}\n")
        );
        assert_eq!(
            add_load_extension("--a\n", OURS).ok_or("x")?,
            format!("--a\n--load-extension={OURS}\n")
        );
        assert_eq!(
            remove_load_extension(&format!("--load-extension={OURS}\n--a\n"), OURS).ok_or("x")?,
            "--a\n"
        );
        Ok(())
    }

    #[test]
    fn install_twice_then_uninstall() -> Result<(), Box<dyn std::error::Error>> {
        let t = tempfile::tempdir()?;
        let home = t.path().join("home");
        let src = t.path().join("ext");
        fs::create_dir_all(&src)?;
        fs::write(src.join("manifest.json"), "{}")?;
        fs::write(src.join("background.js"), "x")?;
        fs::create_dir_all(home.join(".config/chromium"))?;
        fs::write(home.join(".config/brave-flags.conf"), OMARCHY)?;
        let l = Layout { home: home.clone() };
        let exe = PathBuf::from("/home/u/.local/bin/agent-browser");
        let first = install(&l, &exe, &src)?;
        assert!(first.iter().all(|r| r.starts_with("wrote")), "{first:?}");
        let second = install(&l, &exe, &src)?;
        assert!(second.iter().all(|r| r.starts_with("same")), "{second:?}");
        let m: Value = serde_json::from_slice(&fs::read(
            home.join(".config/chromium/NativeMessagingHosts/dev.agent_browser.host.json"),
        )?)?;
        assert_eq!(
            m.pointer("/allowed_origins/0"),
            Some(&json!(format!("chrome-extension://{EXTENSION_ID}/")))
        );
        fs::remove_file(src.join("background.js"))?;
        install(&l, &exe, &src)?;
        assert!(
            !l.extension_dir().join("background.js").exists(),
            "files the source lost go"
        );
        uninstall(&l)?;
        assert_eq!(
            fs::read_to_string(home.join(".config/brave-flags.conf"))?,
            OMARCHY
        );
        assert!(!l.extension_dir().exists());
        Ok(())
    }
}
