//! Removing the credential from Claude Code's on-disk session transcripts.
//!
//! Claude Code writes every session to
//! `~/.claude/projects/<slugified-cwd>/<session-id>.jsonl`, one JSON object
//! per line, and replays that file for `--resume` and `--continue`. So a
//! credential that reached the context window once is not a one-session
//! problem: it comes back every time that session is resumed, and it sits in
//! plaintext on disk in the meantime.
//!
//! Scrubbing works on the raw line text rather than on parsed fields. The
//! records are heterogeneous (user messages, assistant messages, tool
//! results, attachments, file-history snapshots) and a field-aware scrubber
//! would have to know all of them and would miss the next one. Redaction
//! markers never contain a quote or a backslash, so replacing inside the raw
//! text leaves every line valid JSON.

use crate::report::Say;
use crate::scrub::{self, Scrubber};
use crate::{config, store};
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};

/// More projects, and more sessions in one project, than Claude Code keeps:
/// the walk over its directories stops here at the latest.
const ENTRIES_MAX: usize = 1 << 20;

/// Why transcripts could not be scrubbed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("usage: boocode sudo scrub-transcript [--all] [--dry-run] [FILE...]")]
    Usage,
    #[error(transparent)]
    Config(#[from] config::Error),
    #[error(transparent)]
    Store(#[from] store::Error),
    #[error(transparent)]
    Scrub(#[from] scrub::Error),
    #[error("cannot read {}: {why}", .path.display())]
    Read { path: PathBuf, why: std::io::Error },
    #[error(
        "{damaged} line(s) of {} would no longer be valid JSON after redaction, so the \
         file was left untouched. Report this: it means a credential encoding overlaps a \
         JSON escape in a way the scrubber mishandles.",
        .path.display()
    )]
    Damaged { damaged: usize, path: PathBuf },
    #[error("cannot create {}: {why}", .path.display())]
    Create { path: PathBuf, why: std::io::Error },
    #[error("cannot write {}: {why}", .path.display())]
    Write { path: PathBuf, why: std::io::Error },
    #[error("cannot flush {}: {why}", .path.display())]
    Flush { path: PathBuf, why: std::io::Error },
    #[error("cannot replace {}: {why}", .path.display())]
    Replace { path: PathBuf, why: std::io::Error },
}

/// `boocode sudo scrub-transcript`: clean the named transcripts, or all of them,
/// and say what was found.
///
/// # Errors
///
/// Fails when no file is named and `--all` is not given, when BooCode is not
/// set up, and when a transcript cannot be cleaned.
pub fn cli(args: &[String], out: &mut impl Say) -> Result<(), Error> {
    let all = args.iter().any(|a| a == "--all");
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let explicit: Vec<PathBuf> = args
        .iter()
        .filter(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .collect();

    if !all && explicit.is_empty() {
        return Err(Error::Usage);
    }

    let cfg = config::Config::load()?;
    let secret = store::load_configured(&cfg)?;
    let scrubber = Scrubber::new(&secret);

    let targets = if all { discover() } else { explicit };
    if targets.is_empty() {
        out.line("No transcripts found.");
        return Ok(());
    }

    let mut total_lines = 0usize;
    let mut touched_files = 0usize;

    for path in &targets {
        let changed = if dry_run {
            count_affected(path, &scrubber)
        } else {
            scrub_file(path, &scrubber)?
        };
        if changed > 0 {
            touched_files = touched_files.saturating_add(1);
            total_lines = total_lines.saturating_add(changed);
            out.line(format!(
                "{}{}: {changed} line(s)",
                if dry_run { "would clean " } else { "cleaned " },
                path.display()
            ));
        }
    }

    if total_lines == 0 {
        out.line(format!(
            "Scanned {} transcript(s); the credential is not in any of them.",
            targets.len()
        ));
    } else {
        out.line(format!(
            "\n{} {total_lines} line(s) across {touched_files} file(s), out of {} scanned.",
            if dry_run { "Would clean" } else { "Cleaned" },
            targets.len()
        ));
        if !dry_run {
            out.line(
                "\nThe credential was in your session history, which means it was in the \
                 model's context at some point. Rotate it: run `boocode sudo revoke`, change the \
                 password, then `boocode sudo setup`.",
            );
        }
    }
    Ok(())
}

/// Every transcript Claude Code keeps for this user.
#[must_use]
pub fn discover() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let root = config::home().join(".claude/projects");
    if let Ok(projects) = fs::read_dir(&root) {
        for project in projects.flatten().take(ENTRIES_MAX) {
            let Ok(sessions) = fs::read_dir(project.path()) else {
                continue;
            };
            for session in sessions.flatten().take(ENTRIES_MAX) {
                let p = session.path();
                if p.extension().is_some_and(|e| e == "jsonl") {
                    out.push(p);
                }
            }
        }
    }
    // The global prompt history is a separate file with the same exposure.
    let history = config::home().join(".claude/history.jsonl");
    if history.exists() {
        out.push(history);
    }
    out.sort();
    out
}

/// Rewrite `path` in place, returning how many lines contained the credential.
///
/// Writes to a sibling temp file and renames, so an interrupted run cannot
/// leave a half-written transcript. The temp file is created 0600 because for
/// the duration of the write it holds the unredacted content.
///
/// # Errors
///
/// Fails when the file cannot be read or replaced, or would no longer be valid
/// JSON after redaction, in which case it is left as it was.
pub fn scrub_file(path: &Path, scrubber: &Scrubber) -> Result<usize, Error> {
    let raw = match fs::read(path) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(why) => {
            return Err(Error::Read {
                path: path.to_path_buf(),
                why,
            })
        }
    };

    let (clean, hits) = scrubber.scrub(&raw)?;
    if hits == 0 {
        return Ok(0);
    }
    still_json(path, &raw, &clean)?;

    // Report lines, not raw hit count: a user asking "how exposed am I" cares
    // about how many messages carried it.
    let affected = raw
        .split(|b| *b == b'\n')
        .filter(|line| scrubber.contains(line))
        .count();

    replace(path, &clean)?;
    Ok(affected)
}

/// Check that redaction left every line of the transcript parseable.
///
/// Scrubbing works on raw bytes, which is what makes it robust across every
/// record shape Claude Code writes. The risk is that a match spans a JSON
/// escape and the replacement leaves a line that no longer parses,
/// corrupting a transcript in the name of protecting it. So verify, and
/// refuse to write anything when a line did not survive.
fn still_json(path: &Path, raw: &[u8], clean: &[u8]) -> Result<(), Error> {
    let lines = |text: &[u8]| text.split(|b| *b == b'\n').count();
    // Redaction is length-preserving, so the two line counts agree; if they
    // ever do not, there is no telling which line is which, and the
    // whole-buffer result stands as it is.
    if lines(raw) != lines(clean) {
        return Ok(());
    }
    let damaged = clean
        .split(|b| *b == b'\n')
        .filter(|line| {
            !line.trim_ascii().is_empty()
                && serde_json::from_slice::<serde_json::Value>(line).is_err()
        })
        .count();
    if damaged > 0 {
        return Err(Error::Damaged {
            damaged,
            path: path.to_path_buf(),
        });
    }
    Ok(())
}

/// Put `clean` where `path` is, through a sibling file and one rename.
fn replace(path: &Path, clean: &[u8]) -> Result<(), Error> {
    let tmp = path.with_extension(format!("jsonl.elevate-{}.tmp", std::process::id()));
    {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|why| Error::Create {
                path: tmp.clone(),
                why,
            })?;
        f.write_all(clean).map_err(|why| Error::Write {
            path: tmp.clone(),
            why,
        })?;
        f.sync_all().map_err(|why| Error::Flush {
            path: tmp.clone(),
            why,
        })?;
    }

    // Keep whatever permissions the original had.
    if let Ok(meta) = fs::metadata(path) {
        let _ = fs::set_permissions(&tmp, meta.permissions());
    }
    fs::rename(&tmp, path).map_err(|why| {
        // The replacement did not happen, so the sibling is only litter; the
        // reason it did not is what gets reported.
        let _ = fs::remove_file(&tmp);
        Error::Replace {
            path: path.to_path_buf(),
            why,
        }
    })
}

/// How many lines of `path` carry the credential, without changing it. A file
/// that cannot be read has none to report.
fn count_affected(path: &Path, scrubber: &Scrubber) -> usize {
    let Ok(raw) = fs::read(path) else {
        return 0;
    };
    raw.split(|b| *b == b'\n')
        .filter(|line| scrubber.contains(line))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::Secret;

    fn scrubber_for(pw: &str) -> Scrubber {
        let mut b = pw.as_bytes().to_vec();
        Scrubber::new(&Secret::new(&mut b).unwrap())
    }

    #[test]
    fn rewrites_only_the_lines_that_contain_it_and_keeps_json_valid() {
        let dir = std::env::temp_dir().join(format!("elevate-tx-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session.jsonl");

        let pw = "transcript-credential-x";
        fs::write(
            &path,
            format!(
                "{}\n{}\n{}\n",
                r#"{"type":"mode","mode":"normal"}"#,
                serde_json::json!({
                    "type": "user",
                    "message": {"content": format!("the password is {pw} ok")}
                }),
                r#"{"type":"assistant","message":{"content":"unrelated"}}"#
            ),
        )
        .unwrap();

        let n = scrub_file(&path, &scrubber_for(pw)).unwrap();
        assert_eq!(n, 1, "exactly one line carried it");

        let after = fs::read_to_string(&path).unwrap();
        assert!(!after.contains(pw), "credential survived: {after}");
        assert!(after.contains("unrelated"), "unrelated line was damaged");

        for line in after.lines().filter(|l| !l.trim().is_empty()) {
            serde_json::from_str::<serde_json::Value>(line)
                .unwrap_or_else(|e| panic!("line is no longer valid JSON ({e}): {line}"));
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn leaves_a_clean_transcript_untouched() {
        let dir = std::env::temp_dir().join(format!("elevate-tx2-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("clean.jsonl");
        let body = "{\"type\":\"mode\",\"mode\":\"normal\"}\n";
        fs::write(&path, body).unwrap();

        assert_eq!(
            scrub_file(&path, &scrubber_for("not-in-this-file-at-all")).unwrap(),
            0
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), body);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_transcript_that_would_stop_parsing_is_left_exactly_as_it_was() {
        let dir = std::env::temp_dir().join(format!("elevate-tx3-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("damaged.jsonl");

        // One line carries the credential, another was never JSON at all: the
        // check is on every line of the result, so nothing is written.
        let pw = "damaged-transcript-cred";
        let body = format!("{{\"prompt\":\"it is {pw}\"}}\nnot json at all\n");
        fs::write(&path, &body).unwrap();

        let error = scrub_file(&path, &scrubber_for(pw))
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with("1 line(s) of ") && error.contains("damaged.jsonl would no longer"),
            "{error}"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), body);
        assert_eq!(
            fs::read_dir(&dir).unwrap().count(),
            1,
            "a temporary file was left behind"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cleaned_transcript_keeps_its_permissions_and_its_length() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("elevate-tx4-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session.jsonl");
        let pw = "permission-keeping-cred";
        let body = format!("{{\"a\":\"{pw}\"}}\n\n{{\"b\":\"{pw} and {pw}\"}}\n");
        fs::write(&path, &body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();

        let scrubber = scrubber_for(pw);
        assert_eq!(count_affected(&path, &scrubber), 2);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            body,
            "a count changed it"
        );

        assert_eq!(scrub_file(&path, &scrubber).unwrap(), 2);
        let after = fs::read_to_string(&path).unwrap();
        assert_eq!(after.len(), body.len());
        assert!(!after.contains(pw));
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert_eq!(count_affected(&path, &scrubber), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_transcript_that_is_not_there_has_nothing_in_it() {
        let nowhere = Path::new("/nonexistent/elevate/session.jsonl");
        let scrubber = scrubber_for("nothing-to-find-here");
        assert_eq!(scrub_file(nowhere, &scrubber).unwrap(), 0);
        assert_eq!(count_affected(nowhere, &scrubber), 0);
    }

    #[test]
    fn lines_that_no_longer_parse_are_counted_and_blank_ones_are_not() {
        let path = Path::new("x.jsonl");
        assert!(still_json(path, b"{}\n\n{}\n", b"{}\n\n{}\n").is_ok());
        let error = still_json(path, b"{}\n{}\n{}", b"{}\n{\n}").unwrap_err();
        assert!(
            matches!(error, Error::Damaged { damaged: 2, .. }),
            "{error}"
        );
        // A different number of lines cannot be compared line for line.
        assert!(still_json(path, b"{}\n{}", b"{").is_ok());
    }
}
