//! Command line parsing and the cache file's name.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::error::Error;
use crate::hash::Fnv;

/// Most arguments the shim will look at.
const MAX_ARGS: usize = 4096;
/// Most `PATH` entries searched for the command.
const MAX_PATH_DIRS: usize = 256;
/// Longest server name kept in the cache file name.
const MAX_NAME_IN_FILE: usize = 64;

/// The usage text, for `--help` and usage errors.
pub const USAGE: &str =
    "usage: boocode lazy --name <name> [--cache-dir <dir>] [--verbose] -- <command> [args...]";

/// What the shim was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// The server's name, used in the cache file name and in errors.
    pub name: String,
    /// Where cache files live.
    pub cache_dir: PathBuf,
    /// The real server's command.
    pub command: OsString,
    /// The real server's arguments.
    pub args: Vec<OsString>,
    /// Log method names and timings to stderr.
    pub verbose: bool,
}

/// The parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cli {
    /// Run the shim.
    Run(Config),
    /// Print usage.
    Help,
    /// Print the version.
    Version,
}

fn usage(why: &str) -> Error {
    Error::Usage(format!("{why}\n{USAGE}"))
}

fn value(arg: Option<OsString>, flag: &str) -> Result<OsString, Error> {
    arg.ok_or_else(|| usage(&format!("{flag} needs a value")))
}

fn string(arg: OsString, flag: &str) -> Result<String, Error> {
    arg.into_string()
        .map_err(|_| usage(&format!("{flag} must be valid UTF-8")))
}

/// The default cache directory: `$XDG_CACHE_HOME/mcp-lazy` or `~/.cache/mcp-lazy`.
fn default_cache_dir(env: &dyn Fn(&str) -> Option<OsString>) -> Result<PathBuf, Error> {
    if let Some(xdg) = env("XDG_CACHE_HOME").filter(|v| Path::new(v).is_absolute()) {
        return Ok(PathBuf::from(xdg).join("mcp-lazy"));
    }
    let home = env("HOME")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| usage("neither XDG_CACHE_HOME nor HOME is set: pass --cache-dir"))?;
    Ok(PathBuf::from(home).join(".cache").join("mcp-lazy"))
}

// A server can expose different tools per signed-in account. Scope cache files
// to the selected configuration directory without recording any credentials.
fn profile_cache_dir(dir: PathBuf, env: &dyn Fn(&str) -> Option<OsString>) -> PathBuf {
    let mut scope = None;
    for key in ["CODEX_HOME", "CLAUDE_CONFIG_DIR", "GROK_HOME"] {
        if let Some(value) = env(key).filter(|v| !v.is_empty()) {
            let hash = scope.get_or_insert_with(Fnv::default);
            hash.field(key.as_bytes());
            hash.field(value.as_encoded_bytes());
        }
    }
    if let Some(hash) = scope {
        return dir.join(format!("account-{:016x}", hash.finish()));
    }
    dir
}

/// Parses the arguments after the program name.
///
/// # Errors
///
/// Returns [`Error::Usage`] for unknown flags, missing values, a missing
/// `--name` or a missing command.
pub fn parse<I>(args: I, env: &dyn Fn(&str) -> Option<OsString>) -> Result<Cli, Error>
where
    I: IntoIterator<Item = OsString>,
{
    let values: Vec<_> = args.into_iter().take(MAX_ARGS.saturating_add(1)).collect();
    if values.len() > MAX_ARGS {
        return Err(usage("too many arguments"));
    }
    let mut it = values.into_iter();
    let (mut name, mut cache_dir, mut verbose) = (None, None, false);
    let mut command = None;
    while let Some(arg) = it.next() {
        match arg.to_str() {
            Some("--") => {
                command = it.next();
                break;
            }
            Some("--name") => name = Some(string(value(it.next(), "--name")?, "--name")?),
            Some("--cache-dir") => {
                cache_dir = Some(PathBuf::from(value(it.next(), "--cache-dir")?));
            }
            Some("--verbose" | "-v") => verbose = true,
            Some("--help" | "-h") => return Ok(Cli::Help),
            Some("--version" | "-V") => return Ok(Cli::Version),
            Some(other) if other.starts_with("--name=") => {
                name = other.strip_prefix("--name=").map(str::to_owned);
            }
            Some(other) if other.starts_with("--cache-dir=") => {
                cache_dir = other.strip_prefix("--cache-dir=").map(PathBuf::from);
            }
            _ => {
                return Err(usage(&format!(
                    "unknown argument {}",
                    arg.to_string_lossy()
                )));
            }
        }
    }
    let name = name
        .filter(|n| !n.is_empty())
        .ok_or_else(|| usage("--name is required"))?;
    let command = command
        .filter(|c| !c.is_empty())
        .ok_or_else(|| usage("the server command is missing after --"))?;
    let cache_dir = match cache_dir {
        Some(dir) => dir,
        None => profile_cache_dir(default_cache_dir(env)?, env),
    };
    let args = it.collect();
    Ok(Cli::Run(Config {
        name,
        cache_dir,
        command,
        args,
        verbose,
    }))
}

/// Size and modification time of the server's executable, so an upgraded
/// binary gets a fresh cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    /// File length in bytes.
    pub len: u64,
    /// Modification time in nanoseconds since the epoch.
    pub modified: u128,
}

fn stamp_of(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file)?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some(Stamp {
        len: meta.len(),
        modified,
    })
}

/// Finds the command the way `execvp` would and stamps it.
#[must_use]
pub fn exe_stamp(command: &OsStr, path_var: Option<&OsStr>) -> Option<Stamp> {
    let as_path = Path::new(command);
    if as_path.components().nth(1).is_some() || as_path.is_absolute() {
        return stamp_of(as_path);
    }
    let dirs = std::env::split_paths(path_var?);
    dirs.take(MAX_PATH_DIRS)
        .find_map(|dir| stamp_of(&dir.join(command)))
}

impl Config {
    /// The cache key: a hash of the command, its arguments and the
    /// executable's stamp. The environment is left out, so every agent and
    /// shell that runs the same command shares one cache.
    #[must_use]
    pub fn cache_key(&self, stamp: Option<Stamp>) -> u64 {
        let mut fnv = Fnv::default();
        fnv.field(b"command");
        fnv.field(self.command.as_encoded_bytes());
        for arg in &self.args {
            fnv.field(arg.as_encoded_bytes());
        }
        if let Some(stamp) = stamp {
            fnv.field(&stamp.len.to_le_bytes());
            fnv.field(&stamp.modified.to_le_bytes());
        }
        fnv.finish()
    }

    /// The cache file for a key: `<cache_dir>/<name>-<key>.json`, with the
    /// name reduced to file-safe characters.
    #[must_use]
    pub fn cache_file(&self, key: u64) -> PathBuf {
        let safe: String = self
            .name
            .chars()
            .take(MAX_NAME_IN_FILE)
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let safe = if safe.starts_with('.') {
            format!("_{safe}")
        } else {
            safe
        };
        self.cache_dir.join(format!("{safe}-{key:016x}.json"))
    }
}

#[cfg(test)]
mod tests {
    use super::{Cli, Config, parse};
    use std::ffi::OsString;
    use std::path::Path;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    fn env(key: &str) -> Option<OsString> {
        (key == "HOME").then(|| OsString::from("/home/u"))
    }

    fn run(args: &[&str]) -> Result<Config, String> {
        match parse(os(args), &env) {
            Ok(Cli::Run(config)) => Ok(config),
            other => Err(format!("{other:?}")),
        }
    }

    #[test]
    fn parses_the_interface() -> Result<(), String> {
        let config = run(&["--name", "steward", "--", "steward", "mcp", "--x"])?;
        assert_eq!(config.name, "steward");
        assert_eq!(config.command, "steward");
        assert_eq!(config.args, os(&["mcp", "--x"]));
        assert_eq!(config.cache_dir, Path::new("/home/u/.cache/mcp-lazy"));
        Ok(())
    }

    #[test]
    fn rejects_missing_parts() {
        assert!(run(&["--", "x"]).is_err());
        assert!(run(&["--name", "a"]).is_err());
        assert!(run(&["--name", "a", "--bogus", "--", "x"]).is_err());
    }

    #[test]
    fn command_and_executable_updates_invalidate_cache() -> Result<(), String> {
        let one = run(&["--name", "a", "--cache-dir", "/c", "--", "srv", "1"])?;
        let two = run(&["--name", "a", "--cache-dir", "/c", "--", "srv", "2"])?;
        assert_ne!(one.cache_key(None), two.cache_key(None));
        let stamp = super::Stamp {
            len: 1,
            modified: 1,
        };
        let updated = super::Stamp {
            modified: 2,
            ..stamp
        };
        assert_ne!(one.cache_key(Some(stamp)), one.cache_key(Some(updated)));
        Ok(())
    }

    #[test]
    fn selected_account_has_a_separate_default_cache() -> Result<(), String> {
        let scoped = |home: &str| {
            let env = |key: &str| match key {
                "CLAUDE_CONFIG_DIR" => Some(OsString::from(home)),
                k => env(k),
            };
            match parse(os(&["--name", "tool", "--", "program"]), &env) {
                Ok(Cli::Run(config)) => Ok(config.cache_dir),
                other => Err(format!("{other:?}")),
            }
        };
        assert_ne!(scoped("/profiles/work")?, scoped("/profiles/home")?);
        let args = os(&["--name", "tool", "--", "program"])
            .into_iter()
            .chain(std::iter::repeat_n(OsString::from("x"), super::MAX_ARGS));
        assert!(parse(args, &env).is_err());
        Ok(())
    }

    #[test]
    fn cache_file_name_is_safe() -> Result<(), String> {
        let config = run(&["--name", "../x y", "--cache-dir", "/c", "--", "s"])?;
        assert_eq!(
            config.cache_file(1),
            Path::new("/c/_.._x_y-0000000000000001.json")
        );
        Ok(())
    }
}
